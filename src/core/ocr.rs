//! 快译NG 截屏 OCR 与原图中文替换渲染
//!
//! - OCR：动态加载 `combase.dll` 调用 Windows 10/11 原生 `Windows.Media.Ocr`，零外部依赖
//! - 翻译：复用 `Translator`，多块合并单次请求，行数不一致时逐块并发兜底
//! - 渲染：采样周边背景色擦除原英文，按框尺寸自适应字号绘制微软雅黑中文

use crate::core::log::log_write;
use crate::core::str_util::{to_c_bytes, utf8_to_wide, wide_to_utf8};
use crate::core::translation::Translator;
use crate::core::win32::{get_b_value, get_g_value, get_r_value, rgb};
use crate::core::win32::{
    CreateFontW, CreateSolidBrush, DeleteObject, ExtTextOutW, FillRect, GetProcAddress,
    GetTextExtentPoint32W, GetTextMetricsW, LoadLibraryA, SelectObject, SetBkMode, SetBrushOrgEx,
    SetStretchBltMode, SetTextColor, StretchBlt, CLEARTYPE_QUALITY, COLORREF, DEFAULT_CHARSET,
    ETO_CLIPPED, FW_NORMAL, GUID, HALFTONE, HBRUSH, HDC, HFONT, HMODULE, HRESULT, RECT, SIZE,
    SRCCOPY, TEXTMETRICW, TRANSPARENT, UINT, WCHAR,
};
use crate::runtime::Token;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;

/// 截屏 OCR 翻译输出结构
#[derive(Debug, Clone)]
pub struct SnipResult {
    /// 是否成功
    pub ok: bool,
    /// 图像宽度（像素）
    pub width: i32,
    /// 图像高度（像素）
    pub height: i32,
    /// 32-bit BGRA top-down 渲染后图像数据
    pub bgra_out: Vec<u8>,
    /// 全部译文（UTF-8，换行分隔）
    pub zh_text: String,
    /// 全部原文（UTF-8，换行分隔）
    pub en_text: String,
    /// 失败时的错误信息（UTF-8）
    pub err: String,
    /// OCR 行框（图像像素坐标），供贴图划选取字使用
    pub lines: Vec<OcrLine>,
    /// 翻译块（含块级译文），译图态划选取中文用
    pub blocks: Vec<SnipBlock>,
}

impl SnipResult {
    fn fail(width: i32, height: i32, bgra_out: Vec<u8>, err: &str) -> Self {
        Self {
            ok: false,
            width,
            height,
            bgra_out,
            zh_text: String::new(),
            en_text: String::new(),
            err: err.to_string(),
            lines: Vec::new(),
            blocks: Vec::new(),
        }
    }
}

/// 一行 OCR 结果（图像像素坐标）
#[derive(Debug, Clone)]
pub struct OcrLine {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub need_trans: bool,
}

/// 一个翻译块（可能由多行合并），block 级译文用于译图态划选
#[derive(Debug, Clone)]
pub struct SnipBlock {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub en: String,
    pub zh: String,
    pub skip_translate: bool,
}

impl SnipBlock {
    /// 该块是否包含图像坐标点
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32
            && x <= (self.x + self.w) as f32
            && y >= self.y as f32
            && y <= (self.y + self.h) as f32
    }
}

// ---- WinRT 最小 COM ABI 声明（避免引入 winrt/windows 大型 crate） ----

type FyHString = *mut c_void;

#[repr(C)]
struct FyHStringHeader {
    reserved: *mut c_void,
    data: [u8; 24],
}

