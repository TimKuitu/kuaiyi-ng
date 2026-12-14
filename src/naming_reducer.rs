//! naming_reducer —— 翻译结果 → 合法标识符的本地缩减模块
//!
//! 用途：复制单词/AI 命名前，把中文或英文短语缩成符合预算的标识符。
//! 纯本地词表规则，不联网；仅依赖 Rust 标准库。
//!
//! 流水线：拆词 → 删泛词 → 缩写映射 → 预算裁剪 → 拼格式 → 校验
//! 常用词库（`PREFERRED_NOUNS` / `PREFERRED_VERBS` / `PREFERRED_ATTRS`）命中即原样保留：
//! 不删泛词、不做缩写。失败一律带原因返回（`ReduceResult.reason`），不静默截断字符串。

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::{LazyLock, RwLock};

/// 标识符命名风格
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamingStyle {
    /// camelCase（小驼峰）
    Camel,
    /// PascalCase（大驼峰）
    Pascal,
    /// snake_case（蛇形小写）
    Snake,
    /// SCREAMING_SNAKE（全大写下划线）
    ScreamingSnake,
    /// kebab-case（中划线，文件名/URL 场景，非严格标识符）
    Kebab,
}

/// 词序重排模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WordOrder {
    /// 保持原序（兼容旧版）
    Preserve = 0,
    /// 名词 + 动词/状态（主体前置，推荐默认）
    NounFirst = 1,
    /// 按命名对象智能区分：变量/类型/宏用「名+态/动」，函数用「动+名」（或「模块+动+名」）
    SmartByKind = 2,
}

impl WordOrder {
    /// 从配置索引转换（越界回退为 `NounFirst`）
    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Preserve,
            1 => Self::NounFirst,
            2 => Self::SmartByKind,
            _ => Self::NounFirst,
        }
    }
}

/// 动词与状态词形风格
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VerbForm {
    /// 精炼分词缩写（如 dataRcvd、msgSent、paramCfgd）
    ParticipleAbbr = 0,
    /// 动词原形简写（如 dataRecv、msgSend、paramConfig）
    BaseVerb = 1,
    /// 嵌入式极简 RX/TX 流派（如 dataRx、msgTx、rxBuf、bufClr）
    EmbeddedShort = 2,
}

impl VerbForm {
    /// 从配置索引转换（越界回退为 `ParticipleAbbr`）
    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::ParticipleAbbr,
            1 => Self::BaseVerb,
            2 => Self::EmbeddedShort,
            _ => Self::ParticipleAbbr,
        }
    }
}

/// 命名重排选项
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamingOptions {
    pub word_order: WordOrder,
    pub verb_form: VerbForm,
}

impl Default for NamingOptions {
    fn default() -> Self {
        Self {
            word_order: WordOrder::NounFirst,
            verb_form: VerbForm::ParticipleAbbr,
        }
    }
}

impl NamingOptions {
    /// 兼容旧版的默认行为（保持原序 + 原形词表）
    pub const fn legacy() -> Self {
        Self {
            word_order: WordOrder::Preserve,
            verb_form: VerbForm::BaseVerb,
        }
    }
}

/// 命名对象：决定前缀与大小写套路，枚举值对应主窗口「命名对象」下拉选项序号
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum NameKind {
    /// 局部变量
    Local = 0,
    /// 全局变量（snake: `g_` 前缀，驼峰: `g` + 帕斯卡）
    Global = 1,
    /// 静态变量（`s_` / `s` + 帕斯卡）
    Static = 2,
    /// 指针变量（`p_` / `p` + 帕斯卡）
    Pointer = 3,
    /// 结构体/类型（帕斯卡；snake 风格时补 `_t` 后缀）
    Type = 4,
    /// 宏/常量（恒为 `SCREAMING_SNAKE`）
    Macro = 5,
    /// 函数
    Func = 6,
}

impl NameKind {
    /// 从配置或下拉框索引转换（越界回退为 `Local`）
    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Local,
            1 => Self::Global,
            2 => Self::Static,
            3 => Self::Pointer,
            4 => Self::Type,
            5 => Self::Macro,
            6 => Self::Func,
            _ => Self::Local,
        }
    }
}

impl fmt::Display for NameKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Local => "nkLocal",
            Self::Global => "nkGlobal",
            Self::Static => "nkStatic",
            Self::Pointer => "nkPointer",
            Self::Type => "nkType",
            Self::Macro => "nkMacro",
            Self::Func => "nkFunc",
        };
        f.write_str(s)
    }
}

/// 命名缩减结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReduceResult {
    /// 是否成功生成合法标识符
    pub ok: bool,
    /// 成功时的标识符
    pub name: String,
    /// 失败原因
    pub reason: String,
}

impl ReduceResult {
    fn success(name: String) -> Self {
        Self {
            ok: true,
            name,
            reason: String::new(),
        }
    }

    fn fail(reason: &str) -> Self {
        Self {
            ok: false,
            name: String::new(),
            reason: reason.to_string(),
        }
    }
}

mod dictionary;
pub use dictionary::*;

struct BuiltinTables {
    stop: HashSet<&'static str>,
    abbrev: HashMap<&'static str, &'static str>,
    zh: HashMap<&'static str, &'static str>,
    preferred: HashSet<&'static str>,
    pref_verbs: HashSet<&'static str>,
    verbs: HashSet<&'static str>,
    reserved: HashSet<&'static str>,
    scope_nouns: HashSet<&'static str>,
    purpose_verbs: HashSet<&'static str>,
    container_nouns: HashSet<&'static str>,
    adj_ed_guard: HashSet<&'static str>,
    bool_aux: HashSet<&'static str>,
    verb_to_part: HashMap<&'static str, &'static str>,
    part_to_base: HashMap<&'static str, &'static str>,
    emb_short: HashMap<&'static str, &'static str>,
}

