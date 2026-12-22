use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 8: 截屏与贴图 ----
    let mut p8 = PageBuilder::new(pages[8], 8, sc, is_dark, hwnd_tip);
    let enabled = p8.chk(
        "启用截屏",
        ID_CHK_CAPTURE_ENABLED,
        cx,
        22,
        126,
        Some("控制区域截屏和直接截图翻译，剪贴板贴图仍可用"),
    );
    let pause = p8.chk(
        "全屏时暂停截屏",
        ID_CHK_PAUSE_FULLSCREEN,
        cx + 132,
        22,
        182,
        Some("前台应用全屏时释放截屏快捷键，退出全屏后自动恢复"),
    );
    let pause_pin = p8.chk(
        "全屏时暂停贴图",
        ID_CHK_PAUSE_PIN,
        cx + 320,
        22,
        INNER_W - 320,
        Some("全屏时释放贴图快捷键（默认 F3），退出全屏后自动恢复，已有贴图不受影响"),
    );
    let snip_specs = [
        ("区域截屏（含工具栏）", 50, ID_HK_SNIP_CAPTURE, 5usize),
        ("贴图到屏幕", 84, ID_HK_SNIP_PIN, 6usize),
        ("直接截图翻译", 118, ID_HK_SNIP_TRANS, 4usize),
    ];
    let mut lbl_snip_hk_status = [null_mut(); 3];
    for (i, (label, y, cid, hidx)) in snip_specs.into_iter().enumerate() {
        p8.static_txt(label, cx, y + 4, 166, 22, true, TextRole::Normal);
        p8.hotkey_box(cid, cx + 172, y, 206, hidx, true);
        lbl_snip_hk_status[i] = p8.static_txt("", cx + 388, y + 4, 120, 22, true, TextRole::Hint);
    }
    p8.sec_title("截图默认保存位置", 178);
    p8.static_txt(
        "F2 翻译选区 · Ctrl+S 另存 · Ctrl+Shift+S 快速保存 · Ctrl+C 复制 · 贴图内 Ctrl+左键 划字复制",
        cx,
        206,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    let edt_snip_dir = p8.edit(
        ID_EDT_SNIP_DIR,
        cx,
        234,
        INNER_W - 196,
        28,
        0,
        Some("Ctrl+Shift+S 快速保存与「复制图片自动保存」都存到此目录"),
    );
    p8.btn(
        "选择目录",
        ID_BTN_BROWSE_SNIP,
        cx + INNER_W - 186,
        234,
        88,
        28,
        BtnKind::Normal,
    );
    p8.btn(
        "打开目录",
        ID_BTN_OPEN_SNIP,
        cx + INNER_W - 90,
        234,
        90,
        28,
        BtnKind::Normal,
    );
    let chk_snip_copy_save = p8.chk(
        "复制图片时自动保存 PNG 到该目录",
        ID_CHK_SNIP_COPY_SAVE,
        cx,
        266,
        INNER_W,
        Some("截图「完成」复制、贴图/结果窗「复制图片」、划字空白处单击复制整图时，自动按时间戳命名保存 PNG；同秒多次复制自动加序号"),
    );
    p8.sec_title("截屏选项与操作说明", 326);
    let chk_snip_sub_win = p8.chk(
        "自动识别窗口子分区（顶部工具栏/分区与整窗切换）",
        ID_CHK_SNIP_SUB_WIN,
        cx,
        352,
        INNER_W,
        Some("启用后截屏可自动识别窗口内部工具栏与各子分区，随时可通过滚轮或Tab键切换整窗；取消勾选则只选取大窗口"),
    );
    p8.static_txt(
        "• 截屏选区：自动识窗、8向调框、放大镜取色（单按 C 复制色值）",
        cx,
        378,
        INNER_W,
        20,
        true,
        TextRole::Hint,
    );
    p8.static_txt(
        "• 快捷操作：滚轮或Tab切换整窗与分区、Ctrl+C复制、Ctrl+S保存",
        cx,
        398,
        INNER_W,
        20,
        true,
        TextRole::Hint,
    );
    p8.static_txt(
        "• 标注工具：框/圆/线/箭头/画笔/荧光笔/序号/文字/马赛克/模糊",
        cx,
        418,
        INNER_W,
        20,
        true,
        TextRole::Hint,
    );
    p8.static_txt(
        "• 屏幕贴图：支持图文贴图、多图置顶、滚轮缩放与透明度调节",
        cx,
        438,
        INNER_W,
        20,
        true,
        TextRole::Hint,
    );
    let btn_try_capture = p8.btn(
        "立即截屏 (F1)",
        ID_BTN_TRY_CAPTURE,
        cx,
        472,
        200,
        32,
        BtnKind::Primary,
    );
    let btn_try_pin = p8.btn(
        "剪贴板贴图 (F3)",
        ID_BTN_TRY_PIN,
        cx + 214,
        472,
        200,
        32,
        BtnKind::Normal,
    );
    p8.btn(
        "直接截图翻译",
        ID_BTN_TRY_SNIP,
        cx,
        512,
        200,
        32,
        BtnKind::Normal,
    );
    p8.btn(
        "关闭所有贴图",
        ID_BTN_CLOSE_PINS,
        cx + 214,
        512,
        200,
        32,
        BtnKind::Danger,
    );
    p8.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.chk_capture_enabled = enabled;
        s.chk_pause_fullscreen = pause;
        s.chk_pause_pin = pause_pin;
        s.chk_snip_sub_win = chk_snip_sub_win;
        s.chk_snip_copy_save = chk_snip_copy_save;
        s.edt_snip_dir = edt_snip_dir;
        s.lbl_snip_hk_status = lbl_snip_hk_status;
        s.btn_try_capture = btn_try_capture;
        s.btn_try_pin = btn_try_pin;
    });
}
