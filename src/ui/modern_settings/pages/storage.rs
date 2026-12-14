use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 10: 存储 ----
    let mut p10 = PageBuilder::new(pages[10], 10, sc, is_dark, hwnd_tip);
    p10.sec_title("缓存目录与查询历史", 26);
    p10.static_txt(
        "查询历史（上限 200 条）和运行日志保存在此目录，修改后立即生效。",
        cx,
        56,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    let edt_cache = p10.edit(
        ID_EDT_CACHE,
        cx,
        92,
        INNER_W - 108,
        28,
        0,
        Some("存放查询历史（history.txt）与运行日志（run.log）的目录"),
    );
    p10.btn(
        "打开目录",
        ID_BTN_OPEN_CACHE,
        cx + INNER_W - 96,
        92,
        96,
        28,
        BtnKind::Normal,
    );
    p10.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.edt_cache = edt_cache;
    });
}
