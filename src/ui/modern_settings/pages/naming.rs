use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 4: 命名 - 命名规则 ----
    let mut p4 = PageBuilder::new(pages[4], 4, sc, is_dark, hwnd_tip);
    p4.sec_title("词序与动词风格", 26);
    p4.static_txt("词序模式", cx, 62, 82, 22, true, TextRole::Normal);
    let cmb_word_order = p4.combo(
        ID_CMB_WORD_ORDER,
        cx + 90,
        58,
        282,
        &WORD_ORDER_PRESETS,
        Some("控制变量与函数命名中名词与动词/状态的排列顺序"),
    );
    p4.static_txt("切换立即生效", cx + 382, 62, 130, 22, true, TextRole::Hint);
    p4.static_txt("动词缩写", cx, 104, 82, 22, true, TextRole::Normal);
    let cmb_verb_form = p4.combo(
        ID_CMB_VERB_FORM,
        cx + 90,
        100,
        282,
        &VERB_FORM_PRESETS,
        Some("选择动词与完成态缩写风格，可在「缩略词」页微调"),
    );
    p4.static_txt(
        "缩略词页可微调",
        cx + 382,
        104,
        130,
        22,
        true,
        TextRole::Hint,
    );
    let lbl_naming_preview_1 = p4.static_txt(
        "示例：接受的数据 → dataRcvd  |  串口接收的数据 → uartDataRcvd",
        cx,
        144,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    let lbl_naming_preview_2 = p4.static_txt(
        "函数/容器：读取温度 → tempRead  |  接收缓冲区 → recvBuf",
        cx,
        168,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );

    p4.sec_title("命名缩减预算", 224);
    p4.static_txt("最大词数", cx, 264, 96, 22, true, TextRole::Normal);
    let edt_max_words = p4.edit(ID_EDT_MAX_WORDS, cx + 104, 260, 72, 28, ES_NUMBER, None);
    p4.static_txt(
        "默认 4，超出自动按优先级裁剪（1~16）",
        cx + 190,
        264,
        316,
        22,
        true,
        TextRole::Hint,
    );
    p4.static_txt("最大字符数", cx, 306, 96, 22, true, TextRole::Normal);
    let edt_max_chars = p4.edit(ID_EDT_MAX_CHARS, cx + 104, 302, 72, 28, ES_NUMBER, None);
    p4.static_txt(
        "默认 40，超长时优先触发词尾缩写（8~128）",
        cx + 190,
        306,
        316,
        22,
        true,
        TextRole::Hint,
    );

    p4.sec_title("规则优先级说明", 374);
    p4.static_txt(
        "优先级：自定义忽略词 ＞ 自定义缩略词 ＞ 常用词库 ＞ 内置规则",
        cx,
        408,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p4.static_txt(
        "命名风格（snake_case / 驼峰法）与命名对象请在主窗口工具栏直接切换。",
        cx,
        436,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p4.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.edt_max_words = edt_max_words;
        s.edt_max_chars = edt_max_chars;
        s.cmb_word_order = cmb_word_order;
        s.cmb_verb_form = cmb_verb_form;
        s.lbl_naming_preview_1 = lbl_naming_preview_1;
        s.lbl_naming_preview_2 = lbl_naming_preview_2;
    });
}