impl Default for FyHStringHeader {
    fn default() -> Self {
        Self {
            reserved: null_mut(),
            data: [0; 24],
        }
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FyWinRect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

type PfnRoInitialize = unsafe extern "system" fn(i32) -> HRESULT;
type PfnRoUninitialize = unsafe extern "system" fn();
type PfnRoGetActivationFactory =
    unsafe extern "system" fn(FyHString, *const GUID, *mut *mut c_void) -> HRESULT;
type PfnWindowsCreateStringReference =
    unsafe extern "system" fn(*const WCHAR, UINT, *mut FyHStringHeader, *mut FyHString) -> HRESULT;
type PfnWindowsGetStringRawBuffer = unsafe extern "system" fn(FyHString, *mut UINT) -> *const WCHAR;
type PfnWindowsDeleteString = unsafe extern "system" fn(FyHString) -> HRESULT;

#[repr(C)]
struct FyIInspectableVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_iids: unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut GUID) -> HRESULT,
    get_runtime_class_name: unsafe extern "system" fn(*mut c_void, *mut FyHString) -> HRESULT,
    get_trust_level: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

const FY_IID_IASYNC_INFO: GUID = GUID {
    Data1: 0x0000_0036,
    Data2: 0x0000,
    Data3: 0x0000,
    Data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[repr(C)]
struct FyIAsyncInfoVtbl {
    base: FyIInspectableVtbl,
    get_id: unsafe extern "system" fn(*mut c_void, *mut UINT) -> HRESULT,
    get_status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    get_error_code: unsafe extern "system" fn(*mut c_void, *mut HRESULT) -> HRESULT,
    cancel: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    close: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

#[repr(C)]
struct FyIAsyncOperationVtbl {
    base: FyIInspectableVtbl,
    put_completed: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_completed: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    get_results: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

const FY_IID_ILANGUAGE_FACTORY: GUID = GUID {
    Data1: 0x9B02_52AC,
    Data2: 0x0C27,
    Data3: 0x44F8,
    Data4: [0xB7, 0x92, 0x97, 0x93, 0xFB, 0x66, 0xC6, 0x3E],
};

#[repr(C)]
struct FyILanguageFactoryVtbl {
    base: FyIInspectableVtbl,
    create_language: unsafe extern "system" fn(*mut c_void, FyHString, *mut *mut c_void) -> HRESULT,
}

const FY_IID_IOCR_ENGINE_STATICS: GUID = GUID {
    Data1: 0x5BFF_A85A,
    Data2: 0x3384,
    Data3: 0x3540,
    Data4: [0x99, 0x40, 0x69, 0x91, 0x20, 0xD4, 0x28, 0xA8],
};

#[repr(C)]
struct FyIOcrEngineStaticsVtbl {
    base: FyIInspectableVtbl,
    get_max_image_dimension: unsafe extern "system" fn(*mut c_void, *mut UINT) -> HRESULT,
    get_available_recognizer_languages:
        unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    is_language_supported: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u8) -> HRESULT,
    try_create_from_language:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
    try_create_from_user_profile_languages:
        unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct FyIOcrEngineVtbl {
    base: FyIInspectableVtbl,
    recognize_async:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
    get_recognizer_language: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

const FY_IID_ISOFTWARE_BITMAP_STATICS: GUID = GUID {
    Data1: 0xDF03_85DB,
    Data2: 0x672F,
    Data3: 0x4A9D,
    Data4: [0x80, 0x6E, 0xC2, 0x44, 0x2F, 0x34, 0x3E, 0x86],
};

#[repr(C)]
struct FyISoftwareBitmapStaticsVtbl {
    base: FyIInspectableVtbl,
    copy: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
    convert: unsafe extern "system" fn(*mut c_void, *mut c_void, i32, *mut *mut c_void) -> HRESULT,
    convert_with_alpha:
        unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32, *mut *mut c_void) -> HRESULT,
    create_copy_from_buffer: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        i32,
        i32,
        i32,
        *mut *mut c_void,
    ) -> HRESULT,
}

const FY_IID_IBUFFER_FACTORY: GUID = GUID {
    Data1: 0x71AF_914D,
    Data2: 0xC10F,
    Data3: 0x484B,
    Data4: [0xBC, 0x50, 0x14, 0xBC, 0x62, 0x3B, 0x3A, 0x27],
};

#[repr(C)]
struct FyIBufferFactoryVtbl {
    base: FyIInspectableVtbl,
    create: unsafe extern "system" fn(*mut c_void, UINT, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct FyIBufferVtbl {
    base: FyIInspectableVtbl,
    get_capacity: unsafe extern "system" fn(*mut c_void, *mut UINT) -> HRESULT,
    get_length: unsafe extern "system" fn(*mut c_void, *mut UINT) -> HRESULT,
    put_length: unsafe extern "system" fn(*mut c_void, UINT) -> HRESULT,
}

const FY_IID_IBUFFER_BYTE_ACCESS: GUID = GUID {
    Data1: 0x905A_0FEF,
    Data2: 0xBC53,
    Data3: 0x11DF,
    Data4: [0x8C, 0x49, 0x00, 0x1E, 0x4F, 0xC6, 0x86, 0xDA],
};

#[repr(C)]
struct FyIBufferByteAccessVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    buffer: unsafe extern "system" fn(*mut c_void, *mut *mut u8) -> HRESULT,
}

#[repr(C)]
struct FyIOcrResultVtbl {
    base: FyIInspectableVtbl,
    get_lines: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    get_text_angle: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    get_text: unsafe extern "system" fn(*mut c_void, *mut FyHString) -> HRESULT,
}

#[repr(C)]
struct FyIVectorViewVtbl {
    base: FyIInspectableVtbl,
    get_at: unsafe extern "system" fn(*mut c_void, UINT, *mut *mut c_void) -> HRESULT,
    get_size: unsafe extern "system" fn(*mut c_void, *mut UINT) -> HRESULT,
}

#[repr(C)]
struct FyIOcrLineVtbl {
    base: FyIInspectableVtbl,
    get_words: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    get_text: unsafe extern "system" fn(*mut c_void, *mut FyHString) -> HRESULT,
}

#[repr(C)]
struct FyIOcrWordVtbl {
    base: FyIInspectableVtbl,
    get_bounding_rect: unsafe extern "system" fn(*mut c_void, *mut FyWinRect) -> HRESULT,
    get_text: unsafe extern "system" fn(*mut c_void, *mut FyHString) -> HRESULT,
}

#[inline]
fn succeeded(hr: HRESULT) -> bool {
    hr >= 0
}

/// 轻量 COM 智能指针，确保任何错误或早退路径都不泄漏引用计数
struct ComPtr(*mut c_void);

impl ComPtr {
    fn from_raw(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self(ptr))
        }
    }

    fn as_ptr(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: self.0 为有效 COM 对象指针，Release 释放一次引用
            unsafe {
                let vtbl = *(self.0 as *const *const FyIInspectableVtbl);
                ((*vtbl).release)(self.0);
            }
            self.0 = null_mut();
        }
    }
}

struct HStringGuard {
    hs: FyHString,
    del: PfnWindowsDeleteString,
}

impl Drop for HStringGuard {
    fn drop(&mut self) {
        if !self.hs.is_null() {
            // SAFETY: hs 由 WinRT getter 分配且未释放，匹配传入的 WindowsDeleteString
            unsafe {
                let _ = (self.del)(self.hs);
            }
        }
    }
}

// ---- 语言判断与文字块结构 ----

/// 历史命名保留：内部一律用它，公开 API 用 [`OcrLine`]
type OcrLineBox = OcrLine;

#[derive(Debug, Clone)]
struct TextBlock {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    line_h: i32,
    n_lines: i32,
    skip_translate: bool,
    en: String,
    zh: String,
}

fn is_cjk_cp(cp: u32) -> bool {
    (0x4E00..=0x9FFF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0x20000..=0x2A6DF).contains(&cp)
}

fn is_cjk_or_fullwidth_w(c: u16) -> bool {
    (0x4E00..=0x9FFF).contains(&c)
        || (0x3400..=0x4DBF).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0x3000..=0x303F).contains(&c)
        || (0xFF00..=0xFFEF).contains(&c)
}

/// 判断文本块是否需要英译中（纯中文/纯数字/单字母跳过）
pub fn should_translate_block(utf8: &str) -> bool {
    if utf8.is_empty() {
        return false;
    }
    let mut cjk_cnt = 0usize;
    let mut latin_cnt = 0usize;
    for ch in utf8.chars() {
        let cp = ch as u32;
        if (b'A' as u32..=b'Z' as u32).contains(&cp)
            || (b'a' as u32..=b'z' as u32).contains(&cp)
            || (0x00C0..=0x024F).contains(&cp)
        {
            latin_cnt += 1;
        } else if is_cjk_cp(cp) {
            cjk_cnt += 1;
        }
    }
    if latin_cnt < 2 {
        return false;
    }
    if cjk_cnt > 0 && cjk_cnt * 2 >= latin_cnt {
        return false;
    }
    true
}

fn has_any_cjk(utf8: &str) -> bool {
    utf8.chars().any(|ch| is_cjk_cp(ch as u32))
}

fn cmp_line_box(a: &OcrLineBox, b: &OcrLineBox) -> std::cmp::Ordering {
    let min_h = a.h.min(b.h);
    let y_diff = a.y - b.y;
    if y_diff.abs() <= min_h * 0.45 {
        a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)
    } else if a.y < b.y {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Greater
    }
}

