//! Snipaste 风格全屏截屏、10 种标注、放大镜取色、OCR 对照窗与多贴图浮窗

use crate::core::log::log_write;
use std::sync::Arc;
// 保留 Vec 的原始像素分配。窗口、剪贴板回退和后台任务只共享只读帧。
type Frame = Arc<Vec<u8>>;
use crate::core::ocr::{translate_image, OcrLine, SnipBlock, SnipResult};
use crate::core::str_util::{utf8_to_wide, wide_to_utf8};
use crate::runtime::{self, Key};
use crate::ui::dispatch;
use crate::ui::snip_toast::{show_bubble, show_toast, Tone};
use crate::ui::win32_ui::{
    argb, ensure_gdiplus, enum_display_monitors_info, get_clipboard_bgra, get_clipboard_text,
    get_window_text, gp_fill_round_rect, gp_round_card, lparam_xy, rgb, save_bgra_as_png,
    save_file_dialog_png, set_clipboard_bgra, set_clipboard_text, wheel_delta,
    work_area_from_point, AppendMenuW, BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreatePopupMenu, CreateRectRgn,
    CreateSolidBrush, CreateWindowExW, DefSubclassProc, DefWindowProcW, DeleteDC, DeleteObject,
    DestroyMenu, DestroyWindow, DrawTextW, DwmGetWindowAttribute, EndPaint, EnumChildWindows,
    EnumWindows, FillRect, GdiFlush, GdipCreateFromHDC, GdipCreatePen1, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePen, GdipDrawEllipse, GdipDrawLine,
    GdipDrawLines, GdipDrawRectangle, GdipFillEllipse, GdipFillRectangle, GdipSetPenEndCap,
    GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetSmoothingMode, GetAncestor, GetAsyncKeyState,
    GetClassNameW, GetClientRect, GetCurrentProcessId, GetCursorPos, GetDC, GetDesktopWindow,
    GetForegroundWindow, GetModuleHandleW, GetStockObject, GetSystemMetrics, GetTopWindow,
    GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, GpPointF,
    InvalidateRect, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, RegisterClassExW,
    ReleaseCapture, ReleaseDC, ScreenToClient, SelectClipRgn, SelectObject, SetBkMode, SetCapture,
    SetCursor, SetFocus, SetLayeredWindowAttributes, SetStretchBltMode, SetTextColor, SetWindowPos,
    SetWindowSubclass, ShowWindow, StretchBlt, TrackPopupMenu, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CAPTUREBLT, CLEARTYPE_QUALITY, COLORONCOLOR, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWORD_PTR, ES_AUTOHSCROLL, ES_MULTILINE, ES_WANTRETURN, FW_BOLD, FW_MEDIUM, FW_NORMAL, GA_ROOT,
    GP_LINE_CAP_ROUND, GP_LINE_JOIN_ROUND, GP_OK, GP_SMOOTHING_ANTIALIAS, GP_UNIT_PIXEL,
    GWL_EXSTYLE, GW_HWNDNEXT, HALFTONE, HBITMAP, HDC, HFONT, HGDIOBJ, HWND, HWND_TOPMOST,
    IDC_ARROW, IDC_CROSS, IDC_IBEAM, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, LPARAM,
    LRESULT, LWA_ALPHA, MA_NOACTIVATE, MF_CHECKED, MF_SEPARATOR, MF_STRING, MINMAXINFO, NULL_BRUSH,
    PAINTSTRUCT, POINT, PS_DASH, PS_SOLID, RECT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SRCCOPY, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_SHOW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TRANSPARENT, UINT,
    UINT_PTR, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW, WPARAM, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    WS_VISIBLE,
};
use crate::ui::{
    WM_APP_FLASH_HINT, WM_APP_PIN_DONE, WM_APP_PIN_LINES, WM_APP_SEL_TRANS, WM_APP_SNIP_DONE,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{copy_nonoverlapping, null, null_mut};

pub const OVERLAY_CLASS_NAME: &str = "KuaiYiSnipOverlay";
pub const RESULT_CLASS_NAME: &str = "KuaiYiSnipResult";
pub const PIN_CLASS_NAME: &str = "KuaiYiPinWindow";

const SNAP_DIST: i32 = 6;
const HANDLE_SIZE: i32 = 7;

// 8 种常用标注色 (R, G, B)
pub const ANNOT_COLORS: [(u8, u8, u8); 8] = [
    (239, 68, 68),   // 红
    (59, 130, 246),  // 蓝
    (34, 197, 94),   // 绿
    (250, 204, 21),  // 黄
    (249, 115, 22),  // 橙
    (168, 85, 247),  // 紫
    (248, 250, 252), // 白
    (24, 24, 27),    // 黑
];

const SIZE_WIDTHS: [i32; 3] = [2, 4, 7];

/// 截屏外部配置参数
#[derive(Clone)]
pub struct SnipCfg {
    pub capture: crate::ui::capture_policy::CapturePolicy,
    pub hwnd_main: isize,
    pub ai_url: String,
    pub ai_key: String,
    pub ai_model: String,
    pub baidu_appid: String,
    pub baidu_secret: String,
    pub baidu_url: String,
    pub cache_dir: String,
    pub save_dir: String,
    pub pin_mods: i32,
    pub pin_vk: i32,
    pub sub_window: bool,
    pub copy_auto_save: bool,
    pub text_auto_save: bool,
}

impl SnipCfg {
    fn translator(&self) -> crate::core::translation::Translator<'_> {
        crate::core::translation::Translator {
            ai_url: &self.ai_url,
            ai_key: &self.ai_key,
            ai_model: &self.ai_model,
            baidu_appid: &self.baidu_appid,
            baidu_secret: &self.baidu_secret,
            baidu_url: &self.baidu_url,
        }
    }
}

impl Default for SnipCfg {
    fn default() -> Self {
        Self {
            capture: Default::default(),
            hwnd_main: 0,
            ai_url: String::new(),
            ai_key: String::new(),
            ai_model: String::new(),
            baidu_appid: String::new(),
            baidu_secret: String::new(),
            baidu_url: String::new(),
            cache_dir: String::new(),
            save_dir: String::new(),
            pin_mods: 0,
            pin_vk: 0,
            sub_window: true,
            copy_auto_save: false,
            text_auto_save: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnnotTool {
    #[default]
    None,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Pen,
    Marker,
    Number,
    Text,
    Mosaic,
    Blur,
}

#[derive(Debug, Clone)]
pub struct AnnotItem {
    pub tool: AnnotTool,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub pts: Vec<(i32, i32)>,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub width: i32,
    pub filled: bool,
    pub num: i32,
    pub text: String,
}

#[derive(Clone, Copy)]
struct OvBtn {
    id: i32,
    rect: RECT,
    label: &'static str,
    tip: &'static str,
}

// 工具栏按钮 ID
const BTN_RECT: i32 = 1;
const BTN_ELLIPSE: i32 = 2;
const BTN_LINE: i32 = 3;
const BTN_ARROW: i32 = 4;
const BTN_PEN: i32 = 5;
const BTN_MARKER: i32 = 6;
const BTN_NUMBER: i32 = 7;
const BTN_TEXT: i32 = 8;
const BTN_MOSAIC: i32 = 9;
const BTN_BLUR: i32 = 10;
const BTN_UNDO: i32 = 11;
const BTN_REDO: i32 = 12;
const BTN_SAVE: i32 = 13;
const BTN_PIN: i32 = 14;
const BTN_TRANS: i32 = 15;
const BTN_CANCEL: i32 = 16;
const BTN_COPY: i32 = 17;

const SUB_SIZE_0: i32 = 100;
const SUB_FILL: i32 = 103;
const SUB_COLOR_BASE: i32 = 110;

mod pixels;
pub use pixels::*;
mod overlay;
use overlay::*;
mod result;
pub use result::*;
mod pin;
pub use pin::*;
mod selection;
pub use selection::*;

/// 根据在线物理显示器矩形计算最小虚拟桌面外接边界 `(vx, vy, vw, vh)`
pub fn compute_virtual_bounds(
    monitors: &[RECT],
    fallback: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut any = false;
    for &rc in monitors {
        if rc.right > rc.left && rc.bottom > rc.top {
            min_x = min_x.min(rc.left);
            min_y = min_y.min(rc.top);
            max_x = max_x.max(rc.right);
            max_y = max_y.max(rc.bottom);
            any = true;
        }
    }
    if any {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        fallback
    }
}

/// 返回包含指定局部坐标 `(x, y)` 或距离最近的显示器局部边界（避免悬浮控件落入异形多屏死角）
pub fn monitor_bounds_for_point(mon_rects: &[RECT], vw: i32, vh: i32, x: i32, y: i32) -> RECT {
    for &rc in mon_rects {
        if pt_in_rect(rc, x, y) {
            return rc;
        }
    }
    let mut best: Option<RECT> = None;
    let mut best_d2 = i64::MAX;
    for &rc in mon_rects {
        if rc.right <= rc.left || rc.bottom <= rc.top {
            continue;
        }
        let dx = if x < rc.left {
            (rc.left - x) as i64
        } else if x >= rc.right {
            (x - (rc.right - 1)) as i64
        } else {
            0
        };
        let dy = if y < rc.top {
            (rc.top - y) as i64
        } else if y >= rc.bottom {
            (y - (rc.bottom - 1)) as i64
        } else {
            0
        };
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = Some(rc);
        }
    }
    best.unwrap_or(RECT {
        left: 0,
        top: 0,
        right: vw.max(1),
        bottom: vh.max(1),
    })
}

struct VirtualScreenCapture {
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    bgra: Vec<u8>,
    mon_rects: Vec<RECT>,
    work_rects: Vec<RECT>,
}

/// 逐屏抓取虚拟桌面 32-bit top-down BGRA，同时返回以 `(vx, vy)` 为原点的局部显示器与工作区边界列表
fn capture_virtual_screen_with_monitors() -> Option<VirtualScreenCapture> {
    unsafe {
        let fallback = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let mon_infos = enum_display_monitors_info();
        let mons: Vec<RECT> = mon_infos.iter().map(|m| m.monitor).collect();
        let (vx, vy, vw, vh) = compute_virtual_bounds(&mons, fallback);
        if vw <= 0 || vh <= 0 {
            return None;
        }
        let hdc_scr = GetDC(null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_scr);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [zeroed()],
        };
        let mut bits: *mut c_void = null_mut();
        let hbm = CreateDIBSection(hdc_scr, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            DeleteDC(hdc_mem);
            ReleaseDC(null_mut(), hdc_scr);
            return None;
        }
        let len = (vw as usize) * (vh as usize) * 4;
        std::ptr::write_bytes(bits, 0, len);
        let old = SelectObject(hdc_mem, hbm);
        if !mons.is_empty() {
            for &rc in &mons {
                let mw = rc.right - rc.left;
                let mh = rc.bottom - rc.top;
                if mw > 0 && mh > 0 {
                    BitBlt(
                        hdc_mem,
                        rc.left - vx,
                        rc.top - vy,
                        mw,
                        mh,
                        hdc_scr,
                        rc.left,
                        rc.top,
                        SRCCOPY | CAPTUREBLT,
                    );
                }
            }
        } else {
            BitBlt(hdc_mem, 0, 0, vw, vh, hdc_scr, vx, vy, SRCCOPY | CAPTUREBLT);
        }
        GdiFlush();

        let mut out = vec![0u8; len];
        copy_nonoverlapping(bits.cast::<u8>(), out.as_mut_ptr(), len);
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }

        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(null_mut(), hdc_scr);

        let local_mons = mon_infos
            .iter()
            .map(|m| RECT {
                left: m.monitor.left - vx,
                top: m.monitor.top - vy,
                right: m.monitor.right - vx,
                bottom: m.monitor.bottom - vy,
            })
            .collect();
        let local_works = mon_infos
            .iter()
            .map(|m| RECT {
                left: m.work.left - vx,
                top: m.work.top - vy,
                right: m.work.right - vx,
                bottom: m.work.bottom - vy,
            })
            .collect();
        Some(VirtualScreenCapture {
            vx,
            vy,
            vw,
            vh,
            bgra: out,
            mon_rects: local_mons,
            work_rects: local_works,
        })
    }
}

/// 在全屏桌面上截取 32-bit top-down BGRA，返回 `(vx, vy, vw, vh, bgra)`
pub fn capture_virtual_screen_bgra() -> Option<(i32, i32, i32, i32, Vec<u8>)> {
    if !capture_allowed() {
        return None;
    }
    capture_virtual_screen_with_monitors().map(|c| (c.vx, c.vy, c.vw, c.vh, c.bgra))
}

fn valid_frame(w: i32, h: i32, len: usize) -> bool {
    w > 0
        && h > 0
        && (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .is_some_and(|n| n <= len)
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        dc: HDC,
        x: i32,
        y: i32,
        dw: i32,
        dh: i32,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        bits: *const c_void,
        info: *const BITMAPINFO,
        usage: u32,
        rop: u32,
    ) -> i32;
}

/// SAFETY: dc 必须是当前线程上有效的目标 DC。GDI 在此调用中读取 BGRA 数据。
unsafe fn draw_frame(dc: HDC, frame: &[u8], size: (i32, i32), dest: (i32, i32, i32, i32)) -> bool {
    let (w, h) = size;
    let (x, y, dw, dh) = dest;
    if dc.is_null() || !valid_frame(w, h, frame.len()) || dw <= 0 || dh <= 0 {
        return false;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    SetStretchBltMode(dc, HALFTONE);
    crate::core::win32::SetBrushOrgEx(dc, 0, 0, null_mut());
    StretchDIBits(
        dc,
        x,
        y,
        dw,
        dh,
        0,
        0,
        w,
        h,
        frame.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    ) > 0
}

/// 创建未填充像素的 32-bit top-down DIB 位图
unsafe fn create_empty_topdown_dib(hdc: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u8)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [zeroed()],
    };
    let mut bits: *mut c_void = null_mut();
    let hbm = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if hbm.is_null() || bits.is_null() {
        if !hbm.is_null() {
            DeleteObject(hbm);
        }
        return None;
    }
    Some((hbm, bits.cast::<u8>()))
}

/// 将 top-down BGRA 创建为 32-bit DIB 位图（返回 `HBITMAP` 与可直接写像素的地址）
unsafe fn create_topdown_dib_from_bgra(
    hdc: HDC,
    bgra: &[u8],
    w: i32,
    h: i32,
) -> Option<(HBITMAP, *mut u8)> {
    if !valid_frame(w, h, bgra.len()) {
        return None;
    }
    let (hbm, bits) = create_empty_topdown_dib(hdc, w, h)?;
    copy_nonoverlapping(bgra.as_ptr(), bits, (w as usize) * (h as usize) * 4);
    GdiFlush();
    Some((hbm, bits))
}

