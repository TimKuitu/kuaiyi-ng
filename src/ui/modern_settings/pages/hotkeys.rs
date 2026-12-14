use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 9: 控制（全局快捷键） ----
    let mut p9 = PageBuilder::new(pages[9], 9, sc, is_dark, hwnd_tip);
    let hk_specs = [
        ("显示/隐藏快译", 24),
        ("上一个历史记录", 66),
        ("下一个历史记录", 108),
        ("复制单词", 150),
        ("直接截图翻译", 192),
        ("截屏（含工具栏）", 234),
        ("贴图到屏幕", 276),
    ];
    let mut lbl_hk_status = [null_mut(); 7];
    for (i, (label, y)) in hk_specs.into_iter().enumerate() {
        p9.static_txt(label, cx, y + 4, 166, 24, true, TextRole::Normal);
        p9.hotkey_box(ID_HK_CTRL_BASE + (i as i32), cx + 172, y, 206, i, false);
        lbl_hk_status[i] = p9.static_txt("", cx + 388, y + 4, 120, 24, true, TextRole::Hint);
    }
    p9.static_txt(
        "按下组合键立即生效，按 Esc/Backspace 清空，红框表示被占用。",
        cx,
        322,
        INNER_W,
        24,
        true,
        TextRole::Hint,
    );
    p9.btn(
        "恢复默认热键",
        ID_BTN_RESET_HOTKEYS,
        cx + 172,
        358,
        128,
        32,
        BtnKind::Normal,
    );
    p9.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.lbl_hk_status = lbl_hk_status;
    });
}