/// 对 32-bit BGRA 位图做 2x 放大（小图提升 OCR 识别率）
fn upscale_bgra_2x(src: &[u8], w: i32, h: i32) -> Option<(Vec<u8>, i32, i32)> {
    let (nw, nh) = (w.checked_mul(2)?, h.checked_mul(2)?);
    let mut source = dib::Surface::new(w, h)?;
    source.write(src)?;
    let dest = dib::Surface::new(nw, nh)?;
    // SAFETY: 两个 DC 都由当前线程上的 Surface 持有。
    unsafe {
        SetStretchBltMode(dest.dc(), HALFTONE);
        SetBrushOrgEx(dest.dc(), 0, 0, null_mut());
        if StretchBlt(dest.dc(), 0, 0, nw, nh, source.dc(), 0, 0, w, h, SRCCOPY) == 0 {
            return None;
        }
    }
    Some((dest.read()?, nw, nh))
}

// ---- 全局缓存的 WinRT OCR 上下文 ----

struct OcrCtx {
    ready: bool,
    combase: HMODULE,
    p_ro_init: Option<PfnRoInitialize>,
    p_ro_uninit: Option<PfnRoUninitialize>,
    p_ro_factory: Option<PfnRoGetActivationFactory>,
    p_win_str_ref: Option<PfnWindowsCreateStringReference>,
    p_win_str_buf: Option<PfnWindowsGetStringRawBuffer>,
    p_win_str_del: Option<PfnWindowsDeleteString>,
    ocr_engine: Option<ComPtr>,
    zh_engine: Option<ComPtr>,
    buf_factory: Option<ComPtr>,
    sb_statics: Option<ComPtr>,
}

// SAFETY: WinRT MTA 对象与 combase 函数指针在进程 MTA 生命周期内跨线程安全调用
unsafe impl Send for OcrCtx {}

static OCR_CTX: LazyLock<Mutex<OcrCtx>> = LazyLock::new(|| {
    Mutex::new(OcrCtx {
        ready: false,
        combase: null_mut(),
        p_ro_init: None,
        p_ro_uninit: None,
        p_ro_factory: None,
        p_win_str_ref: None,
        p_win_str_buf: None,
        p_win_str_del: None,
        ocr_engine: None,
        zh_engine: None,
        buf_factory: None,
        sb_statics: None,
    })
});

impl OcrCtx {
    fn reset_locked(&mut self) {
        self.sb_statics = None;
        self.buf_factory = None;
        self.zh_engine = None;
        self.ocr_engine = None;
        self.ready = false;
    }
}