// ---- 绘制全部矢量与文本标注 ----

unsafe fn draw_vector_annots(hdc: HDC, annots: &[AnnotItem], off_x: i32, off_y: i32) {
    draw_vector_annots_with_draft(hdc, annots, None, off_x, off_y);
}

unsafe fn draw_vector_annots_with_draft(
    hdc: HDC,
    annots: &[AnnotItem],
    draft: Option<&AnnotItem>,
    off_x: i32,
    off_y: i32,
) {
    ensure_gdiplus();
    let mut g: *mut c_void = null_mut();
    let gp_ok = GdipCreateFromHDC(hdc, &mut g) == GP_OK && !g.is_null();
    if gp_ok {
        GdipSetSmoothingMode(g, GP_SMOOTHING_ANTIALIAS);
    }

    for it in annots.iter().chain(draft) {
        if matches!(it.tool, AnnotTool::Mosaic | AnnotTool::Blur) {
            continue;
        }
        let x1 = it.x1 - off_x;
        let y1 = it.y1 - off_y;
        let x2 = it.x2 - off_x;
        let y2 = it.y2 - off_y;
        let rc = norm_rect(x1, y1, x2, y2);
        let rw = (rc.right - rc.left) as f32;
        let rh = (rc.bottom - rc.top) as f32;

        if it.tool == AnnotTool::Text {
            if !it.text.is_empty() {
                let font_px = (14 + it.width * 3).max(14);
                let wf = utf8_to_wide("Microsoft YaHei UI");
                let hf = CreateFontW(
                    -font_px,
                    0,
                    0,
                    0,
                    FW_BOLD,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    wf.as_ptr(),
                );
                let old_f = SelectObject(hdc, hf);
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, rgb(it.r, it.g, it.b));
                let mut tr = RECT {
                    left: x1,
                    top: y1,
                    right: (x1 + 1200),
                    bottom: (y1 + 600),
                };
                let wt = utf8_to_wide(&it.text);
                DrawTextW(
                    hdc,
                    wt.as_ptr(),
                    -1,
                    &mut tr,
                    DT_LEFT | DT_TOP | DT_NOPREFIX,
                );
                SelectObject(hdc, old_f);
                DeleteObject(hf);
            }
            continue;
        }

        if !gp_ok {
            continue;
        }

        let alpha = if it.tool == AnnotTool::Marker {
            115
        } else {
            255
        };
        let col = argb(it.r, it.g, it.b, alpha);
        let pen_w = if it.tool == AnnotTool::Marker {
            (it.width as f32) * 3.4
        } else {
            it.width as f32
        };

        let mut pen: *mut c_void = null_mut();
        if GdipCreatePen1(col, pen_w, GP_UNIT_PIXEL, &mut pen) == GP_OK && !pen.is_null() {
            GdipSetPenStartCap(pen, GP_LINE_CAP_ROUND);
            GdipSetPenEndCap(pen, GP_LINE_CAP_ROUND);
            GdipSetPenLineJoin(pen, GP_LINE_JOIN_ROUND);

            match it.tool {
                AnnotTool::Rect => {
                    if it.filled {
                        let mut br: *mut c_void = null_mut();
                        if GdipCreateSolidFill(argb(it.r, it.g, it.b, 200), &mut br) == GP_OK
                            && !br.is_null()
                        {
                            GdipFillRectangle(g, br, rc.left as f32, rc.top as f32, rw, rh);
                            GdipDeleteBrush(br);
                        }
                    } else {
                        GdipDrawRectangle(g, pen, rc.left as f32, rc.top as f32, rw, rh);
                    }
                }
                AnnotTool::Ellipse => {
                    if it.filled {
                        let mut br: *mut c_void = null_mut();
                        if GdipCreateSolidFill(argb(it.r, it.g, it.b, 200), &mut br) == GP_OK
                            && !br.is_null()
                        {
                            GdipFillEllipse(g, br, rc.left as f32, rc.top as f32, rw, rh);
                            GdipDeleteBrush(br);
                        }
                    } else {
                        GdipDrawEllipse(g, pen, rc.left as f32, rc.top as f32, rw, rh);
                    }
                }
                AnnotTool::Line => {
                    GdipDrawLine(g, pen, x1 as f32, y1 as f32, x2 as f32, y2 as f32);
                }
                AnnotTool::Arrow => {
                    let fx1 = x1 as f32;
                    let fy1 = y1 as f32;
                    let fx2 = x2 as f32;
                    let fy2 = y2 as f32;
                    GdipDrawLine(g, pen, fx1, fy1, fx2, fy2);
                    let ang = (fy2 - fy1).atan2(fx2 - fx1);
                    let head = (8.0 + pen_w * 2.2).max(10.0);
                    let p1x = fx2 - head * (ang - 0.42).cos();
                    let p1y = fy2 - head * (ang - 0.42).sin();
                    let p2x = fx2 - head * (ang + 0.42).cos();
                    let p2y = fy2 - head * (ang + 0.42).sin();
                    GdipDrawLine(g, pen, fx2, fy2, p1x, p1y);
                    GdipDrawLine(g, pen, fx2, fy2, p2x, p2y);
                }
                AnnotTool::Pen | AnnotTool::Marker => {
                    if it.pts.len() >= 2 {
                        let pts: Vec<GpPointF> = it
                            .pts
                            .iter()
                            .map(|&(px, py)| GpPointF {
                                x: (px - off_x) as f32,
                                y: (py - off_y) as f32,
                            })
                            .collect();
                        GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
                    }
                }
                AnnotTool::Number => {
                    let rad = (10 + it.width * 2) as f32;
                    let mut br: *mut c_void = null_mut();
                    if GdipCreateSolidFill(argb(it.r, it.g, it.b, 255), &mut br) == GP_OK
                        && !br.is_null()
                    {
                        GdipFillEllipse(
                            g,
                            br,
                            (x1 as f32) - rad,
                            (y1 as f32) - rad,
                            rad * 2.0,
                            rad * 2.0,
                        );
                        GdipDeleteBrush(br);
                    }
                    let wf = utf8_to_wide("Segoe UI");
                    let hf = CreateFontW(
                        -(rad * 1.25) as i32,
                        0,
                        0,
                        0,
                        FW_BOLD,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        0,
                        0,
                        CLEARTYPE_QUALITY,
                        0,
                        wf.as_ptr(),
                    );
                    let old_f = SelectObject(hdc, hf);
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, rgb(255, 255, 255));
                    let mut tr = RECT {
                        left: x1 - rad as i32 - 2,
                        top: y1 - rad as i32 - 2,
                        right: x1 + rad as i32 + 2,
                        bottom: y1 + rad as i32 + 2,
                    };
                    let wn = utf8_to_wide(&it.num.to_string());
                    DrawTextW(
                        hdc,
                        wn.as_ptr(),
                        -1,
                        &mut tr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    SelectObject(hdc, old_f);
                    DeleteObject(hf);
                }
                _ => {}
            }
            GdipDeletePen(pen);
        }
    }

    if gp_ok {
        GdipDeleteGraphics(g);
    }
}

/// 将选区裁剪出来并按顺序叠加像素级滤镜与矢量标注，输出完整 32-bit BGRA
fn flatten_selection(
    orig_bgra: &[u8],
    vw: i32,
    vh: i32,
    sel: RECT,
    annots: &[AnnotItem],
) -> (i32, i32, Vec<u8>) {
    let (cw, ch, mut crop) = crop_bgra(orig_bgra, vw, vh, sel);
    if cw <= 0 || ch <= 0 {
        return (0, 0, Vec::new());
    }
    let crop_rc = RECT {
        left: 0,
        top: 0,
        right: cw,
        bottom: ch,
    };
    let mut cached_layers: Vec<(AnnotTool, i32, Vec<u8>)> = Vec::new();
    for it in annots {
        if !matches!(it.tool, AnnotTool::Mosaic | AnnotTool::Blur) {
            continue;
        }
        let layer_idx = if let Some(idx) = cached_layers
            .iter()
            .position(|(t, w, _)| *t == it.tool && *w == it.width)
        {
            idx
        } else {
            let (_, layer) = match it.tool {
                AnnotTool::Mosaic => {
                    compute_mosaic_layer(orig_bgra, vw, vh, sel, mosaic_block_for_width(it.width))
                }
                _ => compute_blur_layer(orig_bgra, vw, vh, sel, blur_radius_for_width(it.width)),
            };
            cached_layers.push((it.tool, it.width, layer));
            cached_layers.len() - 1
        };
        let layer = &cached_layers[layer_idx].2;
        if !it.pts.is_empty() {
            let local_pts: Vec<(i32, i32)> = it
                .pts
                .iter()
                .map(|&(px, py)| (px - sel.left, py - sel.top))
                .collect();
            apply_brush_stroke_from_layer(
                &mut crop,
                cw,
                ch,
                crop_rc,
                layer,
                &local_pts,
                brush_radius_for_width(it.width),
                crop_rc,
            );
        } else {
            // 兼容旧的矩形数据格式回退
            let local_rc = norm_rect(
                it.x1 - sel.left,
                it.y1 - sel.top,
                it.x2 - sel.left,
                it.y2 - sel.top,
            );
            if it.tool == AnnotTool::Mosaic {
                apply_mosaic_to_bgra(
                    &mut crop,
                    cw,
                    ch,
                    local_rc,
                    mosaic_block_for_width(it.width),
                );
            } else {
                apply_blur_to_bgra(&mut crop, cw, ch, local_rc, blur_radius_for_width(it.width));
            }
        }
    }

    let has_vectors = annots
        .iter()
        .any(|it| !matches!(it.tool, AnnotTool::Mosaic | AnnotTool::Blur));
    if !has_vectors {
        return (cw, ch, crop);
    }

    unsafe {
        let hdc_scr = GetDC(null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_scr);
        if let Some((hbm, bits)) = create_topdown_dib_from_bgra(hdc_scr, &crop, cw, ch) {
            let old = SelectObject(hdc_mem, hbm);
            draw_vector_annots(hdc_mem, annots, sel.left, sel.top);
            GdiFlush();
            copy_nonoverlapping(bits, crop.as_mut_ptr(), (cw as usize) * (ch as usize) * 4);
            for px in crop.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
        }
        DeleteDC(hdc_mem);
        ReleaseDC(null_mut(), hdc_scr);
    }
    (cw, ch, crop)
}