static BUILTIN: LazyLock<BuiltinTables> = LazyLock::new(|| {
    let stop: HashSet<&'static str> = STOP_WORDS.iter().copied().collect();
    let abbrev: HashMap<&'static str, &'static str> = ABBREVIATIONS.iter().copied().collect();
    let zh: HashMap<&'static str, &'static str> = ZH_TERMS.iter().copied().collect();
    let mut preferred = HashSet::new();
    for &w in PREFERRED_NOUNS
        .iter()
        .chain(PREFERRED_VERBS.iter())
        .chain(PREFERRED_ATTRS.iter())
    {
        preferred.insert(w);
    }
    let pref_verbs: HashSet<&'static str> = PREFERRED_VERBS.iter().copied().collect();
    let verbs: HashSet<&'static str> = EXTRA_VERBS.iter().copied().collect();
    let reserved: HashSet<&'static str> = RESERVED_WORDS.iter().copied().collect();
    let mut scope_nouns: HashSet<&'static str> = PREFERRED_NOUNS.iter().copied().collect();
    for &w in EXTRA_SCOPE_NOUNS {
        scope_nouns.insert(w);
    }
    BuiltinTables {
        stop,
        abbrev,
        zh,
        preferred,
        pref_verbs,
        verbs,
        reserved,
        scope_nouns,
        purpose_verbs: PURPOSE_MODIFIER_VERBS.iter().copied().collect(),
        container_nouns: CONTAINER_OR_ATTR_NOUNS.iter().copied().collect(),
        adj_ed_guard: ADJ_ED_GUARD.iter().copied().collect(),
        bool_aux: BOOL_AUX_VERBS.iter().copied().collect(),
        verb_to_part: VERB_TO_PARTICIPLE.iter().copied().collect(),
        part_to_base: PARTICIPLE_TO_BASE.iter().copied().collect(),
        emb_short: EMBEDDED_SHORT_MAP.iter().copied().collect(),
    }
});

struct CustomState {
    /// 用户自定义缩写（存 `fastT\custom_abbr.txt`），同名覆盖内置
    custom_abbr: HashMap<String, String>,
    /// 内置 + 自定义合并后的生效缩写表
    active_abbr: HashMap<String, String>,
    /// 自定义忽略词（命中即删除，优先级最高）
    custom_ignore: HashSet<String>,
    /// 显式保留的内置泛词（`+word`）
    custom_keep: HashSet<String>,
    /// 自定义中文 → 英文映射（含对内置词库映射的覆盖）
    custom_zh: HashMap<String, String>,
    /// 被停用的内置词库映射（`中文=-`）
    zh_off: HashSet<String>,
    /// 自定义英文词集合（享受常用词不删不缩待遇）
    preferred_custom: HashSet<String>,
}

impl CustomState {
    fn new() -> Self {
        let active_abbr = BUILTIN
            .abbrev
            .iter()
            .map(|(&k, &v)| (k.to_string(), v.to_string()))
            .collect();
        Self {
            custom_abbr: HashMap::new(),
            active_abbr,
            custom_ignore: HashSet::new(),
            custom_keep: HashSet::new(),
            custom_zh: HashMap::new(),
            zh_off: HashSet::new(),
            preferred_custom: HashSet::new(),
        }
    }

    fn rebuild_active(&mut self) {
        self.active_abbr.clear();
        for (&k, &v) in &BUILTIN.abbrev {
            self.active_abbr.insert(k.to_string(), v.to_string());
        }
        for (k, v) in &self.custom_abbr {
            self.active_abbr.insert(k.clone(), v.clone());
        }
    }
}

static STATE: LazyLock<RwLock<CustomState>> = LazyLock::new(|| RwLock::new(CustomState::new()));

/// 检查是否为内置或跨语言保留字（忽略大小写）
pub fn is_reserved_word(word: &str) -> bool {
    BUILTIN
        .reserved
        .contains(word.to_ascii_lowercase().as_str())
}

// ---------------- 自定义缩写（custom_abbr.txt，每行 原词=缩写，# 注释） ----------------

fn parse_abbr_text(text: &str) -> (HashMap<String, String>, usize) {
    let mut table = HashMap::new();
    for (idx, raw) in text.split('\n').enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=') else {
            return (table, line_no);
        };
        if eq == 0 {
            return (table, line_no);
        }
        let k = line[..eq].trim().to_ascii_lowercase();
        let v = line[eq + 1..].trim().to_ascii_lowercase();
        if k.is_empty() || v.is_empty() {
            return (table, line_no);
        }
        table.insert(k, v);
    }
    (table, 0)
}

/// 启动时加载自定义缩写；文件不存在/为空或有错行则清空自定义，只留内置。返回条数。
pub fn load_custom_abbreviations<P: AsRef<Path>>(path: P) -> usize {
    let custom = match fs::read_to_string(path) {
        Ok(content) => {
            let (table, bad_line) = parse_abbr_text(&content);
            if bad_line == 0 {
                table
            } else {
                HashMap::new()
            }
        }
        Err(_) => HashMap::new(),
    };
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    state.custom_abbr = custom;
    state.rebuild_active();
    state.custom_abbr.len()
}

/// 校验 → 写文件 → 立即生效；`bad_line > 0` 时拒绝保存并返回 `(0, bad_line)`
pub fn save_custom_abbreviations<P: AsRef<Path>>(path: P, text: &str) -> (usize, usize) {
    let (table, bad_line) = parse_abbr_text(text);
    if bad_line > 0 {
        return (0, bad_line);
    }
    if fs::write(path, text).is_err() {
        return (0, 0);
    }
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    state.custom_abbr = table;
    state.rebuild_active();
    (state.custom_abbr.len(), 0)
}