fn load_proc<T>(module: HMODULE, name: &str) -> Option<T> {
    let cname = to_c_bytes(name);
    // SAFETY: module 为有效已加载 DLL 句柄，cname 以 '\0' 结尾
    let ptr = unsafe { GetProcAddress(module, cname.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        // SAFETY: 调用方传入与 Win32 官方函数原型完全匹配的函数指针类型 T
        Some(unsafe { std::mem::transmute_copy::<*const c_void, T>(&ptr) })
    }
}

fn make_hstring_ref(
    p_ref: PfnWindowsCreateStringReference,
    text: &str,
    header: &mut FyHStringHeader,
) -> Option<(Vec<u16>, FyHString)> {
    let wide = utf8_to_wide(text);
    let wlen = wide.len().saturating_sub(1) as UINT;
    let mut hs: FyHString = null_mut();
    // SAFETY: wide 以 '\0' 结尾且在返回值持有期间保留，header 占满所需空间
    let hr = unsafe { p_ref(wide.as_ptr(), wlen, header, &mut hs) };
    if succeeded(hr) && !hs.is_null() {
        Some((wide, hs))
    } else {
        None
    }
}

fn try_create_ocr_lang(
    ocr_statics: &ComPtr,
    lang_factory: &ComPtr,
    p_ref: PfnWindowsCreateStringReference,
    tag: &str,
) -> Option<ComPtr> {
    let mut hh = FyHStringHeader::default();
    let (_w, hs) = make_hstring_ref(p_ref, tag, &mut hh)?;
    let mut lang_raw: *mut c_void = null_mut();
    // SAFETY: lang_factory 为有效 ILanguageFactory，hs 为绑定到 _w 的有效 HSTRING
    let hr_lang = unsafe {
        let vtbl = *(lang_factory.as_ptr() as *const *const FyILanguageFactoryVtbl);
        ((*vtbl).create_language)(lang_factory.as_ptr(), hs, &mut lang_raw)
    };
    let lang = if succeeded(hr_lang) {
        ComPtr::from_raw(lang_raw)
    } else {
        None
    }?;

    let mut eng_raw: *mut c_void = null_mut();
    // SAFETY: ocr_statics 为有效 IOcrEngineStatics，lang 为有效 Language 对象
    let hr_eng = unsafe {
        let vtbl = *(ocr_statics.as_ptr() as *const *const FyIOcrEngineStaticsVtbl);
        ((*vtbl).try_create_from_language)(ocr_statics.as_ptr(), lang.as_ptr(), &mut eng_raw)
    };
    if succeeded(hr_eng) {
        ComPtr::from_raw(eng_raw)
    } else {
        None
    }
}

fn init_ocr_ctx_locked(ctx: &mut OcrCtx) -> Result<(), String> {
    if ctx.ready {
        return Ok(());
    }
    if ctx.combase.is_null() {
        let cname = b"combase.dll\0";
        // SAFETY: 加载系统 combase.dll
        let mod_h = unsafe { LoadLibraryA(cname.as_ptr()) };
        if mod_h.is_null() {
            return Err("当前系统不支持 Windows OCR（缺少 combase.dll）".to_string());
        }
        ctx.combase = mod_h;
        ctx.p_ro_init = load_proc(mod_h, "RoInitialize");
        ctx.p_ro_uninit = load_proc(mod_h, "RoUninitialize");
        ctx.p_ro_factory = load_proc(mod_h, "RoGetActivationFactory");
        ctx.p_win_str_ref = load_proc(mod_h, "WindowsCreateStringReference");
        ctx.p_win_str_buf = load_proc(mod_h, "WindowsGetStringRawBuffer");
        ctx.p_win_str_del = load_proc(mod_h, "WindowsDeleteString");
    }

    let (Some(p_ro_init), Some(p_ro_factory), Some(p_ref), Some(_), Some(_)) = (
        ctx.p_ro_init,
        ctx.p_ro_factory,
        ctx.p_win_str_ref,
        ctx.p_win_str_buf,
        ctx.p_win_str_del,
    ) else {
        return Err("当前系统版本过低，不支持 Windows OCR（需 Win10/11）".to_string());
    };

    // 保留一份 MTA 引用不 Uninit，确保缓存的 WinRT 对象不因计数归零被拆掉
    // SAFETY: 1 = RO_INIT_MULTITHREADED
    unsafe {
        let _ = p_ro_init(1);
    }

    let get_factory = |class_name: &str, iid: &GUID| -> Option<ComPtr> {
        let mut hh = FyHStringHeader::default();
        let (_w, hs) = make_hstring_ref(p_ref, class_name, &mut hh)?;
        let mut ptr: *mut c_void = null_mut();
        // SAFETY: hs 有效，iid 为对应接口 GUID
        let hr = unsafe { p_ro_factory(hs, iid, &mut ptr) };
        if succeeded(hr) {
            ComPtr::from_raw(ptr)
        } else {
            None
        }
    };

    let Some(ocr_statics) = get_factory("Windows.Media.Ocr.OcrEngine", &FY_IID_IOCR_ENGINE_STATICS)
    else {
        ctx.reset_locked();
        return Err("无法初始化 Windows OCR 引擎".to_string());
    };

    let mut main_lang = "user-profile";
    let mut zh_lang = "none";

    if let Some(lang_factory) =
        get_factory("Windows.Globalization.Language", &FY_IID_ILANGUAGE_FACTORY)
    {
        if let Some(en_eng) = try_create_ocr_lang(&ocr_statics, &lang_factory, p_ref, "en-US") {
            ctx.ocr_engine = Some(en_eng);
            main_lang = "en-US";
        }
        let mut zh_eng = try_create_ocr_lang(&ocr_statics, &lang_factory, p_ref, "zh-Hans-CN");
        if zh_eng.is_some() {
            zh_lang = "zh-Hans-CN";
        } else {
            zh_eng = try_create_ocr_lang(&ocr_statics, &lang_factory, p_ref, "zh-CN");
            if zh_eng.is_some() {
                zh_lang = "zh-CN";
            }
        }
        if ctx.ocr_engine.is_none() && zh_eng.is_some() {
            ctx.ocr_engine = zh_eng;
            main_lang = zh_lang;
            zh_lang = "same-as-main";
        } else {
            ctx.zh_engine = zh_eng;
        }
    }

    if ctx.ocr_engine.is_none() {
        let mut eng_raw: *mut c_void = null_mut();
        // SAFETY: ocr_statics 为有效 IOcrEngineStatics
        let hr = unsafe {
            let vtbl = *(ocr_statics.as_ptr() as *const *const FyIOcrEngineStaticsVtbl);
            ((*vtbl).try_create_from_user_profile_languages)(ocr_statics.as_ptr(), &mut eng_raw)
        };
        if succeeded(hr) {
            ctx.ocr_engine = ComPtr::from_raw(eng_raw);
        }
    }

    if ctx.ocr_engine.is_none() {
        ctx.reset_locked();
        return Err("系统未安装 OCR 语言包，请在 Windows 设置中安装中文或英语识别".to_string());
    }
    log_write(
        "OCR",
        &format!("已初始化 Windows OCR 引擎 (main={main_lang}, zh_mask={zh_lang})"),
    );

    let Some(buf_factory) = get_factory("Windows.Storage.Streams.Buffer", &FY_IID_IBUFFER_FACTORY)
    else {
        ctx.reset_locked();
        return Err("无法创建 OCR 图像缓冲".to_string());
    };
    let Some(sb_statics) = get_factory(
        "Windows.Graphics.Imaging.SoftwareBitmap",
        &FY_IID_ISOFTWARE_BITMAP_STATICS,
    ) else {
        ctx.reset_locked();
        return Err("无法初始化 SoftwareBitmap".to_string());
    };

    ctx.buf_factory = Some(buf_factory);
    ctx.sb_statics = Some(sb_statics);
    ctx.ready = true;
    Ok(())
}

fn hstring_to_trimmed_utf16(
    hs: FyHString,
    p_buf: PfnWindowsGetStringRawBuffer,
) -> Option<Vec<u16>> {
    if hs.is_null() {
        return None;
    }
    let mut len: UINT = 0;
    // SAFETY: hs 为有效 WinRT HSTRING
    let ptr = unsafe { p_buf(hs, &mut len) };
    if ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: ptr 指向长度为 len 的有效只读 UTF-16 切片
    let raw = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    let mut s = 0usize;
    let mut e = raw.len();
    while s < e && (raw[s] == b' ' as u16 || raw[s] == b'\t' as u16) {
        s += 1;
    }
    while e > s && (raw[e - 1] == b' ' as u16 || raw[e - 1] == b'\t' as u16) {
        e -= 1;
    }
    if s >= e {
        None
    } else {
        Some(raw[s..e].to_vec())
    }
}

fn recognize_lines_with_engine(
    engine: &ComPtr,
    sb: &ComPtr,
    inv_scale: f32,
    p_buf: PfnWindowsGetStringRawBuffer,
    p_del: PfnWindowsDeleteString,
    token: &Token,
) -> Result<Vec<OcrLineBox>, String> {
    if token.cancelled() {
        return Err("已取消识别".into());
    }
    let mut async_op_raw: *mut c_void = null_mut();
    // SAFETY: engine 为有效 IOcrEngine，sb 为有效 SoftwareBitmap
    let hr_rec = unsafe {
        let vtbl = *(engine.as_ptr() as *const *const FyIOcrEngineVtbl);
        ((*vtbl).recognize_async)(engine.as_ptr(), sb.as_ptr(), &mut async_op_raw)
    };
    let async_op = ComPtr::from_raw(async_op_raw)
        .filter(|_| succeeded(hr_rec))
        .ok_or_else(|| "OCR 识别启动失败".to_string())?;

    let mut async_info_raw: *mut c_void = null_mut();
    // SAFETY: async_op 为有效 IAsyncOperation，查询 IAsyncInfo 接口
    let hr_qi = unsafe {
        let vtbl = *(async_op.as_ptr() as *const *const FyIInspectableVtbl);
        ((*vtbl).query_interface)(async_op.as_ptr(), &FY_IID_IASYNC_INFO, &mut async_info_raw)
    };
    let async_info = ComPtr::from_raw(async_info_raw)
        .filter(|_| succeeded(hr_qi))
        .ok_or_else(|| "OCR 状态查询失败".to_string())?;

    let mut status: i32 = 0;
    for tries in 0..2000 {
        // SAFETY: async_info 为有效 IAsyncInfo
        unsafe {
            let vtbl = *(async_info.as_ptr() as *const *const FyIAsyncInfoVtbl);
            if token.cancelled() {
                let _ = ((*vtbl).cancel)(async_info.as_ptr());
                return Err("已取消识别".into());
            }
            if !succeeded(((*vtbl).get_status)(async_info.as_ptr(), &mut status)) {
                return Err("OCR 状态查询失败".into());
            }
        }
        if status != 0 {
            break;
        }
        thread::sleep(Duration::from_millis(if tries < 20 { 1 } else { 5 }));
    }
    if status != 1 {
        // SAFETY: 查询的仍是本次操作的 IAsyncInfo。
        unsafe {
            let vtbl = *(async_info.as_ptr() as *const *const FyIAsyncInfoVtbl);
            if status == 0 {
                let _ = ((*vtbl).cancel)(async_info.as_ptr());
                return Err("OCR 识别超时".into());
            }
            if status == 2 {
                return Err("已取消识别".into());
            }
            let mut error = 0;
            if succeeded(((*vtbl).get_error_code)(async_info.as_ptr(), &mut error)) {
                return Err(format!("OCR 识别失败（0x{error:08X}）"));
            }
        }
        return Err("OCR 识别失败".into());
    }

    let mut ocr_res_raw: *mut c_void = null_mut();
    // SAFETY: async_op 已完成(status == 1)，调用 GetResults 取识别结果
    let hr_res = unsafe {
        let vtbl = *(async_op.as_ptr() as *const *const FyIAsyncOperationVtbl);
        ((*vtbl).get_results)(async_op.as_ptr(), &mut ocr_res_raw)
    };
    let ocr_res = ComPtr::from_raw(ocr_res_raw)
        .filter(|_| succeeded(hr_res))
        .ok_or_else(|| "获取 OCR 结果失败".to_string())?;

    let mut lines_raw: *mut c_void = null_mut();
    // SAFETY: ocr_res 为有效 IOcrResult
    let hr_lines = unsafe {
        let vtbl = *(ocr_res.as_ptr() as *const *const FyIOcrResultVtbl);
        ((*vtbl).get_lines)(ocr_res.as_ptr(), &mut lines_raw)
    };
    let lines_vec = ComPtr::from_raw(lines_raw)
        .filter(|_| succeeded(hr_lines))
        .ok_or_else(|| "读取 OCR 行列表失败".to_string())?;

    let mut n_lines: UINT = 0;
    // SAFETY: lines_vec 为有效 IVectorView<OcrLine>
    unsafe {
        let vtbl = *(lines_vec.as_ptr() as *const *const FyIVectorViewVtbl);
        let _ = ((*vtbl).get_size)(lines_vec.as_ptr(), &mut n_lines);
    }

    let mut out = Vec::with_capacity(n_lines as usize);
    for i in 0..n_lines {
        let mut line_raw: *mut c_void = null_mut();
        // SAFETY: 按合法索引 i < n_lines 读取 OcrLine
        let hr_line = unsafe {
            let vtbl = *(lines_vec.as_ptr() as *const *const FyIVectorViewVtbl);
            ((*vtbl).get_at)(lines_vec.as_ptr(), i, &mut line_raw)
        };
        let Some(line) = ComPtr::from_raw(line_raw).filter(|_| succeeded(hr_line)) else {
            continue;
        };

        let mut min_x = 1e9f32;
        let mut min_y = 1e9f32;
        let mut max_x = -1e9f32;
        let mut max_y = -1e9f32;
        let mut wbuf: Vec<u16> = Vec::new();
        let mut prev_last: u16 = 0;
        let mut prev_right: f32 = 0.0;
        let mut prev_h: f32 = 0.0;
        let mut has_prev = false;

        let mut words_raw: *mut c_void = null_mut();
        // SAFETY: line 为有效 IOcrLine
        let hr_words = unsafe {
            let vtbl = *(line.as_ptr() as *const *const FyIOcrLineVtbl);
            ((*vtbl).get_words)(line.as_ptr(), &mut words_raw)
        };
        if let Some(words_vec) = ComPtr::from_raw(words_raw).filter(|_| succeeded(hr_words)) {
            let mut n_words: UINT = 0;
            // SAFETY: words_vec 为有效 IVectorView<OcrWord>
            unsafe {
                let vtbl = *(words_vec.as_ptr() as *const *const FyIVectorViewVtbl);
                let _ = ((*vtbl).get_size)(words_vec.as_ptr(), &mut n_words);
            }
            for j in 0..n_words {
                let mut word_raw: *mut c_void = null_mut();
                // SAFETY: 按合法索引 j < n_words 读取 OcrWord
                let hr_w = unsafe {
                    let vtbl = *(words_vec.as_ptr() as *const *const FyIVectorViewVtbl);
                    ((*vtbl).get_at)(words_vec.as_ptr(), j, &mut word_raw)
                };
                let Some(word) = ComPtr::from_raw(word_raw).filter(|_| succeeded(hr_w)) else {
                    continue;
                };
                let mut wr = FyWinRect::default();
                // SAFETY: word 为有效 IOcrWord
                let hr_rc = unsafe {
                    let vtbl = *(word.as_ptr() as *const *const FyIOcrWordVtbl);
                    ((*vtbl).get_bounding_rect)(word.as_ptr(), &mut wr)
                };
                let got_rc = succeeded(hr_rc);
                if got_rc {
                    min_x = min_x.min(wr.x);
                    min_y = min_y.min(wr.y);
                    max_x = max_x.max(wr.x + wr.width);
                    max_y = max_y.max(wr.y + wr.height);
                }

                let mut wt: FyHString = null_mut();
                // SAFETY: word 为有效 IOcrWord
                let hr_wt = unsafe {
                    let vtbl = *(word.as_ptr() as *const *const FyIOcrWordVtbl);
                    ((*vtbl).get_text)(word.as_ptr(), &mut wt)
                };
                let _wt_guard = HStringGuard { hs: wt, del: p_del };
                if succeeded(hr_wt) {
                    if let Some(wts) = hstring_to_trimmed_utf16(wt, p_buf) {
                        let mut need_sp = false;
                        if has_prev {
                            let cur_first = wts[0];
                            let prev_cjk = is_cjk_or_fullwidth_w(prev_last);
                            let cur_cjk = is_cjk_or_fullwidth_w(cur_first);
                            let gap = if got_rc { wr.x - prev_right } else { 0.0 };
                            let ref_h = if prev_h > 1.0 {
                                prev_h
                            } else if got_rc {
                                wr.height
                            } else {
                                14.0
                            };
                            if !prev_cjk && !cur_cjk {
                                let tight_cur = matches!(
                                    cur_first,
                                    0x2C | 0x2E
                                        | 0x3B
                                        | 0x3A
                                        | 0x21
                                        | 0x3F
                                        | 0x29
                                        | 0x5D
                                        | 0x7D
                                        | 0x27
                                ); // , . ; : ! ? ) ] } '
                                let tight_prev =
                                    matches!(prev_last, 0x28 | 0x5B | 0x7B | 0x2F | 0x2D | 0x27); // ( [ { / - '
                                if !got_rc {
                                    if !tight_cur && !tight_prev {
                                        need_sp = true;
                                    }
                                } else if gap >= ref_h * 0.14
                                    && !((tight_cur || tight_prev) && gap < ref_h * 0.25)
                                {
                                    need_sp = true;
                                }
                            } else if prev_cjk && cur_cjk {
                                if gap > ref_h * 0.70 {
                                    need_sp = true;
                                }
                            } else if gap > ref_h * 0.25 {
                                need_sp = true;
                            }
                        }
                        if need_sp {
                            wbuf.push(b' ' as u16);
                        }
                        wbuf.extend_from_slice(&wts);
                        prev_last = *wts.last().unwrap_or(&0);
                        if got_rc {
                            prev_right = wr.x + wr.width;
                            prev_h = wr.height;
                        }
                        has_prev = true;
                    }
                }
            }
        }

        let utf8 = if !wbuf.is_empty() {
            wide_to_utf8(&wbuf)
        } else {
            let mut lt: FyHString = null_mut();
            // SAFETY: line 为有效 IOcrLine
            unsafe {
                let vtbl = *(line.as_ptr() as *const *const FyIOcrLineVtbl);
                let _ = ((*vtbl).get_text)(line.as_ptr(), &mut lt);
            }
            let _lt_guard = HStringGuard { hs: lt, del: p_del };
            hstring_to_trimmed_utf16(lt, p_buf)
                .map(|v| wide_to_utf8(&v))
                .unwrap_or_default()
        };

        if !utf8.is_empty() && max_x > min_x && max_y > min_y {
            let need_trans = should_translate_block(&utf8);
            out.push(OcrLineBox {
                x: min_x * inv_scale,
                y: min_y * inv_scale,
                w: (max_x - min_x) * inv_scale,
                h: (max_y - min_y) * inv_scale,
                text: utf8,
                need_trans,
            });
        }
    }

    Ok(out)
}

fn box_overlaps_zh(a: &OcrLineBox, b: &OcrLineBox) -> bool {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.w).min(b.x + b.w);
    let y2 = (a.y + a.h).min(b.y + b.h);
    if x2 <= x1 || y2 <= y1 {
        return false;
    }
    let inter_w = x2 - x1;
    let inter_h = y2 - y1;
    let min_h = a.h.min(b.h);
    if min_h <= 0.0 || inter_h < min_h * 0.45 {
        return false;
    }
    a.w > 0.0 && inter_w >= a.w * 0.35
}

