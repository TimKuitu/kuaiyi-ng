use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Pages 5/6/7: 缩略词 / 忽略词 / 常用词 ----
    let mut p5 = PageBuilder::new(pages[5], 5, sc, is_dark, hwnd_tip);
    p5.static_txt(
        "原词 → 缩写，例 Initialization → Init（内置已列出）",
        cx,
        18,
        INNER_W,
        22,
        true,
        TextRole::Normal,
    );
    p5.static_txt(
        "可改可删：删行＝该词不再缩写；空白行忽略，点击「应用本页」生效。",
        cx,
        46,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p5.flush();
    let dl_abbr = DictListView::create(
        pages[5],
        DICT_BASE_ABBR,
        DictKind::Abbr,
        "",
        "",
        "搜索原词或缩写…",
        "原词",
        "缩写",
        sc,
        is_dark,
    );
    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        for b in [dl_abbr.btn_clear, dl_abbr.btn_add, dl_abbr.btn_apply] {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 5,
                in_card: false,
                btn_kind: if b == dl_abbr.btn_apply {
                    BtnKind::Primary
                } else {
                    BtnKind::Normal
                },
                ..Default::default()
            });
        }
        for b in dl_abbr.del_btns {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 5,
                in_card: false,
                btn_kind: BtnKind::Danger,
                ..Default::default()
            });
        }
        for lbl in [dl_abbr.lbl_status, dl_abbr.lbl_eq] {
            if !lbl.is_null() {
                s.ctrls.push(CtrlStyleMeta {
                    hwnd: lbl,
                    page_idx: 5,
                    in_card: false,
                    role: TextRole::Hint,
                    ..Default::default()
                });
            }
        }
    });
    DICT_VIEWS.with(|dv| dv.borrow_mut()[0] = Some(dl_abbr));

    let mut p6 = PageBuilder::new(pages[6], 6, sc, is_dark, hwnd_tip);
    p6.static_txt(
        "每行一个英文单词，生成命名时直接删掉（内置泛词已列出）",
        cx,
        18,
        INNER_W,
        22,
        true,
        TextRole::Normal,
    );
    p6.static_txt(
        "删掉某行＝保留该词；中文先经内置词表转英文再判断，点击「应用本页」生效。",
        cx,
        46,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p6.flush();
    let dl_ignore = DictListView::create(
        pages[6],
        DICT_BASE_IGNORE,
        DictKind::Ignore,
        "",
        "",
        "搜索忽略词…",
        "英文单词",
        "",
        sc,
        is_dark,
    );
    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        for b in [dl_ignore.btn_clear, dl_ignore.btn_add, dl_ignore.btn_apply] {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 6,
                in_card: false,
                btn_kind: if b == dl_ignore.btn_apply {
                    BtnKind::Primary
                } else {
                    BtnKind::Normal
                },
                ..Default::default()
            });
        }
        for b in dl_ignore.del_btns {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 6,
                in_card: false,
                btn_kind: BtnKind::Danger,
                ..Default::default()
            });
        }
        if !dl_ignore.lbl_status.is_null() {
            s.ctrls.push(CtrlStyleMeta {
                hwnd: dl_ignore.lbl_status,
                page_idx: 6,
                in_card: false,
                role: TextRole::Hint,
                ..Default::default()
            });
        }
    });
    DICT_VIEWS.with(|dv| dv.borrow_mut()[1] = Some(dl_ignore));

    let mut p7 = PageBuilder::new(pages[7], 7, sc, is_dark, hwnd_tip);
    p7.static_txt(
        "每行一条：中文 → 英文词库，例 串口 → uart（内置已列出）",
        cx,
        18,
        INNER_W,
        22,
        true,
        TextRole::Normal,
    );
    p7.static_txt(
        "改英文＝覆盖内置映射，删行＝停用；可加全新词条，点击「应用本页」生效。",
        cx,
        46,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p7.flush();
    let dl_pref = DictListView::create(
        pages[7],
        DICT_BASE_PREF,
        DictKind::Preferred,
        "",
        "",
        "搜索中文或英文…",
        "中文词",
        "英文词",
        sc,
        is_dark,
    );
    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        for b in [dl_pref.btn_clear, dl_pref.btn_add, dl_pref.btn_apply] {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 7,
                in_card: false,
                btn_kind: if b == dl_pref.btn_apply {
                    BtnKind::Primary
                } else {
                    BtnKind::Normal
                },
                ..Default::default()
            });
        }
        for b in dl_pref.del_btns {
            SetWindowSubclass(b, modern_btn_subclass, 0x4254, 0);
            s.ctrls.push(CtrlStyleMeta {
                hwnd: b,
                page_idx: 7,
                in_card: false,
                btn_kind: BtnKind::Danger,
                ..Default::default()
            });
        }
        for lbl in [dl_pref.lbl_status, dl_pref.lbl_eq] {
            if !lbl.is_null() {
                s.ctrls.push(CtrlStyleMeta {
                    hwnd: lbl,
                    page_idx: 7,
                    in_card: false,
                    role: TextRole::Hint,
                    ..Default::default()
                });
            }
        }
    });
    DICT_VIEWS.with(|dv| dv.borrow_mut()[2] = Some(dl_pref));
}