/// 生成纯文本贴图的 32-bit top-down BGRA 圆角卡片
fn render_text_card_bgra(text: &str) -> (i32, i32, Vec<u8>) {
    unsafe {
        let hdc_scr = GetDC(null_mut());
        let wf = utf8_to_wide("Microsoft YaHei UI");
        let hf = CreateFontW(
            -16,
            0,
            0,
            0,
            FW_NORMAL,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            wf.as_ptr(),
        );
        let old_f = SelectObject(hdc_scr, hf);
        let mut calc = RECT {
            left: 0,
            top: 0,
            right: 520,
            bottom: 0,
        };
        let wt = utf8_to_wide(text);
        DrawTextW(
            hdc_scr,
            wt.as_ptr(),
            -1,
            &mut calc,
            DT_LEFT | DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX,
        );
        let cw = (calc.right - calc.left + 28).clamp(120, 580);
        let ch = (calc.bottom - calc.top + 22).clamp(44, 620);

        let hdc_mem = CreateCompatibleDC(hdc_scr);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cw,
                biHeight: -ch,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [zeroed()],
        };
        let mut bits: *mut c_void = null_mut();
        let hbm = CreateDIBSection(hdc_scr, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
        if !hbm.is_null() && !bits.is_null() {
            let old_bm = SelectObject(hdc_mem, hbm);
            let full = RECT {
                left: 0,
                top: 0,
                right: cw,
                bottom: ch,
            };
            let bg = CreateSolidBrush(rgb(28, 32, 40));
            FillRect(hdc_mem, &full, bg);
            DeleteObject(bg);
            let pen = CreatePen(PS_SOLID, 1, rgb(70, 82, 102));
            let op = SelectObject(hdc_mem, pen);
            let ob = SelectObject(hdc_mem, GetStockObject(NULL_BRUSH));
            crate::ui::win32_ui::Rectangle(hdc_mem, 0, 0, cw, ch);
            SelectObject(hdc_mem, ob);
            SelectObject(hdc_mem, op);
            DeleteObject(pen);

            let old_f2 = SelectObject(hdc_mem, hf);
            SetBkMode(hdc_mem, TRANSPARENT);
            SetTextColor(hdc_mem, rgb(236, 242, 250));
            let mut tr = RECT {
                left: 14,
                top: 11,
                right: cw - 14,
                bottom: ch - 11,
            };
            DrawTextW(
                hdc_mem,
                wt.as_ptr(),
                -1,
                &mut tr,
                DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(hdc_mem, old_f2);
            GdiFlush();
            copy_nonoverlapping(bits.cast::<u8>(), out.as_mut_ptr(), out.len());
            for px in out.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            SelectObject(hdc_mem, old_bm);
            DeleteObject(hbm);
        }
        SelectObject(hdc_scr, old_f);
        DeleteObject(hf);
        DeleteDC(hdc_mem);
        ReleaseDC(null_mut(), hdc_scr);
        (cw, ch, out)
    }
}

// ---- 全局状态容器与持久 GDI 缓存 ----

struct OverlayGdiCache {
    vw: i32,
    vh: i32,
    hdc_back: HDC,
    hbm_back: HBITMAP,
    old_back: HGDIOBJ,
    hdc_dim: HDC,
    hbm_dim: HBITMAP,
    old_dim: HGDIOBJ,
    hdc_work: HDC,
    hbm_work: HBITMAP,
    old_work: HGDIOBJ,
    work_bits: *mut u8,
    hf_badge: HFONT,
    hf_btn: HFONT,
    hf_mag: HFONT,
}

impl Default for OverlayGdiCache {
    fn default() -> Self {
        Self {
            vw: 0,
            vh: 0,
            hdc_back: null_mut(),
            hbm_back: null_mut(),
            old_back: null_mut(),
            hdc_dim: null_mut(),
            hbm_dim: null_mut(),
            old_dim: null_mut(),
            hdc_work: null_mut(),
            hbm_work: null_mut(),
            old_work: null_mut(),
            work_bits: null_mut(),
            hf_badge: null_mut(),
            hf_btn: null_mut(),
            hf_mag: null_mut(),
        }
    }
}

impl Drop for OverlayGdiCache {
    fn drop(&mut self) {
        self.free();
    }
}

impl OverlayGdiCache {
    fn free(&mut self) {
        unsafe {
            if !self.hdc_back.is_null() {
                if !self.old_back.is_null() {
                    SelectObject(self.hdc_back, self.old_back);
                }
                DeleteDC(self.hdc_back);
            }
            if !self.hbm_back.is_null() {
                DeleteObject(self.hbm_back);
            }
            if !self.hdc_dim.is_null() {
                if !self.old_dim.is_null() {
                    SelectObject(self.hdc_dim, self.old_dim);
                }
                DeleteDC(self.hdc_dim);
            }
            if !self.hbm_dim.is_null() {
                DeleteObject(self.hbm_dim);
            }
            if !self.hdc_work.is_null() {
                if !self.old_work.is_null() {
                    SelectObject(self.hdc_work, self.old_work);
                }
                DeleteDC(self.hdc_work);
            }
            if !self.hbm_work.is_null() {
                DeleteObject(self.hbm_work);
            }
            if !self.hf_badge.is_null() {
                DeleteObject(self.hf_badge);
            }
            if !self.hf_btn.is_null() {
                DeleteObject(self.hf_btn);
            }
            if !self.hf_mag.is_null() {
                DeleteObject(self.hf_mag);
            }
        }
        // 逐字段清零而非 `*self = Self::default()`，防止在 Drop::drop 内触发二次析构无限递归
        self.vw = 0;
        self.vh = 0;
        self.hdc_back = null_mut();
        self.hbm_back = null_mut();
        self.old_back = null_mut();
        self.hdc_dim = null_mut();
        self.hbm_dim = null_mut();
        self.old_dim = null_mut();
        self.hdc_work = null_mut();
        self.hbm_work = null_mut();
        self.old_work = null_mut();
        self.work_bits = null_mut();
        self.hf_badge = null_mut();
        self.hf_btn = null_mut();
        self.hf_mag = null_mut();
    }

    unsafe fn init(&mut self, vw: i32, vh: i32, orig_bgra: &[u8]) -> bool {
        self.free();
        let total = (vw as usize).saturating_mul(vh as usize).saturating_mul(4);
        if vw <= 0 || vh <= 0 || orig_bgra.len() < total {
            return false;
        }
        let hdc_scr = GetDC(null_mut());
        if hdc_scr.is_null() {
            return false;
        }

        let mut ok = false;
        'build: {
            self.hdc_back = CreateCompatibleDC(hdc_scr);
            self.hbm_back = CreateCompatibleBitmap(hdc_scr, vw, vh);
            if self.hdc_back.is_null() || self.hbm_back.is_null() {
                break 'build;
            }
            self.old_back = SelectObject(self.hdc_back, self.hbm_back);

            self.hdc_dim = CreateCompatibleDC(hdc_scr);
            let Some((hbm_d, dim_bits)) = create_empty_topdown_dib(hdc_scr, vw, vh) else {
                break 'build;
            };
            self.hbm_dim = hbm_d;
            self.old_dim = SelectObject(self.hdc_dim, self.hbm_dim);
            let dim_dst = std::slice::from_raw_parts_mut(dim_bits, total);
            for (d, s) in dim_dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(orig_bgra[..total].as_chunks::<4>().0)
            {
                d[0] = (((s[0] as u32) * 136) >> 8) as u8;
                d[1] = (((s[1] as u32) * 136) >> 8) as u8;
                d[2] = (((s[2] as u32) * 136) >> 8) as u8;
                d[3] = 255;
            }

            self.hdc_work = CreateCompatibleDC(hdc_scr);
            let Some((hbm_w, work_bits)) = create_topdown_dib_from_bgra(hdc_scr, orig_bgra, vw, vh)
            else {
                break 'build;
            };
            self.hbm_work = hbm_w;
            self.old_work = SelectObject(self.hdc_work, self.hbm_work);
            self.work_bits = work_bits;

            let wf_badge = utf8_to_wide("Segoe UI");
            self.hf_badge = CreateFontW(
                -12,
                0,
                0,
                0,
                FW_MEDIUM,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                wf_badge.as_ptr(),
            );
            let wf_ui = utf8_to_wide("Microsoft YaHei UI");
            self.hf_btn = CreateFontW(
                -12,
                0,
                0,
                0,
                FW_MEDIUM,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                wf_ui.as_ptr(),
            );
            self.hf_mag = CreateFontW(
                -11,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                wf_ui.as_ptr(),
            );
            GdiFlush();
            self.vw = vw;
            self.vh = vh;
            ok = true;
        }
        ReleaseDC(null_mut(), hdc_scr);
        if !ok {
            self.free();
        }
        ok
    }

    unsafe fn work_slice_mut(&mut self) -> Option<&mut [u8]> {
        if self.work_bits.is_null() || self.vw <= 0 || self.vh <= 0 {
            return None;
        }
        let total = (self.vw as usize) * (self.vh as usize) * 4;
        Some(std::slice::from_raw_parts_mut(self.work_bits, total))
    }

    unsafe fn copy_orig(&mut self, orig: &[u8]) {
        if self.work_bits.is_null() || self.vw <= 0 || self.vh <= 0 {
            return;
        }
        let total = (self.vw as usize) * (self.vh as usize) * 4;
        if orig.len() >= total {
            copy_nonoverlapping(orig.as_ptr(), self.work_bits, total);
        }
    }
}

struct FilterLayerCache {
    tool: AnnotTool,
    width: i32,
    roi: RECT,
    bgra: Vec<u8>,
}

#[derive(Default)]
struct OverlayState {
    hwnd: HWND,
    active: bool,
    trans_mode: bool, // true = 截屏直接翻译模式，false = 全能工具栏截屏模式
    #[allow(dead_code)]
    vx: i32,
    #[allow(dead_code)]
    vy: i32,
    vw: i32,
    vh: i32,
    mon_rects: Vec<RECT>,
    work_rects: Vec<RECT>,
    orig_bgra: Vec<u8>,
    gdi: OverlayGdiCache,
    filter_caches: Vec<FilterLayerCache>,
    win_rects: Vec<WindowCandidate>,

    dragging_sel: bool,
    drag_mode: i32, // 0=无, 1=新建, 2=移动, 10..17=8手柄
    drag_start_pt: POINT,
    drag_orig_rc: RECT,
    has_sel: bool,
    sel_rc: RECT,
    hover_win_rc: RECT,
    hover_win_hwnd: isize,
    hover_depth: usize,
    hover_whole_idx: usize,
    hover_levels_len: usize,
    hover_lock_whole: bool,

    cur_tool: AnnotTool,
    cur_size_idx: usize,
    cur_color_idx: usize,
    cur_filled: bool,
    next_num: i32,
    drawing_annot: bool,
    draft_annot: Option<AnnotItem>,
    annots: Vec<AnnotItem>,
    redo_stack: Vec<AnnotItem>,

    hwnd_text_edit: HWND,
    text_edit_pos: POINT,

    btns: Vec<OvBtn>,
    bar_rc: RECT,
    sub_bar_rc: RECT,
    size_rcs: [RECT; 3],
    fill_rc: RECT,
    color_rcs: [RECT; 8],
    hover_btn: i32,
    sub_hover: i32,
    mouse_pt: POINT,
}

#[derive(Clone, Default)]
struct ResultWinState {
    hwnd: HWND,
    img_w: i32,
    img_h: i32,
    bgra_zh: Frame,
    bgra_orig: Frame,
    show_orig: bool,
    zh_text: String,
    en_text: String,
    /// OCR 行框 / 翻译块：结果窗也支持划选取字
    lines: Vec<OcrLine>,
    blocks: Vec<SnipBlock>,
    /// 正在识别（状态栏显示「识别中…」，译文相关按钮禁用）
    translating: bool,
    /// 选字模式（Ctrl+左键进入，与贴图窗共用同一套状态机）
    sel: TextSel,
    zoom: f64,
    hover_btn: i32,
    btn_rcs: [RECT; 7],
    dragging: bool,
    drag_off: POINT,
}

#[derive(Clone)]
struct PinEntry {
    hwnd: HWND,
    img_w: i32,
    img_h: i32,
    bgra_orig: Frame,
    bgra_zh: Frame,
    show_zh: bool,
    translating: bool,
    zh_text: String,
    en_text: String,
    /// OCR 行框/翻译块：Ctrl+左键划选取字用
    lines: Vec<OcrLine>,
    blocks: Vec<SnipBlock>,
    /// 选中态（Ctrl+左键进入）：划字复制、双击复制整图，不关闭贴图
    sel: TextSel,
    zoom: f64,
    alpha: u8,
    hover_trans: bool,
    dragging: bool,
    drag_off: POINT,
}

/// 贴图「选中态」状态机
#[derive(Clone, Default)]
struct TextSel {
    translation_id: usize,
    /// 已进入选中态（描边变蓝、光标 IBeam）
    mode: bool,
    /// 正在拖框
    dragging: bool,
    /// 拖框起止点（窗口客户区坐标）
    from: POINT,
    to: POINT,
    /// 已有确认选区（窗口客户区坐标）
    rect: RECT,
    has_rect: bool,
    /// 选中的文本与语言（true=译图态取中文）
    text: String,
    is_zh: bool,
    /// 行框懒加载中
    loading: bool,
}

#[derive(Default)]
struct SnipManager {
    cfg: SnipCfg,
    classes_registered: bool,
    overlay: OverlayState,
    result: ResultWinState,
    pins: Vec<PinEntry>,
    last_cap_w: i32,
    last_cap_h: i32,
    last_cap_bgra: Frame,
}

thread_local! {
    static SNIP_MGR: RefCell<SnipManager> = RefCell::new(SnipManager::default());
}

pub fn update_snip_cfg(cfg: SnipCfg) {
    SNIP_MGR.with(|m| m.borrow_mut().cfg = cfg);
}

pub fn update_snip_cfg_sub_win(enabled: bool) {
    SNIP_MGR.with(|m| m.borrow_mut().cfg.sub_window = enabled);
}

pub fn has_active_pins() -> bool {
    SNIP_MGR.with(|m| !m.borrow().pins.is_empty())
}

pub fn close_all_pins() {
    let hwnds: Vec<HWND> = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let hs = mgr.pins.iter().map(|p| p.hwnd).collect();
        mgr.pins.clear();
        hs
    });
    for h in hwnds {
        if !h.is_null() {
            unsafe { DestroyWindow(h) };
        }
    }
}

unsafe fn ensure_snip_classes() {
    let already = SNIP_MGR.with(|m| m.borrow().classes_registered);
    if already {
        return;
    }
    let h_inst = GetModuleHandleW(null());
    let reg =
        |name: &str, wnd_proc: crate::ui::win32_ui::WNDPROC, cursor: *const u16, dbl: bool| {
            let cls = utf8_to_wide(name);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW | if dbl { CS_DBLCLKS } else { 0 },
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: h_inst,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), cursor),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
        };
    reg(OVERLAY_CLASS_NAME, overlay_wnd_proc, IDC_CROSS, true);
    reg(RESULT_CLASS_NAME, result_wnd_proc, IDC_ARROW, true);
    reg(PIN_CLASS_NAME, pin_wnd_proc, IDC_ARROW, true);
    SNIP_MGR.with(|m| m.borrow_mut().classes_registered = true);
}

// ---- 顶层窗口自动识别 ----

/// 判断窗口类是否属于任务栏、桌面外壳或系统隐形覆盖层，应从自动窗口框选中排除
pub fn should_skip_auto_window_class(cls: &str) -> bool {
    matches!(
        cls,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Progman"
            | "WorkerW"
            | "Windows.UI.Core.CoreWindow"
            | "EdgeUiInputTopWndClass"
            | "EdgeUiInputWndClass"
            | "ForegroundStaging"
            | "ApplicationManager_DesktopShellWindow"
            | "DummyDwmListenerWindow"
            | "MultitaskingViewFrame"
            | "NotifyIconOverflowWindow"
    )
}

/// 将外部可见窗口局部坐标按所属屏幕工作区裁切，排除底部任务栏与最大化边框外溢
pub fn clip_auto_window_rect(
    local_rc: RECT,
    mon_rects: &[RECT],
    work_rects: &[RECT],
) -> Option<RECT> {
    let rw = local_rc.right - local_rc.left;
    let rh = local_rc.bottom - local_rc.top;
    if rw <= 12 || rh <= 12 {
        return None;
    }
    if mon_rects.is_empty() || mon_rects.len() != work_rects.len() {
        return Some(local_rc);
    }

    let win_area = (rw as i64) * (rh as i64);
    let mut best_inter = 0i64;
    let mut best_work = RECT::default();
    let mut union_work = RECT::default();
    let mut has_union = false;

    for (&mon, &work) in mon_rects.iter().zip(work_rects.iter()) {
        let inter = intersect_rects(local_rc, mon);
        if inter.right <= inter.left || inter.bottom <= inter.top {
            continue;
        }
        let area = ((inter.right - inter.left) as i64) * ((inter.bottom - inter.top) as i64);
        if area > best_inter {
            best_inter = area;
            best_work = work;
        }
        if !has_union {
            union_work = work;
            has_union = true;
        } else {
            union_work.left = union_work.left.min(work.left);
            union_work.top = union_work.top.min(work.top);
            union_work.right = union_work.right.max(work.right);
            union_work.bottom = union_work.bottom.max(work.bottom);
        }
    }

    if best_inter <= 0 {
        return None;
    }

    let clipped = if (best_inter as i128) * 100 >= (win_area as i128) * 80 {
        intersect_rects(local_rc, best_work)
    } else {
        intersect_rects(local_rc, union_work)
    };
    if clipped.right - clipped.left > 12 && clipped.bottom - clipped.top > 12 {
        Some(clipped)
    } else {
        None
    }
}

/// 自动识别窗口候选（含顶层窗口句柄、顶层窗口矩形以及该窗口内部的子窗口、顶部工具栏、标题栏、客户区等）
#[derive(Clone, Debug, Default)]
pub struct WindowCandidate {
    pub hwnd: isize,
    pub top_rect: RECT,
    pub sub_rects: Vec<RECT>,
}

impl From<RECT> for WindowCandidate {
    fn from(top_rect: RECT) -> Self {
        Self {
            hwnd: 0,
            top_rect,
            sub_rects: Vec::new(),
        }
    }
}

/// 当前鼠标坐标下按面积从小到大排列的嵌套候选层级链
#[derive(Clone, Debug, Default)]
pub struct HoverHierarchy {
    pub win_hwnd: isize,
    pub levels: Vec<RECT>,
    pub whole_win_idx: usize,
}

