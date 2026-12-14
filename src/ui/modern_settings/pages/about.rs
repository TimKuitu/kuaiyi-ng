use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 11: 关于 ----
    let mut p11 = PageBuilder::new(pages[11], 11, sc, is_dark, hwnd_tip);
    p11.sec_title("快译NG", 28);
    let lbl_update_status = p11.static_txt(
        &format!("当前版本 v{APP_VERSION}"),
        cx,
        62,
        INNER_W,
        24,
        true,
        TextRole::Normal,
    );
    p11.static_txt(
        "轻量级 Windows 单文件翻译与编程命名工具（纯 Rust 原生实现）。",
        cx,
        94,
        INNER_W,
        24,
        true,
        TextRole::Hint,
    );
    let btn_check_update = p11.btn(
        "检查更新",
        ID_BTN_CHECK_UPDATE,
        cx,
        142,
        104,
        32,
        BtnKind::Primary,
    );
    p11.btn(
        "GitHub 主页",
        ID_BTN_OPEN_REPO,
        cx + 116,
        142,
        116,
        32,
        BtnKind::Normal,
    );
    p11.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.lbl_update_status = lbl_update_status;
        s.btn_check_update = btn_check_update;
    });
}