/// 读取自定义缩写文件全文，用于设置页回填
pub fn custom_abbr_text<P: AsRef<Path>>(path: P) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// 设置页回填用：全部自定义项（含 `"-"` = 禁用内置缩写），按原词排序
pub fn custom_abbr_entries() -> Vec<(String, String)> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(String, String)> = state
        .custom_abbr
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// 生效的自定义缩写（不含禁用项），按原词排序
pub fn custom_abbr_pairs() -> Vec<(String, String)> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(String, String)> = state
        .custom_abbr
        .iter()
        .filter(|(_, v)| v.as_str() != "-")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// 设置页「缩略词」默认行：内置缩写表，按原词排序
pub fn builtin_abbreviations() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = BUILTIN
        .abbrev
        .iter()
        .map(|(&k, &v)| (k.to_string(), v.to_string()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// 设置页「忽略词」默认行：内置泛词表，按字母序排序
pub fn builtin_stop_words() -> Vec<String> {
    let mut out: Vec<String> = BUILTIN.stop.iter().map(|&s| s.to_string()).collect();
    out.sort();
    out
}

// ---------------- 自定义忽略词（custom_ignore.txt，每行一个词，# 注释） ----------------

fn parse_ignore_text(text: &str) -> (HashSet<String>, HashSet<String>) {
    let mut ignore = HashSet::new();
    let mut keep = HashSet::new();
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            let w = rest.trim().to_ascii_lowercase();
            if !w.is_empty() {
                keep.insert(w);
            }
        } else {
            ignore.insert(line.to_ascii_lowercase());
        }
    }
    (ignore, keep)
}

/// 启动时加载自定义忽略词；文件不存在/为空 = 无自定义忽略。返回忽略词条数。
pub fn load_custom_ignore<P: AsRef<Path>>(path: P) -> usize {
    let (ignore, keep) = match fs::read_to_string(path) {
        Ok(content) => parse_ignore_text(&content),
        Err(_) => (HashSet::new(), HashSet::new()),
    };
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    state.custom_ignore = ignore;
    state.custom_keep = keep;
    state.custom_ignore.len()
}

/// 写文件 → 立即生效；返回忽略词条数（空行/注释/`+`保留行不计）
pub fn save_custom_ignore<P: AsRef<Path>>(path: P, text: &str) -> usize {
    let (ignore, keep) = parse_ignore_text(text);
    if fs::write(path, text).is_err() {
        return 0;
    }
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    state.custom_ignore = ignore;
    state.custom_keep = keep;
    state.custom_ignore.len()
}

/// 读取自定义忽略词文件全文，用于设置页回填
pub fn custom_ignore_text<P: AsRef<Path>>(path: P) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// 设置页回填用：自定义忽略词（按字母序）
pub fn custom_ignore_words() -> Vec<String> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<String> = state.custom_ignore.iter().cloned().collect();
    out.sort();
    out
}

/// 设置页回填用：内置泛词里被显式保留的词（按字母序）
pub fn custom_keep_words() -> Vec<String> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<String> = state.custom_keep.iter().cloned().collect();
    out.sort();
    out
}

// ---------------- 自定义常用词（custom_preferred.txt，每行 中文=英文，# 注释） ----------------

fn is_preferred_word(w: &str) -> bool {
    !w.is_empty() && w.len() <= 20 && w.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn parse_preferred_text(text: &str) -> (HashMap<String, String>, usize) {
    let mut table = HashMap::new();
    for (idx, raw) in text.split('\n').enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=') else {
            return (table, line_no);
        };
        if eq == 0 {
            return (table, line_no);
        }
        let zh = line[..eq].trim();
        let en_raw = line[eq + 1..].trim();
        if zh.is_empty() || en_raw.is_empty() {
            return (table, line_no);
        }
        // 键必须含中文（>= 0x2E80）且 <= 8 字
        let has_cjk = zh.chars().any(|c| (c as u32) >= 0x2E80);
        if !has_cjk || zh.chars().count() > 8 {
            return (table, line_no);
        }
        // 内置词条只允许动「词库」映射；普通映射（配置→configuration）不在本页范围
        if let Some(&builtin_en) = BUILTIN.zh.get(zh) {
            let first = builtin_en.split(' ').next().unwrap_or("");
            if !BUILTIN.preferred.contains(first) {
                return (table, line_no);
            }
        }
        let en = if en_raw != "-" {
            let words: Vec<&str> = en_raw.split(' ').filter(|w| !w.is_empty()).collect();
            if words.is_empty() || words.len() > 4 || !words.iter().all(|w| is_preferred_word(w)) {
                return (table, line_no);
            }
            words.join(" ")
        } else {
            "-".to_string()
        };
        table.insert(zh.to_string(), en);
    }
    (table, 0)
}

fn apply_custom_preferred(state: &mut CustomState, table: HashMap<String, String>) {
    state.custom_zh.clear();
    state.zh_off.clear();
    state.preferred_custom.clear();
    for (zh, en) in table {
        if en == "-" {
            state.zh_off.insert(zh);
        } else {
            for w in en.split(' ') {
                if !w.is_empty() {
                    state.preferred_custom.insert(w.to_string());
                }
            }
            state.custom_zh.insert(zh, en);
        }
    }
}