fn run_winrt_ocr(bgra: &[u8], w: i32, h: i32, token: &Token) -> Result<Vec<OcrLineBox>, String> {
    if token.cancelled() {
        return Err("已取消识别".into());
    }
    // 同一 Windows OCR 引擎并发识别会中止其中一个任务（0x80004004）。
    // 两个工作队列仅互斥使用引擎，后续联网、缓存和绘制均在锁外进行。
    let mut ctx = OCR_CTX.lock().unwrap_or_else(|e| e.into_inner());
    if token.cancelled() {
        return Err("已取消识别".into());
    }
    init_ocr_ctx_locked(&mut ctx)?;
    let ocr_engine = ctx.ocr_engine.as_ref().ok_or("OCR 引擎未就绪")?;
    let buf_factory = ctx.buf_factory.as_ref().ok_or("BufferFactory 未就绪")?;
    let sb_statics = ctx
        .sb_statics
        .as_ref()
        .ok_or("SoftwareBitmapStatics 未就绪")?;
    let p_ro_init = ctx.p_ro_init.ok_or("RoInitialize 缺失")?;
    let p_ro_uninit = ctx.p_ro_uninit;
    let p_buf = ctx.p_win_str_buf.ok_or("WindowsGetStringRawBuffer 缺失")?;
    let p_del = ctx.p_win_str_del.ok_or("WindowsDeleteString 缺失")?;

    // SAFETY: 1 = RO_INIT_MULTITHREADED
    let hr_init = unsafe { p_ro_init(1) };
    let need_uninit = hr_init == 0 || hr_init == 1; // S_OK || S_FALSE
    struct RoGuard(bool, Option<PfnRoUninitialize>);
    impl Drop for RoGuard {
        fn drop(&mut self) {
            if self.0 {
                if let Some(f) = self.1 {
                    // SAFETY: 与前面成功的 RoInitialize 配对调用
                    unsafe { f() };
                }
            }
        }
    }
    let _ro_guard = RoGuard(need_uninit, p_ro_uninit);

    let mut ocr_w = w;
    let mut ocr_h = h;
    let mut inv_scale = 1.0f32;
    let scaled_storage: Option<Vec<u8>>;
    let ocr_src: &[u8] = if (w < 400 || h < 120) && w <= 1200 && h <= 1200 {
        if let Some((buf2x, nw, nh)) = upscale_bgra_2x(bgra, w, h) {
            ocr_w = nw;
            ocr_h = nh;
            inv_scale = 0.5;
            scaled_storage = Some(buf2x);
            scaled_storage.as_deref().unwrap_or(bgra)
        } else {
            bgra
        }
    } else {
        bgra
    };

    let byte_sz = UINT::try_from(ocr_src.len()).map_err(|_| "图像超出 OCR 缓冲上限")?;
    let mut buf_raw: *mut c_void = null_mut();
    // SAFETY: buf_factory 为有效 IBufferFactory
    let hr_buf = unsafe {
        let vtbl = *(buf_factory.as_ptr() as *const *const FyIBufferFactoryVtbl);
        ((*vtbl).create)(buf_factory.as_ptr(), byte_sz, &mut buf_raw)
    };
    let buf = ComPtr::from_raw(buf_raw)
        .filter(|_| succeeded(hr_buf))
        .ok_or_else(|| "分配 OCR 缓冲失败".to_string())?;

    // SAFETY: buf 为有效 IBuffer，设置长度并查询 IBufferByteAccess 写入像素
    unsafe {
        let vtbl = *(buf.as_ptr() as *const *const FyIBufferVtbl);
        if !succeeded(((*vtbl).put_length)(buf.as_ptr(), byte_sz)) {
            return Err("设置 OCR 缓冲长度失败".into());
        }
    }

    let mut byte_acc_raw: *mut c_void = null_mut();
    // SAFETY: 查询 IBufferByteAccess 接口
    let hr_acc = unsafe {
        let vtbl = *(buf.as_ptr() as *const *const FyIInspectableVtbl);
        ((*vtbl).query_interface)(buf.as_ptr(), &FY_IID_IBUFFER_BYTE_ACCESS, &mut byte_acc_raw)
    };
    let byte_acc = ComPtr::from_raw(byte_acc_raw)
        .filter(|_| succeeded(hr_acc))
        .ok_or_else(|| "访问 OCR 缓冲失败".to_string())?;

    let mut dst_ptr: *mut u8 = null_mut();
    // SAFETY: byte_acc 为有效 IBufferByteAccess，取得内部 byte_sz 字节可写缓冲后拷贝 BGRA 像素
    unsafe {
        let vtbl = *(byte_acc.as_ptr() as *const *const FyIBufferByteAccessVtbl);
        let hr = ((*vtbl).buffer)(byte_acc.as_ptr(), &mut dst_ptr);
        if !succeeded(hr) || dst_ptr.is_null() {
            return Err("获取 OCR 缓冲指针失败".to_string());
        }
        std::ptr::copy_nonoverlapping(ocr_src.as_ptr(), dst_ptr, byte_sz as usize);
    }

    let mut sb_raw: *mut c_void = null_mut();
    // SAFETY: sb_statics 为有效 ISoftwareBitmapStatics，87 = BitmapPixelFormat::Bgra8
    let hr_sb = unsafe {
        let vtbl = *(sb_statics.as_ptr() as *const *const FyISoftwareBitmapStaticsVtbl);
        ((*vtbl).create_copy_from_buffer)(
            sb_statics.as_ptr(),
            buf.as_ptr(),
            87,
            ocr_w,
            ocr_h,
            &mut sb_raw,
        )
    };
    let sb = ComPtr::from_raw(sb_raw)
        .filter(|_| succeeded(hr_sb))
        .ok_or_else(|| "构造 OCR 图像失败".to_string())?;

    // CreateCopyFromBuffer 已独立持有图像，识别时不再保留中转缓冲。
    drop(byte_acc);
    drop(buf);
    let mut lines = recognize_lines_with_engine(ocr_engine, &sb, inv_scale, p_buf, p_del, token)?;

    if let Some(zh_eng) = &ctx.zh_engine {
        if let Ok(mut zh_lines) =
            recognize_lines_with_engine(zh_eng, &sb, inv_scale, p_buf, p_del, token)
        {
            zh_lines.retain(|zh| !zh.need_trans && has_any_cjk(&zh.text));
            for ln in &mut lines {
                if ln.need_trans && zh_lines.iter().any(|zh| box_overlaps_zh(ln, zh)) {
                    ln.need_trans = false;
                }
            }
            lines.extend(zh_lines);
        }
    }
    if token.cancelled() {
        return Err("已取消识别".into());
    }

    if lines.len() > 1 {
        lines.sort_by(cmp_line_box);
    }
    Ok(lines)
}