/// 判断坐标是否位于窗口左、右、下外框边缘热区（保留顶部工具栏，靠左/右/下边时自然选中整窗）
pub fn is_on_window_frame_edge(whole_rc: RECT, x: i32, y: i32) -> bool {
    const EDGE_BAND: i32 = 10;
    let w = whole_rc.right - whole_rc.left;
    let h = whole_rc.bottom - whole_rc.top;
    if w <= EDGE_BAND * 4 || h <= EDGE_BAND * 4 {
        return false;
    }
    x <= whole_rc.left + EDGE_BAND
        || x >= whole_rc.right - EDGE_BAND
        || y >= whole_rc.bottom - EDGE_BAND
}

/// 收集指定坐标 (x, y) 处的嵌套识别层级：
/// 严格按 Z-order 仅锁定最前方命中的顶级窗口；在该窗口内收集由小到大的子分区与整窗矩形，
/// 末尾附加显示器工作区以便滚轮切换扩大选区。
pub fn collect_hover_hierarchy(
    candidates: &[WindowCandidate],
    work_rects: &[RECT],
    x: i32,
    y: i32,
) -> HoverHierarchy {
    let cur_work = work_rects.iter().copied().find(|&r| pt_in_rect(r, x, y));
    if !work_rects.is_empty() && cur_work.is_none() {
        return HoverHierarchy::default();
    }

    let clamp_work = |mut r: RECT| -> RECT {
        if let Some(wk) = cur_work {
            r.top = r.top.max(wk.top);
            r.bottom = r.bottom.min(wk.bottom);
        }
        r
    };

    for cand in candidates {
        if pt_in_rect(cand.top_rect, x, y) {
            let whole_rc = clamp_work(cand.top_rect);
            if whole_rc.right <= whole_rc.left || whole_rc.bottom <= whole_rc.top {
                continue;
            }
            let whole_area = ((whole_rc.right - whole_rc.left) as i64)
                * ((whole_rc.bottom - whole_rc.top) as i64);

            let mut sub_items: Vec<(i64, RECT)> = Vec::new();
            for &sub in &cand.sub_rects {
                if pt_in_rect(sub, x, y) {
                    let s = clamp_work(sub);
                    let w = s.right - s.left;
                    let h = s.bottom - s.top;
                    if w >= 24 && h >= 14 {
                        let area = (w as i64) * (h as i64);
                        if area < whole_area {
                            sub_items.push((area, s));
                        }
                    }
                }
            }
            sub_items.sort_by_key(|item| item.0);

            let mut levels: Vec<RECT> = Vec::new();
            for (_, s) in sub_items {
                let dup = levels.iter().any(|&ex| {
                    (ex.left - s.left).abs() <= 2
                        && (ex.top - s.top).abs() <= 2
                        && (ex.right - s.right).abs() <= 2
                        && (ex.bottom - s.bottom).abs() <= 2
                });
                if !dup {
                    levels.push(s);
                }
            }

            let whole_win_idx = levels.len();
            levels.push(whole_rc);

            if let Some(wk) = cur_work {
                let wk_area = ((wk.right - wk.left) as i64) * ((wk.bottom - wk.top) as i64);
                if wk_area > whole_area {
                    levels.push(wk);
                }
            }

            return HoverHierarchy {
                win_hwnd: cand.hwnd,
                levels,
                whole_win_idx,
            };
        }
    }

    if let Some(wk) = cur_work {
        HoverHierarchy {
            win_hwnd: 0,
            levels: vec![wk],
            whole_win_idx: 0,
        }
    } else {
        HoverHierarchy::default()
    }
}

/// 根据层级状态与修饰键刷新 Overlay 悬停窗口高亮框
fn update_overlay_hover_state(ov: &mut OverlayState, x: i32, y: i32, shift_down: bool) {
    let hier = collect_hover_hierarchy(&ov.win_rects, &ov.work_rects, x, y);
    if hier.levels.is_empty() {
        ov.hover_win_rc = RECT::default();
        ov.hover_win_hwnd = 0;
        ov.hover_depth = 0;
        ov.hover_whole_idx = 0;
        ov.hover_levels_len = 0;
        ov.hover_lock_whole = false;
        return;
    }

    if hier.win_hwnd != ov.hover_win_hwnd {
        ov.hover_win_hwnd = hier.win_hwnd;
        ov.hover_depth = 0;
        ov.hover_lock_whole = false;
    }

    let whole_rc = hier.levels[hier.whole_win_idx];
    let idx = if ov.hover_lock_whole {
        if ov.hover_depth > ov.hover_whole_idx {
            hier.levels.len() - 1
        } else {
            hier.whole_win_idx
        }
    } else if shift_down || is_on_window_frame_edge(whole_rc, x, y) {
        hier.whole_win_idx
    } else {
        ov.hover_depth.min(hier.levels.len() - 1)
    };

    ov.hover_depth = idx;
    ov.hover_whole_idx = hier.whole_win_idx;
    ov.hover_levels_len = hier.levels.len();
    ov.hover_win_rc = hier.levels[idx];
}

/// 通过滚轮步进 (delta != 0) 或 Tab 键 (toggle_whole) 切换子分区与整窗层级
fn step_overlay_hover_level(ov: &mut OverlayState, delta: isize, toggle_whole: bool) -> bool {
    if ov.has_sel {
        return false;
    }
    let hier = collect_hover_hierarchy(&ov.win_rects, &ov.work_rects, ov.mouse_pt.x, ov.mouse_pt.y);
    if hier.levels.len() <= 1 {
        return false;
    }
    let max_idx = hier.levels.len() - 1;
    let cur_idx = ov.hover_depth.min(max_idx);
    let next_idx = if toggle_whole {
        if cur_idx < hier.whole_win_idx {
            hier.whole_win_idx
        } else {
            0
        }
    } else if delta > 0 {
        (cur_idx + (delta as usize)).min(max_idx)
    } else if delta < 0 {
        cur_idx.saturating_sub((-delta) as usize)
    } else {
        cur_idx
    };

    ov.hover_win_hwnd = hier.win_hwnd;
    ov.hover_depth = next_idx;
    ov.hover_whole_idx = hier.whole_win_idx;
    ov.hover_levels_len = hier.levels.len();
    ov.hover_lock_whole = next_idx >= hier.whole_win_idx;
    ov.hover_win_rc = hier.levels[next_idx];
    next_idx != cur_idx
}

/// 按 Z-order 与所在显示器工作区选取鼠标悬停的自动识别框。
/// 优先命中当前最顶层应用；在该应用内进一步匹配更精准的子区域（如顶部工具栏、功能区面板、客户区），
/// 鼠标在空白边缘时自动回退为整窗大界面；鼠标在任务栏上不高亮，空白桌面回退所在显示器工作区。
pub fn pick_hover_window_rect(
    candidates: &[WindowCandidate],
    work_rects: &[RECT],
    x: i32,
    y: i32,
) -> RECT {
    let hier = collect_hover_hierarchy(candidates, work_rects, x, y);
    hier.levels.first().copied().unwrap_or_default()
}

/// 收集顶级窗口内部的子窗口以及推导出的顶部栏（标题栏/工具栏/标签栏）与客户区
unsafe fn collect_child_and_toolbar_rects(hwnd: HWND, top_rc: RECT, vx: i32, vy: i32) -> Vec<RECT> {
    let mut out = Vec::new();

    // 1. 通过 GetClientRect 和 ClientToScreen 计算顶部非客户区（标题栏、菜单栏、顶部工具条）与客户区
    let mut cl_rc = RECT::default();
    if GetClientRect(hwnd, &mut cl_rc) != 0 && cl_rc.right > 0 && cl_rc.bottom > 0 {
        let mut pt = POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut pt);
        let cl_screen_left = pt.x - vx;
        let cl_screen_top = pt.y - vy;
        let cl_screen_right = cl_screen_left + (cl_rc.right - cl_rc.left);
        let cl_screen_bottom = cl_screen_top + (cl_rc.bottom - cl_rc.top);
        let cl_local = RECT {
            left: cl_screen_left,
            top: cl_screen_top,
            right: cl_screen_right,
            bottom: cl_screen_bottom,
        };
        let client_inter = intersect_rects(top_rc, cl_local);

        // 如果客户区顶部高于顶级窗口顶部至少 16px，说明上方有标题栏/菜单栏/顶部工具条
        if client_inter.top - top_rc.top >= 16 && client_inter.top - top_rc.top <= 200 {
            let top_bar = RECT {
                left: top_rc.left,
                top: top_rc.top,
                right: top_rc.right,
                bottom: client_inter.top,
            };
            out.push(top_bar);
        }
        // 客户区自身也是有效候选区域（若尺寸合理）
        if client_inter.right - client_inter.left >= 32
            && client_inter.bottom - client_inter.top >= 24
        {
            out.push(client_inter);
        }
    }

    // 2. 枚举所有可见子窗口（包括工具栏 ToolbarWindow32、ReBarWindow32、各类子控件和子面板）
    struct ChildCtx {
        top_rc: RECT,
        vx: i32,
        vy: i32,
        sub_list: Vec<RECT>,
    }
    unsafe extern "system" fn child_cb(chwnd: HWND, lp: LPARAM) -> i32 {
        let ctx = &mut *(lp as *mut ChildCtx);
        if IsWindowVisible(chwnd) == 0 {
            return 1;
        }
        let ex_style = GetWindowLongPtrW(chwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TRANSPARENT) != 0 {
            return 1;
        }
        let mut rc = RECT::default();
        if GetWindowRect(chwnd, &mut rc) == 0 {
            return 1;
        }
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw < 24 || ch < 14 {
            return 1;
        }
        let local = RECT {
            left: rc.left - ctx.vx,
            top: rc.top - ctx.vy,
            right: rc.right - ctx.vx,
            bottom: rc.bottom - ctx.vy,
        };
        let inter = intersect_rects(local, ctx.top_rc);
        let iw = inter.right - inter.left;
        let ih = inter.bottom - inter.top;
        if iw >= 24 && ih >= 14 {
            ctx.sub_list.push(inter);

            // 如果该子窗口顶部在顶级窗口下方 16~200px 处，且宽度占顶级窗口大部（>=70%）：
            // 典型为浏览器内容渲染窗口、IDE/代码编辑器视图。
            // 那么它上方的横条区域即为该软件的顶部标签栏/地址栏/工具栏区！
            let top_gap = inter.top - ctx.top_rc.top;
            let top_w = ctx.top_rc.right - ctx.top_rc.left;
            if (16..=200).contains(&top_gap) && iw * 10 >= top_w * 7 {
                let derived_top_bar = RECT {
                    left: ctx.top_rc.left,
                    top: ctx.top_rc.top,
                    right: ctx.top_rc.right,
                    bottom: inter.top,
                };
                ctx.sub_list.push(derived_top_bar);
            }
        }
        if ctx.sub_list.len() >= 64 {
            0
        } else {
            1
        }
    }

    let mut child_ctx = ChildCtx {
        top_rc,
        vx,
        vy,
        sub_list: Vec::new(),
    };
    EnumChildWindows(hwnd, child_cb, (&mut child_ctx as *mut ChildCtx) as LPARAM);
    out.extend(child_ctx.sub_list);

    // 3. 去重与规范化
    let mut cleaned = Vec::new();
    for r in out {
        let rw = r.right - r.left;
        let rh = r.bottom - r.top;
        let tw = top_rc.right - top_rc.left;
        let th = top_rc.bottom - top_rc.top;
        if (rw - tw).abs() <= 2 && (rh - th).abs() <= 2 {
            continue;
        }
        if rw < 24 || rh < 14 {
            continue;
        }
        let dup = cleaned.iter().any(|&c: &RECT| {
            (c.left - r.left).abs() <= 2
                && (c.top - r.top).abs() <= 2
                && (c.right - r.right).abs() <= 2
                && (c.bottom - r.bottom).abs() <= 2
        });
        if !dup {
            cleaned.push(r);
        }
    }
    if cleaned.len() > 40 {
        cleaned.truncate(40);
    }
    cleaned
}

unsafe fn enum_visible_windows(
    fg_root: HWND,
    vx: i32,
    vy: i32,
    mon_rects: &[RECT],
    work_rects: &[RECT],
    sub_window_enabled: bool,
) -> Vec<WindowCandidate> {
    // 1. 优先按 Windows 原生 Z-order 链获取顶层窗口列表 (从最顶到底)
    let mut z_hwnds = Vec::new();
    let mut cur = GetTopWindow(GetDesktopWindow());
    if cur.is_null() {
        cur = GetTopWindow(null_mut());
    }
    while !cur.is_null() {
        z_hwnds.push(cur);
        cur = GetWindow(cur, GW_HWNDNEXT);
    }

    // 2. 结合 EnumWindows 兜底补充可能未挂在直接桌面子链中的顶层窗口
    struct EnumCtx {
        seen: Vec<HWND>,
    }
    unsafe extern "system" fn append_enum_cb(hwnd: HWND, lp: LPARAM) -> i32 {
        let ctx = &mut *(lp as *mut EnumCtx);
        if !ctx.seen.contains(&hwnd) {
            ctx.seen.push(hwnd);
        }
        1
    }
    let mut enum_ctx = EnumCtx { seen: z_hwnds };
    EnumWindows(append_enum_cb, (&mut enum_ctx as *mut EnumCtx) as LPARAM);

    let own_pid = GetCurrentProcessId();
    let mut topmost_cands = Vec::new();
    let mut normal_cands = Vec::new();

    for hwnd in enum_ctx.seen {
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            continue;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == own_pid {
            continue;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TRANSPARENT) != 0 {
            continue;
        }
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        ) == 0
            && cloaked != 0
        {
            continue;
        }
        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if cls_len > 0 {
            let cls = wide_to_utf8(&cls_buf[..cls_len as usize]);
            if should_skip_auto_window_class(&cls) {
                continue;
            }
        }
        let mut rc = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rc as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) != 0
            && GetWindowRect(hwnd, &mut rc) == 0
        {
            continue;
        }
        let local_rc = RECT {
            left: rc.left - vx,
            top: rc.top - vy,
            right: rc.right - vx,
            bottom: rc.bottom - vy,
        };
        if let Some(clipped) = clip_auto_window_rect(local_rc, mon_rects, work_rects) {
            let sub_rects = if sub_window_enabled {
                collect_child_and_toolbar_rects(hwnd, clipped, vx, vy)
            } else {
                Vec::new()
            };
            let cand = WindowCandidate {
                hwnd: hwnd as isize,
                top_rect: clipped,
                sub_rects,
            };
            if (ex_style & WS_EX_TOPMOST) != 0 {
                topmost_cands.push(cand);
            } else {
                normal_cands.push(cand);
            }
        }
    }

    // 3. 前台窗口优先提权：若截图瞬间的前台窗口处于常规窗口列表中，将其置于常规窗口最前列
    if !fg_root.is_null() {
        let fg_root_isize = fg_root as isize;
        if let Some(pos) = normal_cands.iter().position(|c| c.hwnd == fg_root_isize) {
            let fg_cand = normal_cands.remove(pos);
            normal_cands.insert(0, fg_cand);
        }
    }

    // 4. 组合最终物理 Z-order 候选列表：系统置顶窗口在前，常规窗口（前台窗口首位）在后
    let mut list = topmost_cands;
    list.extend(normal_cands);

    if !list.is_empty() {
        let top3: Vec<String> = list
            .iter()
            .take(4)
            .map(|c| {
                format!(
                    "0x{:x}({},{},{},{})",
                    c.hwnd, c.top_rect.left, c.top_rect.top, c.top_rect.right, c.top_rect.bottom
                )
            })
            .collect();
        log_write(
            "截屏",
            &format!(
                "物理Z-order顶层窗口 [{}]: {}",
                list.len(),
                top3.join(" -> ")
            ),
        );
    }

    list
}

