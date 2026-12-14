use super::*;

// ---- 12 页控件工厂与构造 ----

struct PageBuilder {
    hwnd: HWND,
    page_idx: usize,
    sc: f64,
    is_dark: bool,
    hwnd_tip: HWND,
    ctrls: Vec<CtrlStyleMeta>,
    hotkeys: Vec<HotkeyBoxState>,
    combos: Vec<(HWND, (i32, i32, i32, i32))>,
}

impl PageBuilder {
    fn new(hwnd: HWND, page_idx: usize, sc: f64, is_dark: bool, hwnd_tip: HWND) -> Self {
        Self {
            hwnd,
            page_idx,
            sc,
            is_dark,
            hwnd_tip,
            ctrls: Vec::new(),
            hotkeys: Vec::new(),
            combos: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn static_txt(
        &mut self,
        txt: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        in_card: bool,
        role: TextRole,
    ) -> HWND {
        let cls = utf8_to_wide("STATIC");
        let wt = utf8_to_wide(txt);
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            wt.as_ptr(),
            WS_CHILD | WS_VISIBLE | 0x2000, // SS_NOPREFIX 避免 & 被识别成快捷键
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(h, self.sc),
            self.hwnd,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        self.ctrls.push(CtrlStyleMeta {
            hwnd: ctrl,
            page_idx: self.page_idx,
            in_card,
            role,
            logic_rect: (x, y, w, h),
            ..Default::default()
        });
        ctrl
    }

    unsafe fn sec_title(&mut self, txt: &str, y: i32) {
        self.static_txt(
            &format!("▍ {txt}"),
            SET_PAD_L + CARD_PAD_X,
            y,
            320,
            24,
            true,
            TextRole::Title,
        );
    }

    unsafe fn chk(
        &mut self,
        txt: &str,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        tip: Option<&str>,
    ) -> HWND {
        let cls = utf8_to_wide("BUTTON");
        let wt = utf8_to_wide(txt);
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            wt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x03,
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(26, self.sc),
            self.hwnd,
            id as _,
            null_mut(),
            null_mut(),
        );
        SetWindowSubclass(ctrl, modern_chk_subclass, 0x4348, 0);
        if let Some(t) = tip {
            attach_tooltip(self.hwnd_tip, ctrl, t);
        }
        self.ctrls.push(CtrlStyleMeta {
            hwnd: ctrl,
            page_idx: self.page_idx,
            in_card: true,
            logic_rect: (x, y, w, 26),
            ..Default::default()
        });
        ctrl
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn btn(
        &mut self,
        txt: &str,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        kind: BtnKind,
    ) -> HWND {
        let cls = utf8_to_wide("BUTTON");
        let wt = utf8_to_wide(txt);
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            wt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0B,
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(h, self.sc),
            self.hwnd,
            id as _,
            null_mut(),
            null_mut(),
        );
        SetWindowSubclass(ctrl, modern_btn_subclass, 0x4254, 0);
        self.ctrls.push(CtrlStyleMeta {
            hwnd: ctrl,
            page_idx: self.page_idx,
            in_card: true,
            btn_kind: kind,
            logic_rect: (x, y, w, h),
            ..Default::default()
        });
        ctrl
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn edit(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        extra_style: DWORD,
        tip: Option<&str>,
    ) -> HWND {
        let cls = utf8_to_wide("EDIT");
        let empty = utf8_to_wide("");
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL | extra_style,
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(h, self.sc),
            self.hwnd,
            id as _,
            null_mut(),
            null_mut(),
        );
        SendMessageW(
            ctrl,
            EM_SETMARGINS,
            EC_LEFTMARGIN | EC_RIGHTMARGIN,
            (6 << 16) | 6,
        );
        SetWindowSubclass(ctrl, edit_focus_subclass, 0x4544, 0);
        if let Some(t) = tip {
            attach_tooltip(self.hwnd_tip, ctrl, t);
        }
        self.ctrls.push(CtrlStyleMeta {
            hwnd: ctrl,
            page_idx: self.page_idx,
            in_card: true,
            is_edit_or_hk: true,
            logic_rect: (x, y, w, h),
            ..Default::default()
        });
        ctrl
    }

    unsafe fn hotkey_box(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        hk_idx: usize,
        is_mirror: bool,
    ) -> HWND {
        let cls = utf8_to_wide("EDIT");
        let empty = utf8_to_wide("");
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_READONLY | 0x01, // ES_CENTER
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(28, self.sc),
            self.hwnd,
            id as _,
            null_mut(),
            null_mut(),
        );
        SetWindowSubclass(ctrl, hotkey_edit_subclass, 0x484B, 0);
        self.ctrls.push(CtrlStyleMeta {
            hwnd: ctrl,
            page_idx: self.page_idx,
            in_card: true,
            is_edit_or_hk: true,
            logic_rect: (x, y, w, 28),
            ..Default::default()
        });
        self.hotkeys.push(HotkeyBoxState {
            hwnd: ctrl,
            mod_orig: 0,
            vk: 0,
            is_snip_mirror: is_mirror,
            hk_idx,
        });
        ctrl
    }

    unsafe fn combo(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        items: &[&str],
        tip: Option<&str>,
    ) -> HWND {
        let cls = utf8_to_wide("COMBOBOX");
        let empty = utf8_to_wide("");
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST | CBS_HASSTRINGS,
            spx(x, self.sc),
            spx(y, self.sc),
            spx(w, self.sc),
            spx(200, self.sc),
            self.hwnd,
            id as _,
            null_mut(),
            null_mut(),
        );
        for it in items {
            let wi = utf8_to_wide(it);
            SendMessageW(ctrl, CB_ADDSTRING, 0, wi.as_ptr() as LPARAM);
        }
        set_control_theme(ctrl, if self.is_dark { "DarkMode_CFD" } else { "CFD" });
        if let Some(t) = tip {
            attach_tooltip(self.hwnd_tip, ctrl, t);
        }
        self.combos.push((ctrl, (x, y, w, 200)));
        ctrl
    }

    fn flush(self) {
        SET_UI.with(|st| {
            let mut s = st.borrow_mut();
            s.ctrls.extend(self.ctrls);
            s.hotkeys.extend(self.hotkeys);
            s.combos.extend(self.combos);
        });
    }
}

mod about;
mod dictionaries;
mod general;
mod hotkeys;
mod naming;
mod providers;
mod snip;
mod storage;

pub(super) unsafe fn build_all_pages(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    general::build(pages, hwnd_tip, sc, is_dark);
    providers::build(pages, hwnd_tip, sc, is_dark);
    naming::build(pages, hwnd_tip, sc, is_dark);
    dictionaries::build(pages, hwnd_tip, sc, is_dark);
    snip::build(pages, hwnd_tip, sc, is_dark);
    hotkeys::build(pages, hwnd_tip, sc, is_dark);
    storage::build(pages, hwnd_tip, sc, is_dark);
    about::build(pages, hwnd_tip, sc, is_dark);
}