mod cache;
mod dib;
mod layout;
mod render;
mod translate;

pub use layout::clean_zh_for_overlay;
use layout::{group_lines, join_block_texts};
use render::render_blocks;
#[cfg(test)]
use render::{compute_safe_vpad, sample_bg_color, sample_fg_color};
use translate::translate_blocks;

/// 截屏 OCR + 英文→中文原图替换翻译主入口
#[allow(clippy::too_many_arguments)]
pub fn snip_translate(
    bgra_in: &[u8],
    width: i32,
    height: i32,
    ai_url: &str,
    ai_key: &str,
    ai_model: &str,
    baidu_appid: &str,
    baidu_secret: &str,
    baidu_url: &str,
    cache_dir: &str,
) -> SnipResult {
    let translator = Translator {
        ai_url,
        ai_key,
        ai_model,
        baidu_appid,
        baidu_secret,
        baidu_url,
    };
    let mut result = translate_image(
        bgra_in,
        width,
        height,
        &translator,
        cache_dir,
        &Token::default(),
    );
    // 公开接口兼容失败时返回原图的约定。内部窗口持有原图，无需复制。
    if !result.ok {
        if let Some(src) = image_pixels(bgra_in, width, height) {
            result.bgra_out = src.to_vec();
        }
    }
    result
}