// ---- 工具栏布局与命中 ----

fn tool_to_btn(t: AnnotTool) -> i32 {
    match t {
        AnnotTool::None => 0,
        AnnotTool::Rect => BTN_RECT,
        AnnotTool::Ellipse => BTN_ELLIPSE,
        AnnotTool::Line => BTN_LINE,
        AnnotTool::Arrow => BTN_ARROW,
        AnnotTool::Pen => BTN_PEN,
        AnnotTool::Marker => BTN_MARKER,
        AnnotTool::Number => BTN_NUMBER,
        AnnotTool::Text => BTN_TEXT,
        AnnotTool::Mosaic => BTN_MOSAIC,
        AnnotTool::Blur => BTN_BLUR,
    }
}

fn layout_overlay_toolbar(ov: &mut OverlayState) {
    ov.btns.clear();
    let sel = norm_rect(
        ov.sel_rc.left,
        ov.sel_rc.top,
        ov.sel_rc.right,
        ov.sel_rc.bottom,
    );
    let specs: [(i32, i32, &str, &str); 17] = [
        (BTN_RECT, 28, "", "矩形"),
        (BTN_ELLIPSE, 28, "", "椭圆"),
        (BTN_LINE, 28, "", "直线"),
        (BTN_ARROW, 28, "", "箭头"),
        (BTN_PEN, 28, "", "画笔"),
        (BTN_MARKER, 28, "", "荧光笔"),
        (BTN_NUMBER, 28, "", "序号"),
        (BTN_TEXT, 28, "", "文字"),
        (BTN_MOSAIC, 28, "", "马赛克"),
        (BTN_BLUR, 28, "", "模糊"),
        (BTN_UNDO, 28, "", "撤销 (Ctrl+Z)"),
        (BTN_REDO, 28, "", "重做 (Ctrl+Y)"),
        (
            BTN_SAVE,
            44,
            "保存",
            "Ctrl+S 另存为 / Ctrl+Shift+S 快速保存",
        ),
        (BTN_PIN, 44, "贴图", "贴图到屏幕 (F3)"),
        (BTN_TRANS, 44, "翻译", "识别选区英文并翻译 (F2)"),
        (BTN_CANCEL, 44, "取消", "取消截屏 (Esc)"),
        (BTN_COPY, 52, "完成", "完成并复制到剪贴板 (Enter)"),
    ];
    let gap = 3i32;
    let total_w: i32 =
        specs.iter().map(|s| s.1).sum::<i32>() + gap * ((specs.len() as i32) - 1) + 20;
    let bar_h = 34;
    let has_sub = ov.cur_tool != AnnotTool::None;
    let extra_h = if has_sub { 38 } else { 0 };
    let mon_x = ((sel.left + sel.right) / 2).clamp(0, (ov.vw - 1).max(0));
    let mon_y = (sel.bottom - 1).clamp(sel.top.clamp(0, (ov.vh - 1).max(0)), (ov.vh - 1).max(0));
    let mon = monitor_bounds_for_point(&ov.mon_rects, ov.vw, ov.vh, mon_x, mon_y);
    let min_x = mon.left + 8;
    let max_x = (mon.right - total_w - 8).max(min_x);
    let bx = (sel.right - total_w).clamp(min_x, max_x);
    let mut by = sel.bottom + 8;
    if by + bar_h + extra_h > mon.bottom - 6 {
        by = (sel.top - bar_h - 8 - extra_h).max(mon.top + 6);
    }
    ov.bar_rc = RECT {
        left: bx,
        top: by,
        right: bx + total_w,
        bottom: by + bar_h,
    };

    let mut x = bx + 6;
    for (idx, (id, w, lbl, tip)) in specs.into_iter().enumerate() {
        if idx == 10 || idx == 12 {
            x += 5;
        }
        ov.btns.push(OvBtn {
            id,
            rect: RECT {
                left: x,
                top: by + 3,
                right: x + w,
                bottom: by + 31,
            },
            label: lbl,
            tip,
        });
        x += w + gap;
    }

    if has_sub {
        let sub_w = 344;
        let sub_max_x = (mon.right - sub_w - 8).max(min_x);
        let sx = bx.clamp(min_x, sub_max_x);
        let sy = by + bar_h + 4;
        ov.sub_bar_rc = RECT {
            left: sx,
            top: sy,
            right: sx + sub_w,
            bottom: sy + 32,
        };
        let mut rx = sx + 8;
        for slot in &mut ov.size_rcs {
            *slot = RECT {
                left: rx,
                top: sy + 4,
                right: rx + 24,
                bottom: sy + 28,
            };
            rx += 28;
        }
        ov.fill_rc = RECT {
            left: rx + 4,
            top: sy + 4,
            right: rx + 48,
            bottom: sy + 28,
        };
        let mut cx = if matches!(ov.cur_tool, AnnotTool::Rect | AnnotTool::Ellipse) {
            rx + 58
        } else {
            rx + 8
        };
        for slot in &mut ov.color_rcs {
            *slot = RECT {
                left: cx,
                top: sy + 6,
                right: cx + 20,
                bottom: sy + 26,
            };
            cx += 24;
        }
    } else {
        ov.sub_bar_rc = RECT::default();
    }
}

fn ensure_filter_layer(ov: &mut OverlayState, tool: AnnotTool, width: i32) -> Option<usize> {
    if !matches!(tool, AnnotTool::Mosaic | AnnotTool::Blur) {
        return None;
    }
    let roi = if ov.has_sel {
        norm_rect(
            ov.sel_rc.left,
            ov.sel_rc.top,
            ov.sel_rc.right,
            ov.sel_rc.bottom,
        )
    } else {
        RECT {
            left: 0,
            top: 0,
            right: ov.vw,
            bottom: ov.vh,
        }
    };
    if roi.right <= roi.left || roi.bottom <= roi.top {
        return None;
    }
    if let Some(idx) = ov
        .filter_caches
        .iter()
        .position(|c| c.tool == tool && c.width == width && rect_eq(c.roi, roi))
    {
        return Some(idx);
    }
    let (layer_rc, bgra) = match tool {
        AnnotTool::Mosaic => compute_mosaic_layer(
            &ov.orig_bgra,
            ov.vw,
            ov.vh,
            roi,
            mosaic_block_for_width(width),
        ),
        _ => compute_blur_layer(
            &ov.orig_bgra,
            ov.vw,
            ov.vh,
            roi,
            blur_radius_for_width(width),
        ),
    };
    if bgra.is_empty() {
        return None;
    }
    ov.filter_caches.push(FilterLayerCache {
        tool,
        width,
        roi: layer_rc,
        bgra,
    });
    Some(ov.filter_caches.len() - 1)
}

fn apply_brush_segment_to_work(
    ov: &mut OverlayState,
    tool: AnnotTool,
    width: i32,
    p0: (i32, i32),
    p1: (i32, i32),
) {
    let Some(idx) = ensure_filter_layer(ov, tool, width) else {
        return;
    };
    let sel = norm_rect(
        ov.sel_rc.left,
        ov.sel_rc.top,
        ov.sel_rc.right,
        ov.sel_rc.bottom,
    );
    let layer_rc = ov.filter_caches[idx].roi;
    let layer = &ov.filter_caches[idx].bgra;
    let vw = ov.vw;
    let vh = ov.vh;
    let r = brush_radius_for_width(width);
    if let Some(dst) = unsafe { ov.gdi.work_slice_mut() } {
        stamp_brush_capsule(dst, vw, vh, layer_rc, layer, p0, p1, r, sel);
    }
}

fn rebuild_work_bits(ov: &mut OverlayState) {
    struct PixelStroke {
        tool: AnnotTool,
        width: i32,
        rect: RECT,
        pts: Vec<(i32, i32)>,
    }

    unsafe { ov.gdi.copy_orig(&ov.orig_bgra) };
    let mut pixel_strokes: Vec<PixelStroke> = Vec::new();
    for it in &ov.annots {
        if matches!(it.tool, AnnotTool::Mosaic | AnnotTool::Blur) {
            pixel_strokes.push(PixelStroke {
                tool: it.tool,
                width: it.width,
                rect: norm_rect(it.x1, it.y1, it.x2, it.y2),
                pts: it.pts.clone(),
            });
        }
    }
    if let Some(d) = &ov.draft_annot {
        if matches!(d.tool, AnnotTool::Mosaic | AnnotTool::Blur) {
            pixel_strokes.push(PixelStroke {
                tool: d.tool,
                width: d.width,
                rect: norm_rect(d.x1, d.y1, d.x2, d.y2),
                pts: d.pts.clone(),
            });
        }
    }
    if pixel_strokes.is_empty() {
        return;
    }
    let sel = norm_rect(
        ov.sel_rc.left,
        ov.sel_rc.top,
        ov.sel_rc.right,
        ov.sel_rc.bottom,
    );
    let vw = ov.vw;
    let vh = ov.vh;
    for st in pixel_strokes {
        let Some(idx) = ensure_filter_layer(ov, st.tool, st.width) else {
            continue;
        };
        let layer_rc = ov.filter_caches[idx].roi;
        let layer = &ov.filter_caches[idx].bgra;
        let r = brush_radius_for_width(st.width);
        if let Some(dst) = unsafe { ov.gdi.work_slice_mut() } {
            if !st.pts.is_empty() {
                apply_brush_stroke_from_layer(dst, vw, vh, layer_rc, layer, &st.pts, r, sel);
            } else if st.tool == AnnotTool::Mosaic {
                apply_mosaic_to_bgra(dst, vw, vh, st.rect, mosaic_block_for_width(st.width));
            } else {
                apply_blur_to_bgra(dst, vw, vh, st.rect, blur_radius_for_width(st.width));
            }
        }
    }
}

// ---- 启动区域截屏 / 截屏翻译 ----

pub fn start_snip_translate() {
    start_overlay(true);
}

pub fn start_snip_capture() {
    start_overlay(false);
}

pub fn capture_allowed() -> bool {
    let policy = SNIP_MGR.with(|m| m.borrow().cfg.capture);
    policy.allowed()
}

fn start_overlay(trans_mode: bool) {
    if !capture_allowed() {
        return;
    }
    let active = SNIP_MGR.with(|m| m.borrow().overlay.active);
    if active {
        return;
    }
    let Some(VirtualScreenCapture {
        vx,
        vy,
        vw,
        vh,
        bgra,
        mon_rects,
        work_rects,
    }) = capture_virtual_screen_with_monitors()
    else {
        return;
    };
    log_write(
        "截屏",
        &format!("虚拟桌面 ({vx},{vy}) {vw}x{vh} 屏幕数={}", mon_rects.len()),
    );
    unsafe { ensure_snip_classes() };
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let fg_root = if !fg_hwnd.is_null() {
        unsafe { GetAncestor(fg_hwnd, GA_ROOT) }
    } else {
        null_mut()
    };
    let sub_win_enabled = SNIP_MGR.with(|m| m.borrow().cfg.sub_window);
    let win_rects =
        unsafe { enum_visible_windows(fg_root, vx, vy, &mon_rects, &work_rects, sub_win_enabled) };

    let mut cur = POINT::default();
    unsafe { GetCursorPos(&mut cur) };
    let init_mouse = POINT {
        x: (cur.x - vx).clamp(0, (vw - 1).max(0)),
        y: (cur.y - vy).clamp(0, (vh - 1).max(0)),
    };
    let init_hover_win =
        pick_hover_window_rect(&win_rects, &work_rects, init_mouse.x, init_mouse.y);

    let mut gdi = OverlayGdiCache::default();
    if !unsafe { gdi.init(vw, vh, &bgra) } {
        return;
    }

    SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        mgr.overlay = OverlayState {
            active: true,
            trans_mode,
            vx,
            vy,
            vw,
            vh,
            mon_rects,
            work_rects,
            orig_bgra: bgra,
            gdi,
            filter_caches: Vec::new(),
            win_rects,
            hover_win_rc: init_hover_win,
            cur_tool: AnnotTool::None,
            cur_size_idx: 1,
            cur_color_idx: 0,
            next_num: 1,
            hover_btn: 0,
            sub_hover: 0,
            mouse_pt: init_mouse,
            ..Default::default()
        };
        update_overlay_hover_state(&mut mgr.overlay, init_mouse.x, init_mouse.y, false);
    });

    unsafe {
        let h_inst = GetModuleHandleW(null());
        let cls = utf8_to_wide(OVERLAY_CLASS_NAME);
        let title = utf8_to_wide("");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            vx,
            vy,
            vw,
            vh,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if hwnd.is_null() {
            SNIP_MGR.with(|m| m.borrow_mut().overlay = OverlayState::default());
            return;
        }
        SNIP_MGR.with(|m| m.borrow_mut().overlay.hwnd = hwnd);
        SetWindowPos(hwnd, HWND_TOPMOST, vx, vy, vw, vh, SWP_SHOWWINDOW);
        ShowWindow(hwnd, SW_SHOW);
        crate::ui::win32_ui::SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

fn close_overlay() {
    let (hwnd, edt) = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let h = mgr.overlay.hwnd;
        let e = mgr.overlay.hwnd_text_edit;
        mgr.overlay = OverlayState::default();
        (h, e)
    });
    unsafe {
        if !edt.is_null() {
            DestroyWindow(edt);
        }
        if !hwnd.is_null() {
            DestroyWindow(hwnd);
        }
    }
}

