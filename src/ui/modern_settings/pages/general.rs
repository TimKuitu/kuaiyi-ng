use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 0: 常规 - 基本 ----
    let mut p0 = PageBuilder::new(pages[0], 0, sc, is_dark, hwnd_tip);
    p0.sec_title("窗口与退出", 26);
    let chk_top = p0.chk(
        "软件窗口永远在最上面",
        ID_CHK_TOP,
        cx,
        58,
        INNER_W,
        Some("开启后翻译主窗口始终置顶显示在其他窗口上方"),
    );
    let chk_close_exit = p0.chk(
        "点击关闭直接退出程序",
        ID_CHK_CLOSE_EXIT,
        cx,
        94,
        INNER_W,
        Some("开启：点右上角关闭直接退出；关闭：隐藏到系统托盘"),
    );
    p0.sec_title("启动与托盘", 168);
    let chk_auto_start = p0.chk(
        "开机自动启动快译NG",
        ID_CHK_AUTO_START,
        cx,
        200,
        INNER_W,
        Some("写入当前用户启动项，登录 Windows 时自动运行"),
    );
    let chk_auto_hide = p0.chk(
        "开机启动后隐藏到托盘",
        ID_CHK_AUTO_HIDE,
        cx,
        236,
        INNER_W,
        Some("仅在开启“开机自动启动”后生效，开机后直接静默隐藏到托盘"),
    );
    p0.static_txt(
        "所有设置修改后立即生效并自动保存，无需点击保存按钮。",
        SET_PAD_L + 4,
        300,
        SET_CONT_W - 8,
        22,
        false,
        TextRole::Hint,
    );
    p0.flush();

    // ---- Page 1: 常规 - 界面 ----
    let mut p1 = PageBuilder::new(pages[1], 1, sc, is_dark, hwnd_tip);
    p1.sec_title("外观与缩放", 26);
    p1.static_txt("界面主题", cx, 62, 82, 22, true, TextRole::Normal);
    let cmb_theme = p1.combo(ID_CMB_THEME, cx + 90, 58, 148, &THEME_PRESETS, None);
    p1.static_txt("字体缩放", cx, 104, 82, 22, true, TextRole::Normal);
    let scale_labels: Vec<String> = UI_SCALE_PRESETS.iter().map(|p| format!("{p}%")).collect();
    let scale_refs: Vec<&str> = scale_labels.iter().map(String::as_str).collect();
    let cmb_scale = p1.combo(
        ID_CMB_SCALE,
        cx + 90,
        100,
        148,
        &scale_refs,
        Some("独立于系统 DPI，整窗按所选百分比等比缩放"),
    );
    p1.static_txt(
        "实时等比缩放翻译窗与设置窗",
        cx + 252,
        104,
        250,
        22,
        true,
        TextRole::Hint,
    );
    let chk_anim = p1.chk(
        "启用界面切换与悬停动效",
        ID_CHK_ANIM,
        cx,
        144,
        INNER_W,
        Some("关闭后切页、开关和悬停将立即响应，无过渡动画"),
    );
    p1.sec_title("主窗口尺寸", 214);
    p1.static_txt("窗口大小", cx, 252, 82, 22, true, TextRole::Normal);
    let edt_win_w = p1.edit(ID_EDT_WIN_W, cx + 90, 248, 74, 28, ES_NUMBER, None);
    p1.static_txt("×", cx + 172, 252, 16, 22, true, TextRole::Hint);
    let edt_win_h = p1.edit(ID_EDT_WIN_H, cx + 194, 248, 74, 28, ES_NUMBER, None);
    p1.static_txt("像素", cx + 276, 252, 44, 22, true, TextRole::Hint);
    p1.btn(
        "恢复默认",
        ID_BTN_RESET_SIZE,
        cx + 332,
        248,
        96,
        28,
        BtnKind::Normal,
    );
    p1.flush();

    // ---- Page 2: 常规 - 行为 ----
    let mut p2 = PageBuilder::new(pages[2], 2, sc, is_dark, hwnd_tip);
    p2.sec_title("召唤、输入与复制行为", 26);
    let chk_summon = p2.chk(
        "热键召唤窗口时出现在鼠标旁边",
        ID_CHK_SUMMON,
        cx,
        60,
        INNER_W,
        Some("按全局热键显示窗口时，自动定位到当前鼠标光标附近"),
    );
    let chk_summon_clear = p2.chk(
        "热键召唤窗口时清空输入区和结果区",
        ID_CHK_SUMMON_CLEAR,
        cx,
        98,
        INNER_W,
        Some("按全局热键召唤主窗口时，自动清空上次的输入与翻译结果"),
    );
    let chk_dbl_clear = p2.chk(
        "双击输入区＝清空输入区",
        ID_CHK_DBL_CLEAR,
        cx,
        136,
        INNER_W,
        Some("开启：双击输入区清空内容；关闭：双击直接按命名规则生成并复制变量名"),
    );
    let chk_text_copy_save = p2.chk(
        "复制文本时自动保存到 copied.txt",
        ID_CHK_TEXT_COPY_SAVE,
        cx,
        174,
        INNER_W,
        Some("命名复制、截图译文/原文复制时，自动追加到 缓存目录\\copied.txt（带时间戳）；缓存目录在「存储」页设置"),
    );
    p2.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.chk_top = chk_top;
        s.chk_close_exit = chk_close_exit;
        s.chk_auto_start = chk_auto_start;
        s.chk_auto_hide = chk_auto_hide;
        s.cmb_theme = cmb_theme;
        s.cmb_scale = cmb_scale;
        s.chk_anim = chk_anim;
        s.edt_win_w = edt_win_w;
        s.edt_win_h = edt_win_h;
        s.chk_summon = chk_summon;
        s.chk_summon_clear = chk_summon_clear;
        s.chk_dbl_clear = chk_dbl_clear;
        s.chk_text_copy_save = chk_text_copy_save;
    });
}