fn image_pixels(bgra: &[u8], width: i32, height: i32) -> Option<&[u8]> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    bgra.get(..len)
}

pub(crate) fn translate_image(
    bgra_in: &[u8],
    width: i32,
    height: i32,
    translator: &Translator<'_>,
    cache_dir: &str,
    token: &Token,
) -> SnipResult {
    let cancelled = || SnipResult::fail(width, height, Vec::new(), "已取消翻译");
    if token.cancelled() {
        return cancelled();
    }
    let lines = match snip_ocr_lines_task(bgra_in, width, height, token) {
        Ok(lines) => lines,
        Err(_) if token.cancelled() => return cancelled(),
        Err(err) => return SnipResult::fail(width, height, Vec::new(), &err),
    };

    if token.cancelled() {
        return cancelled();
    }
    let mut blks = group_lines(&lines);
    let need_cnt = blks.iter().filter(|b| !b.skip_translate).count();
    if need_cnt == 0 {
        return SnipResult::fail(width, height, Vec::new(), "未检测到需要翻译的英文文本");
    }

    translate_blocks(&mut blks, translator, cache_dir, token);
    if token.cancelled() {
        return cancelled();
    }
    let Some(bgra_out) = render_blocks(bgra_in, width, height, &blks) else {
        return SnipResult::fail(width, height, Vec::new(), "绘制译图失败，已保留原图");
    };

    SnipResult {
        ok: true,
        width,
        height,
        bgra_out,
        zh_text: join_block_texts(&blks, true),
        en_text: join_block_texts(&blks, false),
        err: String::new(),
        lines,
        blocks: blks.into_iter().map(SnipBlock::from).collect(),
    }
}

impl From<TextBlock> for SnipBlock {
    fn from(b: TextBlock) -> Self {
        Self {
            x: b.x,
            y: b.y,
            w: b.w,
            h: b.h,
            en: b.en,
            zh: b.zh,
            skip_translate: b.skip_translate,
        }
    }
}

/// 只做 OCR 不翻译：贴图首次进入选字模式时懒加载行框用
pub fn snip_ocr_lines(bgra: &[u8], width: i32, height: i32) -> Result<Vec<OcrLine>, String> {
    snip_ocr_lines_task(bgra, width, height, &Token::default())
}