unsafe fn take_and_commit_inline_text_edit() {
    let (edt, txt, pos, rgb_c, width) = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let ov = &mut mgr.overlay;
        let e = ov.hwnd_text_edit;
        if e.is_null() {
            return (null_mut(), String::new(), POINT::default(), (0, 0, 0), 0);
        }
        let txt = get_window_text(e).trim().to_string();
        ov.hwnd_text_edit = null_mut();
        (
            e,
            txt,
            ov.text_edit_pos,
            ANNOT_COLORS[ov.cur_color_idx],
            SIZE_WIDTHS[ov.cur_size_idx],
        )
    });
    if edt.is_null() {
        return;
    }
    // 借用释放后再销毁 Win32 控件，彻底防止 DestroyWindow 同步消息重入 SNIP_MGR
    DestroyWindow(edt);
    if !txt.is_empty() {
        SNIP_MGR.with(|m| {
            let ov = &mut m.borrow_mut().overlay;
            ov.annots.push(AnnotItem {
                tool: AnnotTool::Text,
                x1: pos.x,
                y1: pos.y,
                x2: pos.x,
                y2: pos.y,
                pts: Vec::new(),
                r: rgb_c.0,
                g: rgb_c.1,
                b: rgb_c.2,
                width,
                filled: false,
                num: 0,
                text: txt,
            });
            ov.redo_stack.clear();
        });
    }
}

unsafe extern "system" fn text_edit_subclass(
    hwnd: HWND,
    msg: UINT,
    wp: WPARAM,
    lp: LPARAM,
    _id: UINT_PTR,
    _ref: DWORD_PTR,
) -> LRESULT {
    if msg == WM_KEYDOWN && wp as i32 == VK_ESCAPE {
        let p = crate::ui::win32_ui::GetParent(hwnd);
        let e = SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            let old = mgr.overlay.hwnd_text_edit;
            mgr.overlay.hwnd_text_edit = null_mut();
            old
        });
        if !e.is_null() {
            DestroyWindow(e);
        }
        if !p.is_null() {
            InvalidateRect(p, null(), 0);
        }
        return 0;
    }
    if msg == WM_KEYDOWN
        && wp as i32 == VK_RETURN
        && (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) == 0
    {
        let p = crate::ui::win32_ui::GetParent(hwnd);
        take_and_commit_inline_text_edit();
        if !p.is_null() {
            InvalidateRect(p, null(), 0);
        }
        return 0;
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// 获取当前有效选区（优先已框选区域，其次悬停窗口矩形）
fn active_overlay_sel_rect(ov: &OverlayState) -> Option<RECT> {
    let rc = if ov.has_sel {
        norm_rect(
            ov.sel_rc.left,
            ov.sel_rc.top,
            ov.sel_rc.right,
            ov.sel_rc.bottom,
        )
    } else if ov.hover_win_rc.right - ov.hover_win_rc.left >= 4
        && ov.hover_win_rc.bottom - ov.hover_win_rc.top >= 4
    {
        norm_rect(
            ov.hover_win_rc.left,
            ov.hover_win_rc.top,
            ov.hover_win_rc.right,
            ov.hover_win_rc.bottom,
        )
    } else {
        return None;
    };
    if rc.right - rc.left >= 4 && rc.bottom - rc.top >= 4 {
        Some(rc)
    } else {
        None
    }
}

/// 切换遮罩层标注工具并重排工具栏
fn toggle_overlay_tool(ov: &mut OverlayState, tool: AnnotTool) {
    ov.cur_tool = if ov.cur_tool == tool {
        AnnotTool::None
    } else {
        tool
    };
    layout_overlay_toolbar(ov);
}

/// 数字键（含小键盘）转标注工具
fn hotkey_to_annot_tool(vk: i32) -> AnnotTool {
    match vk {
        0x31 | 0x61 => AnnotTool::Rect,
        0x32 | 0x62 => AnnotTool::Ellipse,
        0x33 | 0x63 => AnnotTool::Line,
        0x34 | 0x64 => AnnotTool::Arrow,
        0x35 | 0x65 => AnnotTool::Pen,
        0x36 | 0x66 => AnnotTool::Marker,
        0x37 | 0x67 => AnnotTool::Number,
        0x38 | 0x68 => AnnotTool::Text,
        0x39 | 0x69 => AnnotTool::Mosaic,
        0x30 | 0x60 => AnnotTool::Blur,
        _ => AnnotTool::None,
    }
}

/// 通知主窗口在提示栏临时闪烁显示操作反馈
fn notify_main_hint(hwnd_main: isize, msg: &str) {
    if hwnd_main != 0 {
        dispatch::post(hwnd_main as usize, WM_APP_FLASH_HINT, 0, msg.to_string());
    }
}

fn notify_mgr_hint(msg: &str) {
    let hwnd_main = SNIP_MGR.with(|m| m.borrow().cfg.hwnd_main);
    notify_main_hint(hwnd_main, msg);
}

/// 时间戳 PNG 文件名主干（快速保存与复制自动保存共用）：KuaiYiNG_YYYYMMDD_HHMMSS
fn png_timestamp_stem() -> String {
    unsafe {
        let mut st = zeroed();
        crate::core::win32::GetLocalTime(&mut st);
        format!(
            "KuaiYiNG_{:04}{:02}{:02}_{:02}{:02}{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        )
    }
}

/// 复制图片时自动保存 PNG（设置「复制图片自动保存」开关，存到截图保存目录）。
/// 返回提示后缀：未启用→空串；成功→「，已自动保存」；失败→「，自动保存失败」。
/// 文件名与快速保存一致；同秒多次复制追加 _2/_3 序号避免覆盖。
fn auto_save_copied_image(bgra: &[u8], w: i32, h: i32) -> String {
    let (enabled, dir) = SNIP_MGR.with(|m| {
        let c = &m.borrow().cfg;
        (c.copy_auto_save, c.save_dir.clone())
    });
    if !enabled {
        return String::new();
    }
    if dir.trim().is_empty() || w <= 0 || h <= 0 || bgra.is_empty() {
        return "，自动保存失败".to_string();
    }
    let _ = std::fs::create_dir_all(&dir);
    let stem = png_timestamp_stem();
    let mut path = PathBuf::from(&dir).join(format!("{stem}.png"));
    let mut n = 2;
    while path.exists() {
        path = PathBuf::from(&dir).join(format!("{stem}_{n}.png"));
        n += 1;
    }
    if save_bgra_as_png(&path, bgra, w, h) {
        log_write("截图", &format!("复制自动保存 {}", path.display()));
        "，已自动保存".to_string()
    } else {
        log_write("截图", &format!("复制自动保存失败 {}", path.display()));
        "，自动保存失败".to_string()
    }
}

/// 复制文本时自动追加（设置「复制文本自动保存」开关，存到 缓存目录\copied.txt）。
/// 返回提示后缀，语义同 auto_save_copied_image。
fn auto_save_copied_text(text: &str) -> String {
    let (enabled, dir) = SNIP_MGR.with(|m| {
        let c = &m.borrow().cfg;
        (c.text_auto_save, c.cache_dir.clone())
    });
    if !enabled {
        return String::new();
    }
    if crate::core::copylog::append_copied_text(&dir, text) {
        "，已自动保存".to_string()
    } else {
        "，自动保存失败".to_string()
    }
}

const COPY_FAILED: &str = "复制失败，请稍后重试";

fn copy_snip_text(hwnd: HWND, text: &str) -> Option<String> {
    if !set_clipboard_text(text) {
        let msg = if text.is_empty() {
            "暂无可复制的文字"
        } else {
            COPY_FAILED
        };
        show_toast(hwnd, msg, Tone::Warn);
        return None;
    }
    Some(auto_save_copied_text(text))
}

fn copy_snip_image(hwnd: HWND, bgra: &[u8], w: i32, h: i32) -> Option<String> {
    if !set_clipboard_bgra(bgra, w, h) {
        show_toast(hwnd, COPY_FAILED, Tone::Warn);
        return None;
    }
    Some(auto_save_copied_image(bgra, w, h))
}

fn finish_selection_action(action: i32) {
    unsafe { take_and_commit_inline_text_edit() };
    let (cw, ch, sx, sy, flat_bgra, cfg) = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let Some(sel) = active_overlay_sel_rect(&mgr.overlay) else {
            return (0, 0, 0, 0, Frame::default(), mgr.cfg.clone());
        };
        let sx = mgr.overlay.vx + sel.left;
        let sy = mgr.overlay.vy + sel.top;
        let (cw, ch, flat) = flatten_selection(
            &mgr.overlay.orig_bgra,
            mgr.overlay.vw,
            mgr.overlay.vh,
            sel,
            &mgr.overlay.annots,
        );
        let flat = Arc::new(flat);
        if cw > 0 && ch > 0 {
            mgr.last_cap_w = cw;
            mgr.last_cap_h = ch;
            mgr.last_cap_bgra = flat.clone();
        }
        (cw, ch, sx, sy, flat, mgr.cfg.clone())
    });

    close_overlay();
    if cw <= 0 || ch <= 0 || flat_bgra.is_empty() {
        return;
    }

    match action {
        BTN_COPY => {
            if set_clipboard_bgra(&flat_bgra, cw, ch) {
                let suffix = auto_save_copied_image(&flat_bgra, cw, ch);
                notify_main_hint(cfg.hwnd_main, &format!("（已复制截图{suffix}）"));
            } else {
                notify_main_hint(cfg.hwnd_main, COPY_FAILED);
            }
        }
        BTN_SAVE => {
            let now = format!("{}.png", png_timestamp_stem());
            let quick_save = (unsafe { GetAsyncKeyState(VK_SHIFT) } as u16 & 0x8000) != 0;
            let save_path = if quick_save && !cfg.save_dir.is_empty() {
                let _ = std::fs::create_dir_all(&cfg.save_dir);
                Some(
                    PathBuf::from(&cfg.save_dir)
                        .join(&now)
                        .to_string_lossy()
                        .into_owned(),
                )
            } else {
                save_file_dialog_png(cfg.hwnd_main as HWND, &cfg.save_dir, &now)
            };
            if let Some(p) = save_path {
                if save_bgra_as_png(&p, &flat_bgra, cw, ch) {
                    if quick_save {
                        let fname = PathBuf::from(&p)
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or(now);
                        notify_main_hint(cfg.hwnd_main, &format!("（已保存：{}）", fname));
                    } else {
                        notify_main_hint(cfg.hwnd_main, "（截图已保存）");
                    }
                } else {
                    notify_main_hint(cfg.hwnd_main, "（截图保存失败）");
                }
            }
        }
        BTN_PIN | BTN_TRANS => {
            let hwnd = pin::create_shared_pin(
                Some((sx, sy)),
                cw,
                ch,
                flat_bgra,
                String::new(),
                String::new(),
            );
            if hwnd.is_null() {
                notify_main_hint(cfg.hwnd_main, "贴图窗口创建失败");
            } else if action == BTN_TRANS {
                start_pin_translate(hwnd);
            }
        }
        _ => {}
    }
}

struct SnipDonePayload {
    res: SnipResult,
}

/// 结果窗口保留原图，只把译图和文本发回 UI。
fn start_result_translate(target: HWND, w: i32, h: i32, bgra: Frame, cfg: SnipCfg) {
    let target_raw = target as usize;
    let accepted = runtime::submit(Key::Image(target_raw), move |token| {
        let res = translate_image(&bgra, w, h, &cfg.translator(), &cfg.cache_dir, &token);
        dispatch::post_task(
            token,
            cfg.hwnd_main as usize,
            WM_APP_SNIP_DONE,
            target_raw,
            SnipDonePayload { res },
        );
    });
    SNIP_MGR.with(|m| m.borrow_mut().result.translating = accepted);
    if !accepted {
        show_toast(target, "图片任务已满，请稍后重试", Tone::Error);
    }
    unsafe { InvalidateRect(target, null(), 0) };
}

fn classify_snip_error(err: &str) -> (Tone, String) {
    let e = err.trim();
    if e.contains("未识别到文本") || e.contains("未识别到文字") {
        (Tone::Warn, "未识别到文字".to_string())
    } else if e.contains("未检测到需要翻译的英文") || e.contains("英文") {
        (Tone::Warn, "未识别到英文，已保留原图".to_string())
    } else {
        let brief: String = e.chars().take(40).collect();
        (Tone::Error, format!("翻译失败：{brief}"))
    }
}

/// 主线程收到截屏 OCR 结果消息时调用
///
/// `wp` = 目标结果窗句柄
pub fn handle_snip_done_message(wp: WPARAM, lp: LPARAM) {
    let Some(payload) = dispatch::take_task::<SnipDonePayload>(WM_APP_SNIP_DONE, wp, lp) else {
        return;
    };
    let target = wp as HWND;
    if target.is_null() || !SNIP_MGR.with(|m| m.borrow().result.hwnd == target) {
        return;
    }
    SNIP_MGR.with(|m| m.borrow_mut().result.translating = false);
    unsafe { InvalidateRect(target, null(), 0) };

    if !payload.res.ok {
        log_write("截屏OCR", &payload.res.err);
        let (tone, msg) = classify_snip_error(&payload.res.err);
        show_toast(target, &msg, tone);
        return;
    }
    let res = payload.res;
    SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let r = &mut mgr.result;
        r.bgra_zh = Arc::new(res.bgra_out);
        r.zh_text = res.zh_text;
        r.en_text = res.en_text;
        r.lines = res.lines;
        r.blocks = res.blocks;
        r.show_orig = false;
    });
}

