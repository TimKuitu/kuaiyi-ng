use super::*;

pub(super) unsafe fn build(pages: &[HWND; 12], hwnd_tip: HWND, sc: f64, is_dark: bool) {
    let cx = SET_PAD_L + CARD_PAD_X;

    // ---- Page 3: 翻译接口 ----
    let mut p3 = PageBuilder::new(pages[3], 3, sc, is_dark, hwnd_tip);
    let chk_ai = p3.chk("AI 接口（OpenAI 格式）", ID_CHK_AI, cx, 26, 228, None);
    let preset_names: Vec<&str> = AI_PRESETS.iter().map(|p| p.name).collect();
    let cmb_ai_preset = p3.combo(ID_CMB_AI_PRESET, cx + 236, 24, 142, &preset_names, None);
    p3.static_txt("地址可带 /v1", cx + 386, 28, 120, 22, true, TextRole::Hint);
    let edt_ai_url = p3.edit(ID_EDT_AI_URL, cx, 64, 250, 28, 0, None);
    p3.static_txt("密钥", cx + 258, 68, 36, 22, true, TextRole::Normal);
    let edt_ai_key = p3.edit(ID_EDT_AI_KEY, cx + 298, 64, 150, 28, ES_PASSWORD, None);
    let btn_toggle_ai_key = p3.btn(
        "显示",
        ID_BTN_TOGGLE_AI_KEY,
        cx + 456,
        64,
        56,
        28,
        BtnKind::Normal,
    );
    p3.static_txt("模型", cx, 108, 40, 22, true, TextRole::Normal);
    let edt_ai_model = p3.edit(ID_EDT_AI_MODEL, cx + 46, 104, 204, 28, 0, None);

    let chk_baidu = p3.chk(
        "百度翻译开放平台（fanyi-api.baidu.com）",
        ID_CHK_BAIDU,
        cx,
        180,
        INNER_W,
        None,
    );
    p3.static_txt("AppID", cx, 220, 56, 22, true, TextRole::Normal);
    let edt_baidu_appid = p3.edit(ID_EDT_BAIDU_APPID, cx + 60, 216, 150, 28, 0, None);
    p3.static_txt("密钥", cx + 218, 220, 38, 22, true, TextRole::Normal);
    let edt_baidu_key = p3.edit(ID_EDT_BAIDU_KEY, cx + 260, 216, 188, 28, ES_PASSWORD, None);
    let btn_toggle_baidu_key = p3.btn(
        "显示",
        ID_BTN_TOGGLE_BAIDU_KEY,
        cx + 456,
        216,
        56,
        28,
        BtnKind::Normal,
    );
    p3.static_txt(
        "接口地址（可选，默认官方）",
        cx,
        260,
        226,
        22,
        true,
        TextRole::Hint,
    );
    let edt_baidu_url = p3.edit(ID_EDT_BAIDU_URL, cx + 234, 256, INNER_W - 234, 28, 0, None);

    p3.static_txt(
        "翻译顺序：AI → 百度 → 必应免费（未启用或失败自动回退）。",
        cx,
        338,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p3.static_txt(
        "单词词典始终走必应；百度免费版每秒 1 次、每月 5 万字符。",
        cx,
        366,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p3.static_txt(
        "Ollama 本地无需密钥；百度需开通“通用文本翻译”权限。",
        cx,
        394,
        INNER_W,
        22,
        true,
        TextRole::Hint,
    );
    p3.flush();

    SET_UI.with(|st| {
        let mut s = st.borrow_mut();
        s.chk_ai = chk_ai;
        s.cmb_ai_preset = cmb_ai_preset;
        s.edt_ai_url = edt_ai_url;
        s.edt_ai_key = edt_ai_key;
        s.btn_toggle_ai_key = btn_toggle_ai_key;
        s.edt_ai_model = edt_ai_model;
        s.chk_baidu = chk_baidu;
        s.edt_baidu_appid = edt_baidu_appid;
        s.edt_baidu_key = edt_baidu_key;
        s.btn_toggle_baidu_key = btn_toggle_baidu_key;
        s.edt_baidu_url = edt_baidu_url;
    });
}