pub(crate) fn snip_ocr_lines_task(
    bgra: &[u8],
    width: i32,
    height: i32,
    token: &Token,
) -> Result<Vec<OcrLine>, String> {
    let src = image_pixels(bgra, width, height).ok_or("无效图像尺寸")?;
    let lines = run_winrt_ocr(src, width, height, token)?;
    if lines.is_empty() {
        return Err("未识别到文本".to_string());
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_translate_and_clean_overlay() {
        assert!(should_translate_block("File Settings"));
        assert!(!should_translate_block("X"));
        assert!(!should_translate_block("12345"));
        assert!(!should_translate_block("保存设置"));
        assert!(!should_translate_block("中文设置 UI")); // 中文比例高时跳过

        let raw = "（AI：错误。已用必应翻译）\n英[həˈləʊ]\n[həˈləʊ]\n你好世界\n拼音：nǐ hǎo";
        assert_eq!(clean_zh_for_overlay(raw, true), "你好世界");
        assert_eq!(
            clean_zh_for_overlay("第一行\n第二行", false),
            "第一行\n第二行"
        );
    }

    #[test]
    fn test_group_lines_and_safe_vpad() {
        let lines = vec![
            OcrLineBox {
                x: 20.0,
                y: 20.0,
                w: 100.0,
                h: 20.0,
                text: "Hello".into(),
                need_trans: true,
            },
            OcrLineBox {
                x: 22.0,
                y: 44.0,
                w: 90.0,
                h: 20.0,
                text: "World".into(),
                need_trans: true,
            },
            OcrLineBox {
                x: 20.0,
                y: 70.0,
                w: 80.0,
                h: 20.0,
                text: "中文标题".into(),
                need_trans: false,
            },
        ];
        let blks = group_lines(&lines);
        assert_eq!(blks.len(), 2);
        assert_eq!(blks[0].n_lines, 2);
        assert_eq!(blks[0].en, "Hello World");
        assert!(!blks[0].skip_translate);
        assert!(blks[1].skip_translate);

        // 相邻中文块在 y=70，blks[0] 底部在 64，下方空间仅 6px，安全借位应 <= 2px 不压到中文块
        let (pt, pb) = compute_safe_vpad(&blks, 0, 120, 20);
        assert!(pt > 0);
        assert!(pb <= 2);
    }

    #[test]
    fn test_color_sampling_and_gdi_render_blocks() {
        let w = 160;
        let h = 60;
        let mut bgra_in = vec![0u8; (w as usize) * (h as usize) * 4];
        // 填充深蓝背景 (B=120, G=40, R=20, A=255)
        for px in bgra_in.as_chunks_mut::<4>().0 {
            px[0] = 120;
            px[1] = 40;
            px[2] = 20;
            px[3] = 255;
        }
        // 在文本块区域 (20..120, 15..35) 内画一些亮白模拟原英文笔画像素
        for y in 18..32 {
            for x in 25..100 {
                if (x + y) % 3 == 0 {
                    let off = (y * (w as usize) + x) * 4;
                    bgra_in[off] = 240;
                    bgra_in[off + 1] = 240;
                    bgra_in[off + 2] = 240;
                }
            }
        }

        let bg = sample_bg_color(&bgra_in, w, h, 20, 15, 100, 20);
        assert_eq!(
            (get_r_value(bg), get_g_value(bg), get_b_value(bg)),
            (20, 40, 120)
        );

        let fg = sample_fg_color(&bgra_in, w, h, (20, 15, 100, 20), bg);
        assert!(get_r_value(fg) > 200 && get_g_value(fg) > 200 && get_b_value(fg) > 200);

        let blks = vec![TextBlock {
            x: 20,
            y: 15,
            w: 100,
            h: 20,
            line_h: 20,
            n_lines: 1,
            skip_translate: false,
            en: "Settings".into(),
            zh: "系统设置".into(),
        }];
        let bgra_out = render_blocks(&bgra_in, w, h, &blks).unwrap();

        // 确认原区域像素已按背景色擦除并绘制了中文，且框外远端背景保持不变
        assert_ne!(bgra_out, bgra_in);
        let corner = &bgra_out[0..4];
        assert_eq!(corner[0..3], [120, 40, 20]);
    }

    #[test]
    fn invalid_and_cancelled_images_skip_recognition() {
        let token = Token::default();
        assert!(image_pixels(&[0; 3], 1, 1).is_none());
        assert!(image_pixels(&[], i32::MAX, i32::MAX).is_none());
        assert_eq!(image_pixels(&[1; 5], 1, 1).unwrap(), &[1; 4]);
        token.cancel();
        assert_eq!(
            snip_ocr_lines_task(&[0; 4], 1, 1, &token).unwrap_err(),
            "已取消识别"
        );
        let res = translate_image(&[0; 4], 1, 1, &Translator::default(), "", &token);
        assert!(!res.ok && res.bgra_out.is_empty());
    }

    #[test]
    #[ignore = "需要 Windows OCR，单独测量 4K 空白图峰值工作集"]
    fn blank_4k_capture_keeps_original() {
        let (width, height) = (3840, 2160);
        let input = vec![255; (width * height * 4) as usize];
        let result = snip_translate(&input, width, height, "", "", "", "", "", "", "");
        assert!(!result.ok);
        assert!(result.err.contains("未识别到文本"), "{}", result.err);
        assert_eq!(result.bgra_out.len(), input.len());
        assert!(result.bgra_out == input);
    }

    #[test]
    #[ignore = "需要 Windows 英文 OCR 语言包"]
    fn winrt_recognizes_rendered_text_on_reused_worker() {
        let (w, h) = (320, 96);
        let mut input = vec![255u8; w * h * 4];
        for i in 30..60 {
            for j in 35..230 {
                if j % 5 == 0 {
                    input[(i * w + j) * 4..(i * w + j) * 4 + 3].fill(0);
                }
            }
        }
        let block = TextBlock {
            x: 30,
            y: 28,
            w: 220,
            h: 36,
            line_h: 36,
            n_lines: 1,
            skip_translate: false,
            en: "test".into(),
            zh: "Hello Windows".into(),
        };
        let output = render_blocks(&input, w as i32, h as i32, &[block]).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..2 {
            // 模拟贴图选字与整图识别同时开始，连续两轮复用原来的工作线程。
            for key in [crate::runtime::Key::Lines(1), crate::runtime::Key::Image(1)] {
                let tx = tx.clone();
                let image = output.clone();
                assert!(crate::runtime::submit(key, move |_| {
                    tx.send(snip_ocr_lines(&image, w as i32, h as i32)).unwrap();
                }));
            }
            for _ in 0..2 {
                let lines = rx.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
                assert!(
                    lines
                        .iter()
                        .any(|l| l.text.to_lowercase().contains("windows")),
                    "{lines:?}"
                );
            }
        }
    }
}