#[allow(dead_code)]
fn unused_keep() {
    let _ = (
        gp_fill_round_rect,
        gp_round_card,
        PS_DASH,
        WM_KILLFOCUS,
        WM_MOUSEACTIVATE,
        MA_NOACTIVATE,
        WM_CHAR,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hit_test_handles_and_disable_whole_rect_drag() {
        let sel = RECT {
            left: 100,
            top: 100,
            right: 300,
            bottom: 300,
        };

        // 1. 四个角点（10=TL, 12=TR, 14=BR, 16=BL）
        assert_eq!(hit_test_handles(sel, 100, 100), 10);
        assert_eq!(hit_test_handles(sel, 300, 100), 12);
        assert_eq!(hit_test_handles(sel, 300, 300), 14);
        assert_eq!(hit_test_handles(sel, 100, 300), 16);

        // 2. 边框上的任意位置（即使偏离中点，也可顺畅拖动边界）
        assert_eq!(hit_test_handles(sel, 150, 100), 11); // T
        assert_eq!(hit_test_handles(sel, 250, 102), 11); // T（带边框容差）
        assert_eq!(hit_test_handles(sel, 300, 180), 13); // R
        assert_eq!(hit_test_handles(sel, 200, 300), 15); // B
        assert_eq!(hit_test_handles(sel, 100, 220), 17); // L

        // 3. 选区内部：不属于边界手柄，不返回任何手柄编号
        assert_eq!(hit_test_handles(sel, 200, 200), 0);
        assert_eq!(hit_test_handles(sel, 150, 150), 0);
        assert!(pt_in_rect(sel, 200, 200));

        // 4. 选区外部远距离
        assert_eq!(hit_test_handles(sel, 50, 50), 0);
        assert!(!pt_in_rect(sel, 50, 50));
    }

    #[test]
    fn test_norm_rect_crop_and_mosaic_blur() {
        let rc = norm_rect(50, 40, 10, 20);
        assert_eq!((rc.left, rc.top, rc.right, rc.bottom), (10, 20, 50, 40));

        // 构造 8x8 BGRA 测试图（左上四分之一红，其余蓝）
        let mut img = vec![0u8; 8 * 8 * 4];
        for y in 0..8 {
            for x in 0..8 {
                let off = (y * 8 + x) * 4;
                if x < 4 && y < 4 {
                    img[off] = 0;
                    img[off + 1] = 0;
                    img[off + 2] = 200;
                    img[off + 3] = 255;
                } else {
                    img[off] = 200;
                    img[off + 1] = 0;
                    img[off + 2] = 0;
                    img[off + 3] = 255;
                }
            }
        }
        let (cw, ch, mut sub) = crop_bgra(
            &img,
            8,
            8,
            RECT {
                left: 0,
                top: 0,
                right: 6,
                bottom: 6,
            },
        );
        assert_eq!((cw, ch), (6, 6));
        apply_mosaic_to_bgra(
            &mut sub,
            cw,
            ch,
            RECT {
                left: 0,
                top: 0,
                right: 4,
                bottom: 4,
            },
            4,
        );
        assert_eq!(sub[2], 200);
        apply_blur_to_bgra(
            &mut sub,
            cw,
            ch,
            RECT {
                left: 2,
                top: 2,
                right: 6,
                bottom: 6,
            },
            2,
        );
        // 混合交界处应既有 R 又有 B
        let mid_off = (3 * 6 + 3) * 4;
        assert!(sub[mid_off] > 0 && sub[mid_off + 2] > 0);
    }

    #[test]
    fn test_brush_mosaic_and_blur_capsule_stroke() {
        // 构造 32x32 黑白棋盘测试图（4x4 格子）
        let w = 32;
        let h = 32;
        let mut orig = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                let dark = ((x / 4) + (y / 4)) % 2 == 0;
                let v = if dark { 20u8 } else { 220u8 };
                orig[off] = v;
                orig[off + 1] = v;
                orig[off + 2] = v;
                orig[off + 3] = 255;
            }
        }
        let full_rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };

        // 1. 画笔式马赛克（斜线轨迹）
        let (m_rc, m_layer) = compute_mosaic_layer(&orig, w, h, full_rc, 8);
        let mut dst_mosaic = orig.clone();
        let pts = vec![(8, 8), (22, 22)];
        apply_brush_stroke_from_layer(&mut dst_mosaic, w, h, m_rc, &m_layer, &pts, 5, full_rc);
        // 轨迹内部某点（如 (15,15)）应变为灰阶均值 ~120，而不是原始极端值 20 或 220
        let in_off = ((15 * w + 15) * 4) as usize;
        assert!(
            dst_mosaic[in_off] > 50 && dst_mosaic[in_off] < 190,
            "马赛克轨迹内像素值异常: {}",
            dst_mosaic[in_off]
        );
        // 远离轨迹的角落 (0, 30) 应保持原图不变
        let out_off = ((30 * w) * 4) as usize;
        assert_eq!(
            &dst_mosaic[out_off..out_off + 3],
            &orig[out_off..out_off + 3]
        );

        // 2. 画笔式模糊（单点点击生效）
        let (b_rc, b_layer) = compute_blur_layer(&orig, w, h, full_rc, 4);
        let mut dst_blur = orig.clone();
        apply_brush_stroke_from_layer(&mut dst_blur, w, h, b_rc, &b_layer, &[(16, 16)], 4, full_rc);
        let center_off = ((16 * w + 16) * 4) as usize;
        assert_ne!(dst_blur[center_off], orig[center_off]);
        assert_eq!(&dst_blur[out_off..out_off + 3], &orig[out_off..out_off + 3]);

        // 3. flatten_selection 集成验证：画笔标注输出与选区外部隔离
        let sel = RECT {
            left: 4,
            top: 4,
            right: 28,
            bottom: 28,
        };
        let annots = vec![
            AnnotItem {
                tool: AnnotTool::Mosaic,
                x1: 10,
                y1: 10,
                x2: 20,
                y2: 20,
                pts: vec![(10, 10), (20, 20)],
                r: 0,
                g: 0,
                b: 0,
                width: 2,
                filled: false,
                num: 0,
                text: String::new(),
            },
            AnnotItem {
                tool: AnnotTool::Blur,
                x1: 22,
                y1: 10,
                x2: 22,
                y2: 10,
                pts: vec![(22, 10)],
                r: 0,
                g: 0,
                b: 0,
                width: 2,
                filled: false,
                num: 0,
                text: String::new(),
            },
        ];
        let (cw, ch, flat) = flatten_selection(&orig, w, h, sel, &annots);
        assert_eq!((cw, ch), (24, 24));
        // 原图全局 (15, 15) 对应局部 (11, 11) 在马赛克轨迹上
        let flat_in = ((11 * cw + 11) * 4) as usize;
        assert!(flat[flat_in] > 50 && flat[flat_in] < 190);
        // 选区左下角局部 (0, 23) 对应全局 (4, 27)，远离所有画笔半径范围（r=10），保持原样
        let flat_corner = (23 * cw * 4) as usize;
        let orig_corner = ((27 * w + 4) * 4) as usize;
        assert_eq!(
            &flat[flat_corner..flat_corner + 3],
            &orig[orig_corner..orig_corner + 3]
        );

        // 验证空缓存及析构路径不发生递归栈溢出
        let mut empty_cache = OverlayGdiCache::default();
        empty_cache.free();
        drop(empty_cache);
    }

    #[test]
    fn test_multimonitor_virtual_bounds_and_asymmetric_clamping() {
        // 1. 异形混合 DPI 双屏（左 2560x1440 + 右 2560x1600）
        let mons_asym = [
            RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            RECT {
                left: 2560,
                top: 0,
                right: 5120,
                bottom: 1600,
            },
        ];
        assert_eq!(
            compute_virtual_bounds(&mons_asym, (0, 0, 1, 1)),
            (0, 0, 5120, 1600)
        );

        // 2. 负坐标左副屏拓扑
        let mons_neg = [
            RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
        ];
        assert_eq!(
            compute_virtual_bounds(&mons_neg, (0, 0, 1, 1)),
            (-1920, 0, 4480, 1440)
        );

        // 3. monitor_bounds_for_point 区分左屏、右屏与左下不可见死角
        let m_left = monitor_bounds_for_point(&mons_asym, 5120, 1600, 100, 500);
        assert_eq!((m_left.left, m_left.right, m_left.bottom), (0, 2560, 1440));
        let m_right = monitor_bounds_for_point(&mons_asym, 5120, 1600, 3000, 1500);
        assert_eq!(
            (m_right.left, m_right.right, m_right.bottom),
            (2560, 5120, 1600)
        );
        // 点 (1000, 1550) 处于左屏正下方无屏幕覆盖死角，最近屏幕为左屏 (bottom=1440)
        let m_dead = monitor_bounds_for_point(&mons_asym, 5120, 1600, 1000, 1550);
        assert_eq!((m_dead.left, m_dead.right, m_dead.bottom), (0, 2560, 1440));

        // 4. 在左屏底边拉框选时，悬浮工具栏应自动翻转到选区上方且不超过 1440
        let mut ov = OverlayState {
            vw: 5120,
            vh: 1600,
            mon_rects: mons_asym.to_vec(),
            has_sel: true,
            sel_rc: RECT {
                left: 100,
                top: 1300,
                right: 900,
                bottom: 1438,
            },
            ..Default::default()
        };
        layout_overlay_toolbar(&mut ov);
        assert!(ov.bar_rc.bottom <= 1440);
        assert!(ov.bar_rc.left >= 0 && ov.bar_rc.right <= 2560);
    }

    #[test]
    fn test_auto_window_pick_excludes_taskbar_and_follows_zorder() {
        // 1. 屏蔽任务栏与桌面外壳类，保留常规应用窗口类
        assert!(should_skip_auto_window_class("Shell_TrayWnd"));
        assert!(should_skip_auto_window_class("Shell_SecondaryTrayWnd"));
        assert!(should_skip_auto_window_class("Progman"));
        assert!(should_skip_auto_window_class("WorkerW"));
        assert!(should_skip_auto_window_class("Windows.UI.Core.CoreWindow"));
        assert!(!should_skip_auto_window_class("Chrome_WidgetWin_1"));
        assert!(!should_skip_auto_window_class("CabinetWClass"));

        let mons = [
            RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            RECT {
                left: 2560,
                top: 0,
                right: 5120,
                bottom: 1600,
            },
        ];
        let works = [
            RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1392,
            },
            RECT {
                left: 2560,
                top: 0,
                right: 5120,
                bottom: 1528,
            },
        ];

        // 2. 副屏最大化或外溢到任务栏区间的窗口应严格裁切到 work_rects[1]
        let maximized_sec = RECT {
            left: 2552,
            top: -8,
            right: 5128,
            bottom: 1600,
        };
        let clipped = clip_auto_window_rect(maximized_sec, &mons, &works).unwrap();
        assert_eq!(
            (clipped.left, clipped.top, clipped.right, clipped.bottom),
            (2560, 0, 5120, 1528)
        );

        // 3. Z-order 优先：前置大窗口覆盖在后置小窗口上方时，鼠标落在重叠区应命中前窗
        let win_front = RECT {
            left: 2700,
            top: 100,
            right: 3600,
            bottom: 900,
        };
        let win_back_small = RECT {
            left: 2800,
            top: 200,
            right: 3100,
            bottom: 500,
        };
        let z_list = [
            WindowCandidate::from(win_front),
            WindowCandidate::from(win_back_small),
        ];
        let hit_overlap = pick_hover_window_rect(&z_list, &works, 2900, 300);
        assert_eq!(
            (
                hit_overlap.left,
                hit_overlap.top,
                hit_overlap.right,
                hit_overlap.bottom
            ),
            (2700, 100, 3600, 900)
        );

        // 4. 副屏空白桌面命中 work_rects[1]（底部不含 72px 任务栏），副屏任务栏区不产生高亮框
        let hit_desktop = pick_hover_window_rect(&z_list, &works, 4500, 800);
        assert_eq!(
            (
                hit_desktop.left,
                hit_desktop.top,
                hit_desktop.right,
                hit_desktop.bottom
            ),
            (2560, 0, 5120, 1528)
        );
        let hit_taskbar = pick_hover_window_rect(&z_list, &works, 3000, 1560);
        assert_eq!(
            (
                hit_taskbar.left,
                hit_taskbar.top,
                hit_taskbar.right,
                hit_taskbar.bottom
            ),
            (0, 0, 0, 0)
        );

        // 5. 顶部工具栏与子窗口精细选取：大窗口内部包含顶部工具栏与内容区
        let win_ide = WindowCandidate {
            hwnd: 0,
            top_rect: RECT {
                left: 100,
                top: 100,
                right: 1300,
                bottom: 900,
            },
            sub_rects: vec![
                // 顶部工具栏 (高 36px)
                RECT {
                    left: 100,
                    top: 100,
                    right: 1300,
                    bottom: 136,
                },
                // 主编辑内容区 (高 764px)
                RECT {
                    left: 100,
                    top: 136,
                    right: 1300,
                    bottom: 900,
                },
            ],
        };
        let cands = [win_ide];
        // 鼠标停在顶部工具栏上时，精确命中顶部工具栏而不是整个大界面
        let hit_toolbar = pick_hover_window_rect(&cands, &works, 500, 118);
        assert_eq!(
            (
                hit_toolbar.left,
                hit_toolbar.top,
                hit_toolbar.right,
                hit_toolbar.bottom
            ),
            (100, 100, 1300, 136)
        );
        // 鼠标停在内容区时，命中内容区
        let hit_editor = pick_hover_window_rect(&cands, &works, 500, 400);
        assert_eq!(
            (
                hit_editor.left,
                hit_editor.top,
                hit_editor.right,
                hit_editor.bottom
            ),
            (100, 136, 1300, 900)
        );
        // 鼠标停在没有子区域覆盖的边缘时，回退到大窗口自身
        let win_simple = WindowCandidate::from(RECT {
            left: 100,
            top: 100,
            right: 1300,
            bottom: 900,
        });
        let hit_whole = pick_hover_window_rect(&[win_simple], &works, 500, 118);
        assert_eq!(
            (
                hit_whole.left,
                hit_whole.top,
                hit_whole.right,
                hit_whole.bottom
            ),
            (100, 100, 1300, 900)
        );

        // 6. 前台应用（浏览器）与后台应用（文件夹小分区）的严格前后层级遮挡判定：
        // 浏览器在前 (200, 50, 1600, 950)，带顶部标签工具栏 (200, 50, 1600, 90)；
        // 文件夹在后 (100, 100, 1500, 1000)，内部有更小的子分区：左侧树 (100, 150, 300, 950)、文件列表 (300, 150, 1500, 950)
        let front_browser = WindowCandidate {
            hwnd: 0x1001,
            top_rect: RECT {
                left: 200,
                top: 50,
                right: 1600,
                bottom: 950,
            },
            sub_rects: vec![
                RECT {
                    left: 200,
                    top: 50,
                    right: 1600,
                    bottom: 90,
                }, // 顶部标签栏
            ],
        };
        let back_explorer = WindowCandidate {
            hwnd: 0x1002,
            top_rect: RECT {
                left: 100,
                top: 100,
                right: 1500,
                bottom: 1000,
            },
            sub_rects: vec![
                RECT {
                    left: 100,
                    top: 150,
                    right: 300,
                    bottom: 950,
                }, // 左侧导航树
                RECT {
                    left: 300,
                    top: 150,
                    right: 1500,
                    bottom: 950,
                }, // 文件列表视图 (面积更小更诱人)
            ],
        };
        let z_browser_first = [front_browser, back_explorer];

        // A. 鼠标停在浏览器网页内容区 (500, 400)：虽然此点落在后台文件夹的文件列表中，但绝不可穿透，必须命中前置浏览器整窗
        let hit_browser_body = pick_hover_window_rect(&z_browser_first, &works, 500, 400);
        assert_eq!(
            (
                hit_browser_body.left,
                hit_browser_body.top,
                hit_browser_body.right,
                hit_browser_body.bottom
            ),
            (200, 50, 1600, 950)
        );

        // B. 鼠标停在浏览器顶部标签栏 (500, 70)：精确命中浏览器的顶部标签栏
        let hit_browser_tab = pick_hover_window_rect(&z_browser_first, &works, 500, 70);
        assert_eq!(
            (
                hit_browser_tab.left,
                hit_browser_tab.top,
                hit_browser_tab.right,
                hit_browser_tab.bottom
            ),
            (200, 50, 1600, 90)
        );

        // C. 鼠标停在未被浏览器遮挡的文件夹左侧外露区域 (150, 200)：正常命中后台文件夹露出的左侧导航树
        let hit_explorer_tree = pick_hover_window_rect(&z_browser_first, &works, 150, 200);
        assert_eq!(
            (
                hit_explorer_tree.left,
                hit_explorer_tree.top,
                hit_explorer_tree.right,
                hit_explorer_tree.bottom
            ),
            (100, 150, 300, 950)
        );
    }

    #[test]
    fn test_active_overlay_sel_rect_and_tool_hotkey() {
        let mut ov = OverlayState::default();
        assert!(active_overlay_sel_rect(&ov).is_none());

        ov.hover_win_rc = RECT {
            left: 100,
            top: 200,
            right: 400,
            bottom: 500,
        };
        let rc = active_overlay_sel_rect(&ov).expect("悬停窗口应作为回退选区");
        assert_eq!((rc.left, rc.top, rc.right, rc.bottom), (100, 200, 400, 500));

        ov.has_sel = true;
        ov.sel_rc = RECT {
            left: 50,
            top: 60,
            right: 250,
            bottom: 160,
        };
        let rc2 = active_overlay_sel_rect(&ov).expect("已有选区应优先返回");
        assert_eq!(
            (rc2.left, rc2.top, rc2.right, rc2.bottom),
            (50, 60, 250, 160)
        );

        assert_eq!(hotkey_to_annot_tool(0x31), AnnotTool::Rect);
        assert_eq!(hotkey_to_annot_tool(0x64), AnnotTool::Arrow);
        assert_eq!(hotkey_to_annot_tool(0x30), AnnotTool::Blur);
        assert_eq!(hotkey_to_annot_tool(0x41), AnnotTool::None);
    }

    #[test]
    fn test_hover_hierarchy_wheel_tab_and_frame_edge() {
        let works = [RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1400,
        }];
        let folder = WindowCandidate {
            hwnd: 0x2001,
            top_rect: RECT {
                left: 100,
                top: 100,
                right: 1200,
                bottom: 900,
            },
            sub_rects: vec![
                RECT {
                    left: 100,
                    top: 100,
                    right: 1200,
                    bottom: 140,
                }, // 顶部地址/工具栏
                RECT {
                    left: 300,
                    top: 140,
                    right: 1200,
                    bottom: 900,
                }, // 右侧主面板
                RECT {
                    left: 320,
                    top: 200,
                    right: 900,
                    bottom: 800,
                }, // 更小的文件列表视图
            ],
        };
        let mut ov = OverlayState {
            work_rects: works.to_vec(),
            win_rects: vec![folder],
            mouse_pt: POINT { x: 500, y: 400 },
            ..Default::default()
        };

        // 1. 初始默认选中最小分区（文件列表视图）
        update_overlay_hover_state(&mut ov, 500, 400, false);
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (320, 200, 900, 800)
        );

        // 2. 向上滚轮一次：放大到右侧主面板
        assert!(step_overlay_hover_level(&mut ov, 1, false));
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (300, 140, 1200, 900)
        );

        // 3. 再向上滚轮一次：放大到整个文件夹窗口，并自动记忆整窗锁定
        assert!(step_overlay_hover_level(&mut ov, 1, false));
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 900)
        );
        assert!(ov.hover_lock_whole);

        // 4. 在同一文件夹内部移动鼠标到 (520, 420)，依然稳稳锁定整个文件夹窗口
        ov.mouse_pt = POINT { x: 520, y: 420 };
        update_overlay_hover_state(&mut ov, 520, 420, false);
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 900)
        );

        // 5. 按 Tab 键一键切回最小分区
        assert!(step_overlay_hover_level(&mut ov, 0, true));
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (320, 200, 900, 800)
        );
        assert!(!ov.hover_lock_whole);

        // 6. 再按 Tab 键一键切到整窗
        assert!(step_overlay_hover_level(&mut ov, 0, true));
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 900)
        );

        // 7. 解除锁定后，按住 Shift 悬停或靠左/右/下边缘 (104, 400) 直接命中整窗；而在顶部工具栏 (500, 115) 仍命中顶部栏
        assert!(step_overlay_hover_level(&mut ov, -2, false));
        update_overlay_hover_state(&mut ov, 500, 400, true);
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 900)
        );
        update_overlay_hover_state(&mut ov, 104, 400, false);
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 900)
        );
        update_overlay_hover_state(&mut ov, 500, 115, false);
        assert_eq!(
            (
                ov.hover_win_rc.left,
                ov.hover_win_rc.top,
                ov.hover_win_rc.right,
                ov.hover_win_rc.bottom
            ),
            (100, 100, 1200, 140)
        );
    }
    #[test]
    fn test_ocr_line_hit_and_rect_pick() {
        let lines = vec![
            OcrLine {
                x: 10.0,
                y: 10.0,
                w: 100.0,
                h: 20.0,
                text: "File".into(),
                need_trans: true,
            },
            OcrLine {
                x: 10.0,
                y: 40.0,
                w: 120.0,
                h: 20.0,
                text: "Settings".into(),
                need_trans: true,
            },
        ];
        // 点命中
        assert_eq!(hit_ocr_line(&lines, 30.0, 45.0), 1);
        assert_eq!(hit_ocr_line(&lines, 500.0, 500.0), -1);
        // 框选两行：按 y 排序
        let rc = RECT {
            left: 0,
            top: 5,
            right: 200,
            bottom: 70,
        };
        assert_eq!(lines_in_img_rect(&lines, rc), vec![0usize, 1usize]);
        // 只框到第二行
        let rc2 = RECT {
            left: 0,
            top: 35,
            right: 200,
            bottom: 70,
        };
        assert_eq!(lines_in_img_rect(&lines, rc2), vec![1usize]);
    }

    #[test]
    fn test_pin_sel_text_picks_zh_or_en() {
        let lines = vec![OcrLine {
            x: 5.0,
            y: 5.0,
            w: 80.0,
            h: 18.0,
            text: "Save As".into(),
            need_trans: true,
        }];
        let blocks = vec![SnipBlock {
            x: 0,
            y: 0,
            w: 120,
            h: 30,
            en: "Save As".into(),
            zh: "另存为".into(),
            skip_translate: false,
        }];
        let mut pin = PinEntry {
            hwnd: null_mut(),
            img_w: 200,
            img_h: 100,
            bgra_orig: Frame::default(),
            bgra_zh: Frame::default(),
            show_zh: false,
            translating: false,
            zh_text: String::new(),
            en_text: String::new(),
            lines: lines.clone(),
            blocks: blocks.clone(),
            sel: TextSel::default(),
            zoom: 1.0,
            alpha: 255,
            hover_trans: false,
            dragging: false,
            drag_off: POINT::default(),
        };
        let (t, is_zh) = pin_sel_text(&pin, &[0]);
        assert_eq!((t.as_str(), is_zh), ("Save As", false));
        // 切到译图态：同一行取块级中文
        pin.show_zh = true;
        pin.bgra_zh = Arc::new(vec![0; 200 * 100 * 4]);
        let (t2, is_zh2) = pin_sel_text(&pin, &[0]);
        assert_eq!((t2.as_str(), is_zh2), ("另存为", true));
        // 同一块只取一次（两行同块）
        let (t3, _) = pin_sel_text(&pin, &[0, 0]);
        assert_eq!(t3, "另存为");
    }

    #[test]
    fn draw_shared_frame_keeps_bgra_orientation_and_bounds() {
        let src = [
            0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255,
        ];
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let (bm, bits) = create_empty_topdown_dib(dc, 8, 8).unwrap();
            let old = SelectObject(dc, bm);
            assert!(!draw_frame(dc, &src[..15], (2, 2), (0, 0, 8, 8)));
            assert!(draw_frame(dc, &src, (2, 2), (0, 0, 8, 8)));
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits, 256).to_vec();
            SelectObject(dc, old);
            DeleteObject(bm);
            DeleteDC(dc);
            for (offset, expected) in [(0, 0), (28, 4), (224, 8), (252, 12)] {
                assert_eq!(&pixels[offset..offset + 3], &src[expected..expected + 3]);
            }
        }
    }

    #[test]
    fn result_frame_survives_window_close_without_copy() {
        let pixels = vec![42u8; 1920 * 1080 * 4];
        let ptr = pixels.as_ptr();
        let res = ResultWinState {
            bgra_orig: Arc::new(pixels),
            ..Default::default()
        };
        let worker = result_active_bgra(&res);
        assert!(Arc::ptr_eq(&worker, &res.bgra_orig));
        drop(res);
        assert_eq!(worker.as_ptr(), ptr);
        assert_eq!(Arc::strong_count(&worker), 1);
        assert_eq!(worker[0], 42);
    }

    #[test]
    fn test_result_img_roundtrip() {
        // 结果窗：图像 400x300，缩放 1.0，窗口 480x400（含 46 底栏）
        let res = ResultWinState {
            img_w: 400,
            img_h: 300,
            zoom: 1.0,
            ..Default::default()
        };
        let (cw, ch) = (480, 400);
        let (dx, dy) = result_img_origin(&res, cw, ch);
        assert_eq!((dx, dy), (40, 27)); // (480-400)/2=40, (400-46-300)/2=27
                                        // 图像内一点 → 图像坐标
        let (ix, iy) = result_img_pt(&res, cw, ch, 40 + 100, 27 + 50);
        assert!((ix - 100.0).abs() < 0.01 && (iy - 50.0).abs() < 0.01);
        // 图像矩形 → 客户区矩形，再反向取回
        let img_rc = RECT {
            left: 10,
            top: 20,
            right: 110,
            bottom: 60,
        };
        let win = result_win_rc(&res, cw, ch, &img_rc);
        assert_eq!(
            (win.left, win.top, win.right, win.bottom),
            (50, 47, 150, 87)
        );
        let (bx, by) = result_img_pt(&res, cw, ch, win.left, win.bottom);
        assert!((bx - 10.0).abs() < 0.01 && (by - 60.0).abs() < 0.01);
    }

    #[test]
    fn test_sel_text_from_zh_mapping() {
        let lines = vec![
            OcrLine {
                x: 5.0,
                y: 5.0,
                w: 60.0,
                h: 16.0,
                text: "Open".into(),
                need_trans: true,
            },
            OcrLine {
                x: 5.0,
                y: 25.0,
                w: 80.0,
                h: 16.0,
                text: "Recent".into(),
                need_trans: true,
            },
        ];
        let blocks = vec![
            SnipBlock {
                x: 0,
                y: 0,
                w: 100,
                h: 22,
                en: "Open".into(),
                zh: "打开".into(),
                skip_translate: false,
            },
            SnipBlock {
                x: 0,
                y: 22,
                w: 100,
                h: 22,
                en: "Recent".into(),
                zh: "最近".into(),
                skip_translate: false,
            },
        ];
        // 原图态
        let (en, is_zh) = sel_text_from(&lines, &blocks, false, true, &[0, 1]);
        assert_eq!((en.as_str(), is_zh), ("Open\nRecent", false));
        // 译图态
        let (zh, is_zh2) = sel_text_from(&lines, &blocks, true, true, &[0, 1]);
        assert_eq!((zh.as_str(), is_zh2), ("打开\n最近", true));
        // 没有译图时即使 show_zh 也退回英文
        let (fallback, _) = sel_text_from(&lines, &blocks, true, false, &[0]);
        assert_eq!(fallback, "Open");
    }

    #[test]
    fn test_copy_auto_save_image_and_text() {
        let dir = std::env::temp_dir().join("ky_snip_copy_save_test");
        let _ = std::fs::remove_dir_all(&dir);
        let save_dir = dir.join("shots");
        let cache_dir = dir.join("cache");
        let sd = save_dir.to_string_lossy().into_owned();
        let cd = cache_dir.to_string_lossy().into_owned();

        // 开关关闭：不产生文件、不附加提示后缀
        SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            mgr.cfg.save_dir = sd.clone();
            mgr.cfg.cache_dir = cd.clone();
            mgr.cfg.copy_auto_save = false;
            mgr.cfg.text_auto_save = false;
        });
        let bgra = vec![0x80u8; 2 * 2 * 4];
        assert_eq!(auto_save_copied_image(&bgra, 2, 2), "");
        assert_eq!(auto_save_copied_text("dataRcvd"), "");
        assert!(!save_dir.exists());
        assert!(!cache_dir.exists());

        // 开关打开：PNG 落盘，两次复制产生两个不重名文件（同秒自动加 _2）
        SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            mgr.cfg.copy_auto_save = true;
            mgr.cfg.text_auto_save = true;
        });
        assert_eq!(auto_save_copied_image(&bgra, 2, 2), "，已自动保存");
        assert_eq!(auto_save_copied_image(&bgra, 2, 2), "，已自动保存");
        let mut pngs: Vec<String> = std::fs::read_dir(&save_dir)
            .expect("read save_dir")
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        pngs.sort();
        pngs.dedup();
        assert_eq!(pngs.len(), 2);
        assert!(pngs
            .iter()
            .all(|n| n.starts_with("KuaiYiNG_") && n.ends_with(".png")));

        // 文本追加到 缓存目录\copied.txt
        assert_eq!(auto_save_copied_text("dataRcvd"), "，已自动保存");
        let txt = std::fs::read_to_string(cache_dir.join("copied.txt")).expect("read copied.txt");
        assert!(txt.contains("] dataRcvd\n"));

        // 非法尺寸：提示失败但不 panic
        assert_eq!(auto_save_copied_image(&bgra, 0, 2), "，自动保存失败");

        SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            mgr.cfg.copy_auto_save = false;
            mgr.cfg.text_auto_save = false;
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
#[test]
fn disabled_capture_blocks_both_overlay_modes_and_screen_read() {
    let mut cfg = SnipCfg::default();
    cfg.capture.enabled = false;
    update_snip_cfg(cfg);
    assert!(!capture_allowed());
    start_snip_capture();
    start_snip_translate();
    assert!(!SNIP_MGR.with(|m| m.borrow().overlay.active));
    assert!(capture_virtual_screen_bgra().is_none());
    update_snip_cfg(SnipCfg::default());
    assert!(capture_allowed());
}