/// 启动时加载自定义常用词；文件不存在/为空 = 无自定义。返回自定义条数（含停用）。
pub fn load_custom_preferred<P: AsRef<Path>>(path: P) -> usize {
    let table = match fs::read_to_string(path) {
        Ok(content) => {
            let (t, bad_line) = parse_preferred_text(&content);
            if bad_line == 0 {
                t
            } else {
                HashMap::new()
            }
        }
        Err(_) => HashMap::new(),
    };
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    apply_custom_preferred(&mut state, table);
    state.custom_zh.len() + state.zh_off.len()
}

/// 校验 → 写文件 → 立即生效；`bad_line > 0` 时拒绝保存并返回 `(0, bad_line)`
pub fn save_custom_preferred<P: AsRef<Path>>(path: P, text: &str) -> (usize, usize) {
    let (table, bad_line) = parse_preferred_text(text);
    if bad_line > 0 {
        return (0, bad_line);
    }
    if fs::write(path, text).is_err() {
        return (0, 0);
    }
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    apply_custom_preferred(&mut state, table);
    (state.custom_zh.len() + state.zh_off.len(), 0)
}

/// 读取自定义常用词文件全文，用于设置页回填
pub fn custom_preferred_text<P: AsRef<Path>>(path: P) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// 全部自定义常用词条目（含 `"-"` = 停用），按中文排序
pub fn custom_preferred_entries() -> Vec<(String, String)> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(String, String)> = state
        .custom_zh
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for k in &state.zh_off {
        out.push((k.clone(), "-".to_string()));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// 生效的自定义映射（不含停用项），按中文排序
pub fn custom_preferred_pairs() -> Vec<(String, String)> {
    custom_preferred_entries()
        .into_iter()
        .filter(|(_, en)| en != "-")
        .collect()
}

/// 内置词库映射（值的第一个词属于常用词库），按中文排序；「常用词」页的内置行
pub fn builtin_preferred_pairs() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = BUILTIN
        .zh
        .iter()
        .filter(|(_, &en)| {
            let first = en.split(' ').next().unwrap_or("");
            BUILTIN.preferred.contains(first)
        })
        .map(|(&zh, &en)| (zh.to_string(), en.to_string()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// 判断中文词在内置词表中的类别：
/// `0` = 不在内置词表，`1` = 内置词库映射（本页可改可删），`2` = 内置普通映射（本页不管）
pub fn builtin_zh_kind(zh: &str) -> u8 {
    let Some(&en) = BUILTIN.zh.get(zh) else {
        return 0;
    };
    let first = en.split(' ').next().unwrap_or("");
    if BUILTIN.preferred.contains(first) {
        1
    } else {
        2
    }
}

/// 内置 + 自定义常用词合并视图：自定义覆盖内置，`"-"` = 停用（不出现），按中文排序
pub fn preferred_merge() -> Vec<(String, String)> {
    let mut map: HashMap<String, String> = builtin_preferred_pairs().into_iter().collect();
    for (zh, en) in custom_preferred_entries() {
        if en == "-" {
            map.remove(&zh);
        } else {
            map.insert(zh, en);
        }
    }
    let mut out: Vec<(String, String)> = map.into_iter().collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

mod formatting;
mod reduction;
mod semantics;
mod tokenizer;
use formatting::{finalize_ident, resolve_kind_affix};
pub use formatting::{format_ident, trim_to_budget, validate_ident, validate_ident_with_reserved};
pub use reduction::apply_reduction;
use reduction::{lookup_abbrev_with_state, push_dedup};
use semantics::apply_reduction_with_options;
pub use tokenizer::split_words;
use tokenizer::{split_structured_tokens, StructuredToken};

/// 短语 → 合法标识符（默认 `NameKind::Local`，兼容旧版原序逻辑）
pub fn reduce_name(
    phrase: &str,
    style: NamingStyle,
    max_words: usize,
    max_chars: usize,
) -> ReduceResult {
    reduce_name_with_kind(phrase, style, NameKind::Local, max_words, max_chars)
}

/// 短语 → 合法标识符（兼容旧版原序逻辑）。`kind` 按命名对象套用 C 惯例：
/// 全局/静态/指针加前缀（`g_`/`s_`/`p_` 或 `g`/`s`/`p` + 帕斯卡），宏恒全大写，
/// 类型帕斯卡（snake 风格时补 `_t`）。任何失败都带原因返回，绝不静默截断。
pub fn reduce_name_with_kind(
    phrase: &str,
    style: NamingStyle,
    kind: NameKind,
    max_words: usize,
    max_chars: usize,
) -> ReduceResult {
    let mw = max_words.max(1);
    let mc = max_chars.max(2);
    let (eff, prefix, suffix) = resolve_kind_affix(style, kind);

    let words = split_words(phrase);
    if words.is_empty() {
        return ReduceResult::fail("空输入");
    }
    let reduced = apply_reduction(&words);
    finalize_ident(reduced, eff, prefix, suffix, mw, mc)
}

/// 短语 → 合法标识符（支持词序模式与动词词形切换）
pub fn reduce_name_with_options(
    phrase: &str,
    style: NamingStyle,
    kind: NameKind,
    max_words: usize,
    max_chars: usize,
    opts: NamingOptions,
) -> ReduceResult {
    let mw = max_words.max(1);
    let mc = max_chars.max(2);
    let (eff, prefix, suffix) = resolve_kind_affix(style, kind);

    let tokens = split_structured_tokens(phrase);
    if tokens.is_empty() {
        return ReduceResult::fail("空输入");
    }
    let reduced = apply_reduction_with_options(&tokens, kind, opts);
    finalize_ident(reduced, eff, prefix, suffix, mw, mc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// 串行化会修改全局自定义词表状态的测试，防止 cargo test 并发互相干扰
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset_all_custom_state(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir();
        let abbr = dir.join(format!("ky_rust_abbr_{tag}.txt"));
        let ign = dir.join(format!("ky_rust_ign_{tag}.txt"));
        let pref = dir.join(format!("ky_rust_pref_{tag}.txt"));
        let _ = fs::remove_file(&abbr);
        let _ = fs::remove_file(&ign);
        let _ = fs::remove_file(&pref);
        load_custom_abbreviations(&abbr);
        load_custom_ignore(&ign);
        load_custom_preferred(&pref);
        (abbr, ign, pref)
    }

    fn check(phrase: &str, style: NamingStyle, mw: usize, mc: usize, expect: &str) {
        let r = reduce_name(phrase, style, mw, mc);
        assert!(
            r.ok && r.name == expect,
            "phrase={phrase:?} -> got ok={} name={:?} reason={:?}, want {expect:?}",
            r.ok,
            r.name,
            r.reason
        );
    }

    fn check_fail(phrase: &str, style: NamingStyle, mw: usize, mc: usize, reason_part: &str) {
        let r = reduce_name(phrase, style, mw, mc);
        assert!(
            !r.ok && r.reason.contains(reason_part),
            "phrase={phrase:?} -> got ok={} name={:?} reason={:?}, want fail({reason_part:?})",
            r.ok,
            r.name,
            r.reason
        );
    }

    fn check_k(
        phrase: &str,
        style: NamingStyle,
        kind: NameKind,
        mw: usize,
        mc: usize,
        expect: &str,
    ) {
        let r = reduce_name_with_kind(phrase, style, kind, mw, mc);
        assert!(
            r.ok && r.name == expect,
            "[{kind}] phrase={phrase:?} -> got ok={} name={:?} reason={:?}, want {expect:?}",
            r.ok,
            r.name,
            r.reason
        );
    }

    fn check_fail_k(
        phrase: &str,
        style: NamingStyle,
        kind: NameKind,
        mw: usize,
        mc: usize,
        reason_part: &str,
    ) {
        let r = reduce_name_with_kind(phrase, style, kind, mw, mc);
        assert!(
            !r.ok && r.reason.contains(reason_part),
            "[{kind}] phrase={phrase:?} -> got ok={} name={:?} reason={:?}, want fail({reason_part:?})",
            r.ok,
            r.name,
            r.reason
        );
    }

    #[test]
    fn test_basic_chinese_english_and_mixed() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (a, i, p) = reset_all_custom_state("basic");

        // —— 中文场景 ——
        check("串口初始化程序", NamingStyle::Camel, 4, 40, "uartInit");
        check(
            "用户登录状态缓存管理器",
            NamingStyle::Camel,
            4,
            40,
            "userLoginStateCache",
        );
        check(
            "配置文件读取路径",
            NamingStyle::Camel,
            4,
            40,
            "configFileReadPath",
        );

        // —— 英文：泛词 + 缩写 + 预算裁剪 ——
        check(
            "The quick brown fox jumps over the lazy dog",
            NamingStyle::Snake,
            4,
            40,
            "quick_brown_fox_jumps",
        );
        check(
            "Serial Port Initialization Program",
            NamingStyle::Camel,
            4,
            40,
            "serialPortInit",
        );
        check(
            "get the maximum value of the buffer",
            NamingStyle::Camel,
            4,
            40,
            "getMaxValueBuf",
        );
        check(
            " temporary configuration file reader ",
            NamingStyle::Camel,
            4,
            40,
            "tmpConfigFileReader",
        );

        // —— 混排与驼峰拆词 ——
        check(
            "TCP/IP 网络连接管理器",
            NamingStyle::Pascal,
            4,
            40,
            "TcpIpNetworkConn",
        );
        check(
            "parseXMLDocument configuration",
            NamingStyle::Camel,
            4,
            40,
            "parseXmlDocConfig",
        );
        check(
            "HTTP 服务器状态",
            NamingStyle::Camel,
            4,
            40,
            "httpServerState",
        );

        // —— 其它风格 ——
        check("数据库连接池", NamingStyle::Camel, 3, 40, "dbConnPool");
        check(
            "配置文件读取路径",
            NamingStyle::Kebab,
            4,
            40,
            "config-file-read-path",
        );

        // —— 命名对象：C 惯例前缀/大小写 ——
        check_k(
            "led 初始化",
            NamingStyle::Snake,
            NameKind::Func,
            4,
            40,
            "led_init",
        );
        check_k(
            "led 初始化",
            NamingStyle::Camel,
            NameKind::Func,
            4,
            40,
            "ledInit",
        );
        check_k(
            "led 状态",
            NamingStyle::Snake,
            NameKind::Local,
            4,
            40,
            "led_state",
        );
        check_k(
            "led 状态",
            NamingStyle::Camel,
            NameKind::Local,
            4,
            40,
            "ledState",
        );
        check_k(
            "用户登录状态",
            NamingStyle::Snake,
            NameKind::Global,
            4,
            40,
            "g_user_login_state",
        );
        check_k(
            "用户登录状态",
            NamingStyle::Camel,
            NameKind::Global,
            4,
            40,
            "gUserLoginState",
        );
        check_k(
            "led 状态",
            NamingStyle::Snake,
            NameKind::Static,
            4,
            40,
            "s_led_state",
        );
        check_k(
            "led 状态",
            NamingStyle::Camel,
            NameKind::Static,
            4,
            40,
            "sLedState",
        );
        check_k(
            "数据缓冲区",
            NamingStyle::Snake,
            NameKind::Pointer,
            4,
            40,
            "p_data_buf",
        );
        check_k(
            "数据缓冲区",
            NamingStyle::Camel,
            NameKind::Pointer,
            4,
            40,
            "pDataBuf",
        );
        check_k(
            "最大长度",
            NamingStyle::Snake,
            NameKind::Macro,
            4,
            40,
            "MAX_LEN",
        );
        check_k(
            "最大长度",
            NamingStyle::Camel,
            NameKind::Macro,
            4,
            40,
            "MAX_LEN",
        );
        check_k(
            "串口控制",
            NamingStyle::Snake,
            NameKind::Type,
            4,
            40,
            "UartControl_t",
        );
        check_k(
            "串口控制",
            NamingStyle::Camel,
            NameKind::Type,
            4,
            40,
            "UartControl",
        );
        check_fail_k(
            "配置文件读取路径",
            NamingStyle::Snake,
            NameKind::Pointer,
            4,
            5,
            "超出预算",
        );

        // —— 常用词库 ——
        check("串口发送数据", NamingStyle::Snake, 4, 40, "uart_send_data");
        check("温度传感器", NamingStyle::Camel, 4, 40, "tempSensor");
        check("led 灯闪烁", NamingStyle::Snake, 4, 40, "led_blink");
        check("按键扫描", NamingStyle::Camel, 4, 40, "keyScan");
        check("看门狗喂狗", NamingStyle::Snake, 4, 40, "wdt_feed_dog");
        check("按钮", NamingStyle::Camel, 4, 40, "button");
        check("buttons", NamingStyle::Camel, 4, 40, "buttons");
        check(
            "数值是否超时",
            NamingStyle::Snake,
            4,
            40,
            "value_is_timeout",
        );
        check("电机正转", NamingStyle::Snake, 4, 40, "motor_forward");
        check("舵机角度", NamingStyle::Camel, 4, 40, "servoAngle");
        check("占空比", NamingStyle::Snake, 4, 40, "duty");
        check("高电平", NamingStyle::Snake, 4, 40, "high_level");
        check("外部中断", NamingStyle::Snake, 4, 40, "exti");
        check("定时器中断", NamingStyle::Camel, 4, 40, "timerIrq");
        check("频率周期", NamingStyle::Snake, 4, 40, "freq_period");
        check("高级设置", NamingStyle::Camel, 4, 40, "advancedSet");

        // —— 保留字冲突与失败原因 ——
        check("class", NamingStyle::Snake, 4, 40, "class_");
        check_fail(
            "the of and",
            NamingStyle::Camel,
            4,
            40,
            "全部为泛词或未收录词",
        );
        check_fail("", NamingStyle::Camel, 4, 40, "空输入");
        check_fail(
            "internationalization configuration",
            NamingStyle::Camel,
            4,
            5,
            "超出预算",
        );

        // —— validate_ident 直测 ——
        assert!(validate_ident("userLogin_2"));
        assert!(!validate_ident("2fast"));
        assert!(!validate_ident("If"));
        assert!(validate_ident("config-file-path"));

        let _ = fs::remove_file(a);
        let _ = fs::remove_file(i);
        let _ = fs::remove_file(p);
    }

    #[test]
    fn test_custom_abbreviations() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (tmp, ign, pref) = reset_all_custom_state("abbr");

        let n0 = load_custom_abbreviations(&tmp);
        assert_eq!(n0, 0);
        assert_eq!(
            reduce_name("configuration reader", NamingStyle::Camel, 4, 40).name,
            "configReader"
        );

        let (cnt1, bad1) = save_custom_abbreviations(&tmp, "configuration = cfg\nservice = svc\n");
        assert_eq!((cnt1, bad1), (2, 0));
        assert_eq!(
            reduce_name("configuration reader", NamingStyle::Camel, 4, 40).name,
            "cfgReader"
        );
        assert_eq!(
            reduce_name("service status", NamingStyle::Camel, 4, 40).name,
            "svcStatus"
        );

        let (_, bad2) = save_custom_abbreviations(&tmp, "novalue\nservice = svc\n");
        assert_eq!(bad2, 1);
        assert_eq!(
            reduce_name("configuration reader", NamingStyle::Camel, 4, 40).name,
            "cfgReader"
        );

        let (cnt3, bad3) = save_custom_abbreviations(&tmp, "# 全删\n\n");
        assert_eq!((cnt3, bad3), (0, 0));
        assert_eq!(
            reduce_name("configuration reader", NamingStyle::Camel, 4, 40).name,
            "configReader"
        );

        let _ = fs::remove_file(tmp);
        let _ = fs::remove_file(ign);
        let _ = fs::remove_file(pref);
    }

    #[test]
    fn test_custom_ignore() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (tmp_abbr, tmp_ign, pref) = reset_all_custom_state("ign");

        assert_eq!(
            reduce_name("user login status cache", NamingStyle::Camel, 4, 40).name,
            "userLoginStatusCache"
        );

        let n1 = save_custom_ignore(&tmp_ign, "# 测试\nstatus\n\n");
        assert_eq!(n1, 1);
        assert_eq!(
            reduce_name("user login status cache", NamingStyle::Camel, 4, 40).name,
            "userLoginCache"
        );

        save_custom_abbreviations(&tmp_abbr, "service = svc\n");
        save_custom_ignore(&tmp_ign, "zeta\nalpha\nservice\n");
        let r2 = reduce_name("service login", NamingStyle::Camel, 4, 40);
        assert!(r2.ok);
        assert_eq!(r2.name, "login");
        assert_eq!(
            custom_ignore_words(),
            vec![
                "alpha".to_string(),
                "service".to_string(),
                "zeta".to_string()
            ]
        );

        assert_eq!(save_custom_ignore(&tmp_ign, ""), 0);
        assert_eq!(
            reduce_name("user login status cache", NamingStyle::Camel, 4, 40).name,
            "userLoginStatusCache"
        );

        let _ = fs::remove_file(tmp_abbr);
        let _ = fs::remove_file(tmp_ign);
        let _ = fs::remove_file(pref);
    }

    #[test]
    fn test_builtin_disable_and_keep() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (tmp_abbr, tmp_ign, pref) = reset_all_custom_state("builtin");

        let b0 = reduce_name("initialization detail", NamingStyle::Camel, 3, 40);
        assert!(b0.ok && b0.name == "init");

        save_custom_abbreviations(&tmp_abbr, "initialization=-\n");
        let d1 = reduce_name("initialization", NamingStyle::Camel, 3, 40);
        let d2 = reduce_name("initializations", NamingStyle::Camel, 3, 40);
        assert!(d1.ok && d1.name == "initialization");
        assert!(d2.ok && d2.name == "initializations");

        save_custom_ignore(&tmp_ign, "+detail\n");
        let k1 = reduce_name("initialization detail", NamingStyle::Camel, 3, 40);
        assert!(k1.ok && k1.name == "initializationDetail");

        let entries = custom_abbr_entries();
        assert!(entries
            .iter()
            .any(|(w, a)| w == "initialization" && a == "-"));
        let pairs = custom_abbr_pairs();
        assert!(!pairs.iter().any(|(w, _)| w == "initialization"));

        let stops = builtin_stop_words();
        assert!(stops.len() > 50);
        assert!(stops.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(custom_keep_words(), vec!["detail".to_string()]);
        assert!(builtin_abbreviations().len() > 30);

        save_custom_abbreviations(&tmp_abbr, "");
        save_custom_ignore(&tmp_ign, "");
        let z = reduce_name("initialization detail", NamingStyle::Camel, 3, 40);
        assert!(z.ok && z.name == "init");
        assert!(custom_keep_words().is_empty());

        let _ = fs::remove_file(tmp_abbr);
        let _ = fs::remove_file(tmp_ign);
        let _ = fs::remove_file(pref);
    }

    #[test]
    fn test_custom_preferred() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (abbr, ign, tmp) = reset_all_custom_state("pref");

        let n0 = load_custom_preferred(&tmp);
        assert_eq!(n0, 0);
        assert_eq!(
            reduce_name("串口初始化", NamingStyle::Snake, 4, 40).name,
            "uart_init"
        );
        assert!(builtin_preferred_pairs().len() > 80);

        let (cnt1, bad1) = save_custom_preferred(&tmp, "串口=serial port\n");
        assert_eq!((cnt1, bad1), (1, 0));
        assert_eq!(
            reduce_name("串口初始化", NamingStyle::Snake, 4, 40).name,
            "serial_port_init"
        );

        save_custom_preferred(&tmp, "气泵=pump\n蜂鸣器=-\n");
        let r3a = reduce_name("气泵启动", NamingStyle::Snake, 4, 40).name;
        let r3b = reduce_name("蜂鸣器响", NamingStyle::Snake, 4, 40).name;
        assert_eq!(r3a, "pump_start");
        assert_eq!(r3b, "beep");

        let (_, bad4) = save_custom_preferred(&tmp, "badline\n");
        let (_, bad5) = save_custom_preferred(&tmp, "usb=usb\n");
        assert_eq!(bad4, 1);
        assert_eq!(bad5, 1);
        assert_eq!(
            reduce_name("气泵启动", NamingStyle::Snake, 4, 40).name,
            "pump_start"
        );
        // 内置普通映射（配置→configuration）不允许通过常用词页修改
        assert_eq!(builtin_zh_kind("配置"), 2);
        assert_eq!(builtin_zh_kind("串口"), 1);
        assert_eq!(builtin_zh_kind("不存在的词"), 0);
        assert_eq!(save_custom_preferred(&tmp, "配置=cfg\n").1, 1);

        let merged = preferred_merge();
        assert!(merged.iter().any(|(zh, en)| zh == "气泵" && en == "pump"));
        assert!(!merged.iter().any(|(zh, _)| zh == "蜂鸣器"));

        let (cnt6, bad6) = save_custom_preferred(&tmp, "# 全删\n\n");
        assert_eq!((cnt6, bad6), (0, 0));
        assert_eq!(
            reduce_name("串口初始化", NamingStyle::Snake, 4, 40).name,
            "uart_init"
        );

        let _ = fs::remove_file(abbr);
        let _ = fs::remove_file(ign);
        let _ = fs::remove_file(tmp);
    }

    fn check_opt(
        phrase: &str,
        style: NamingStyle,
        kind: NameKind,
        opts: NamingOptions,
        expect: &str,
    ) {
        let r = reduce_name_with_options(phrase, style, kind, 4, 40, opts);
        assert!(
            r.ok && r.name == expect,
            "[{kind} {:?}/{:?}] phrase={phrase:?} -> got ok={} name={:?} reason={:?}, want {expect:?}",
            opts.word_order,
            opts.verb_form,
            r.ok,
            r.name,
            r.reason
        );
    }

    #[test]
    fn test_semantic_word_order_and_verb_forms() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (abbr, ign, pref) = reset_all_custom_state("semantic");

        let noun_part = NamingOptions {
            word_order: WordOrder::NounFirst,
            verb_form: VerbForm::ParticipleAbbr,
        };
        let noun_base = NamingOptions {
            word_order: WordOrder::NounFirst,
            verb_form: VerbForm::BaseVerb,
        };
        let noun_emb = NamingOptions {
            word_order: WordOrder::NounFirst,
            verb_form: VerbForm::EmbeddedShort,
        };
        let smart_part = NamingOptions {
            word_order: WordOrder::SmartByKind,
            verb_form: VerbForm::ParticipleAbbr,
        };
        let pres_part = NamingOptions {
            word_order: WordOrder::Preserve,
            verb_form: VerbForm::ParticipleAbbr,
        };
        let pres_base = NamingOptions {
            word_order: WordOrder::Preserve,
            verb_form: VerbForm::BaseVerb,
        };
        let pres_emb = NamingOptions {
            word_order: WordOrder::Preserve,
            verb_form: VerbForm::EmbeddedShort,
        };

        // 1. NounFirst + ParticipleAbbr (默认推荐方案)
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataRcvd",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Snake,
            NameKind::Local,
            noun_part,
            "data_rcvd",
        );
        check_opt(
            "接收的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataRcvd",
        );
        check_opt(
            "Received data",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataRcvd",
        );
        check_opt(
            "串口接收的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "uartDataRcvd",
        );
        check_opt(
            "UART received data",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "uartDataRcvd",
        );
        check_opt(
            "已发送的消息",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "msgSent",
        );
        check_opt(
            "Sent message",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "msgSent",
        );
        check_opt(
            "待发送的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataToSend",
        );
        check_opt(
            "待处理任务",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "taskPending",
        );
        check_opt(
            "未读消息",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "msgUnread",
        );
        check_opt(
            "Unread message",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "msgUnread",
        );
        check_opt(
            "解析后的命令",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "cmdParsed",
        );
        check_opt(
            "Parsed command",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "cmdParsed",
        );
        check_opt(
            "读取的温度",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "tempRead",
        );
        check_opt(
            "Read temperature",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "tempRead",
        );
        check_opt(
            "滤波后的温度",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "tempFlt",
        );
        check_opt(
            "Filtered temperature",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "tempFlt",
        );
        check_opt(
            "配置的参数",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "paramCfgd",
        );
        check_opt(
            "初始化串口",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "uartInit",
        );
        check_opt(
            "设置电机速度",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "motorSpeedSet",
        );
        check_opt(
            "清空缓冲区",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "bufClear",
        );

        // 2. 护栏用例（不误倒装）
        check_opt(
            "接收缓冲区",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "recvBuf",
        );
        check_opt(
            "发送标志",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "sendFlag",
        );
        check_opt(
            "显示模式",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "displayMode",
        );
        check_opt(
            "温度传感器",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "tempSensor",
        );
        check_opt(
            "最大长度",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "maxLen",
        );
        check_opt(
            "数值是否超时",
            NamingStyle::Snake,
            NameKind::Local,
            noun_part,
            "value_is_timeout",
        );
        check_opt(
            "高级设置",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "advancedSet",
        );

        // 3. 命名对象前缀/后缀
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Global,
            noun_part,
            "gDataRcvd",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Snake,
            NameKind::Global,
            noun_part,
            "g_data_rcvd",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Pointer,
            noun_part,
            "pDataRcvd",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Macro,
            noun_part,
            "DATA_RCVD",
        );

        // 4. SmartByKind
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            smart_part,
            "dataRcvd",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Func,
            smart_part,
            "recvData",
        );
        check_opt(
            "读取温度",
            NamingStyle::Camel,
            NameKind::Local,
            smart_part,
            "tempRead",
        );
        check_opt(
            "读取温度",
            NamingStyle::Camel,
            NameKind::Func,
            smart_part,
            "readTemp",
        );
        check_opt(
            "串口发送数据",
            NamingStyle::Camel,
            NameKind::Func,
            smart_part,
            "uartSendData",
        );
        check_opt(
            "设置电机速度",
            NamingStyle::Camel,
            NameKind::Func,
            smart_part,
            "setMotorSpeed",
        );

        // 5. Preserve 模式
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            pres_part,
            "rcvdData",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            pres_base,
            "recvData",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            pres_emb,
            "rxData",
        );
        check_opt(
            "Received data",
            NamingStyle::Camel,
            NameKind::Local,
            pres_part,
            "rcvdData",
        );
        check_opt(
            "Received data",
            NamingStyle::Camel,
            NameKind::Local,
            pres_base,
            "recvData",
        );
        check_opt(
            "Received data",
            NamingStyle::Camel,
            NameKind::Local,
            pres_emb,
            "rxData",
        );
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_base,
            "dataRecv",
        );

        // 6. EmbeddedShort 模式
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "dataRx",
        );
        check_opt(
            "串口接收的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "uartDataRx",
        );
        check_opt(
            "已发送的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "dataTx",
        );
        check_opt(
            "接收缓冲区",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "rxBuf",
        );
        check_opt(
            "发送缓冲区",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "txBuf",
        );
        check_opt(
            "发送标志",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "txFlag",
        );
        check_opt(
            "接收中断",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "rxIrq",
        );
        check_opt(
            "清空缓冲区",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "bufClr",
        );
        check_opt(
            "读取温度",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "tempRd",
        );
        check_opt(
            "使能外部中断",
            NamingStyle::Camel,
            NameKind::Local,
            noun_emb,
            "extiEn",
        );

        // 7. 自定义缩略词覆盖优先级
        save_custom_abbreviations(&abbr, "received=rx\n");
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataRx",
        );
        save_custom_abbreviations(&abbr, "received=-\n");
        check_opt(
            "接受的数据",
            NamingStyle::Camel,
            NameKind::Local,
            noun_part,
            "dataReceived",
        );

        let _ = fs::remove_file(abbr);
        let _ = fs::remove_file(ign);
        let _ = fs::remove_file(pref);
    }
}
