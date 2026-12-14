use super::*;

fn word_priority(w: &str) -> u8 {
    if BUILTIN.verbs.contains(w) || BUILTIN.pref_verbs.contains(w) {
        return 2;
    }
    if w.len() > 3
        && (w.ends_with("ize") || w.ends_with("ise") || w.ends_with("ate") || w.ends_with("fy"))
    {
        return 2;
    }
    1
}

fn capitalize_first_ascii(w: &str) -> String {
    let mut chars = w.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut s = String::with_capacity(w.len());
    s.push(first.to_ascii_uppercase());
    s.push_str(chars.as_str());
    s
}

/// 按命名风格拼接词序列；输入单词应为全小写
pub fn format_ident(words: &[String], style: NamingStyle) -> String {
    if words.is_empty() {
        return String::new();
    }
    match style {
        NamingStyle::Camel => {
            let mut res = words[0].clone();
            for w in &words[1..] {
                if !w.is_empty() {
                    res.push_str(&capitalize_first_ascii(w));
                }
            }
            res
        }
        NamingStyle::Pascal => {
            let mut res = String::new();
            for w in words {
                if !w.is_empty() {
                    res.push_str(&capitalize_first_ascii(w));
                }
            }
            res
        }
        NamingStyle::Snake => words.join("_").to_ascii_lowercase(),
        NamingStyle::ScreamingSnake => words.join("_").to_ascii_uppercase(),
        NamingStyle::Kebab => words.join("-").to_ascii_lowercase(),
    }
}

/// 预算裁剪：从尾部丢弃优先级最低的词，同级丢最靠后的。
/// 只剩一个词仍超长时保留原词，失败判定交给 `reduce_name` 系列函数，不做字符截断。
pub fn trim_to_budget(
    words: &[String],
    max_words: usize,
    max_chars: isize,
    style: NamingStyle,
) -> Vec<String> {
    let mut res = words.to_vec();
    let mw = max_words.max(1);
    while res.len() > 1
        && (res.len() > mw || (format_ident(&res, style).len() as isize) > max_chars)
    {
        let min_pri = res.iter().map(|w| word_priority(w)).min().unwrap_or(2);
        if let Some(drop_at) = res.iter().rposition(|w| word_priority(w) == min_pri) {
            res.remove(drop_at);
        } else {
            break;
        }
    }
    res
}

/// 使用自定义保留字集合校验标识符
pub fn validate_ident_with_reserved(name: &str, reserved: &HashSet<&str>) -> bool {
    if name.is_empty() {
        return false;
    }
    let bytes = name.as_bytes();
    if name.contains('-') {
        if !bytes[0].is_ascii_lowercase() {
            return false;
        }
        if !bytes
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return false;
        }
    } else {
        let b0 = bytes[0];
        if !(b0.is_ascii_alphabetic() || b0 == b'_') {
            return false;
        }
        if !bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return false;
        }
    }
    !reserved.contains(name.to_ascii_lowercase().as_str())
}

/// 校验标识符：非空、首字符合法、字符集合法、不撞保留字（忽略大小写）
pub fn validate_ident(name: &str) -> bool {
    validate_ident_with_reserved(name, &BUILTIN.reserved)
}

// ---------------- 主入口 ----------------

pub(super) fn resolve_kind_affix(
    style: NamingStyle,
    kind: NameKind,
) -> (NamingStyle, &'static str, &'static str) {
    let mut eff = style;
    let mut prefix = "";
    let mut suffix = "";

    match kind {
        NameKind::Local | NameKind::Func => {}
        NameKind::Macro => {
            eff = NamingStyle::ScreamingSnake;
        }
        NameKind::Type => {
            eff = NamingStyle::Pascal;
            if style == NamingStyle::Snake {
                suffix = "_t";
            }
        }
        NameKind::Global | NameKind::Static | NameKind::Pointer => {
            let p = match kind {
                NameKind::Global => "g",
                NameKind::Static => "s",
                _ => "p",
            };
            if style == NamingStyle::Snake {
                prefix = match p {
                    "g" => "g_",
                    "s" => "s_",
                    _ => "p_",
                };
            } else {
                eff = NamingStyle::Pascal;
                prefix = p;
            }
        }
    }
    (eff, prefix, suffix)
}

pub(super) fn finalize_ident(
    reduced: Vec<String>,
    eff: NamingStyle,
    prefix: &str,
    suffix: &str,
    mw: usize,
    mc: usize,
) -> ReduceResult {
    if reduced.is_empty() {
        return ReduceResult::fail("全部为泛词或未收录词");
    }
    let inner_max = (mc as isize) - (prefix.len() as isize) - (suffix.len() as isize);
    let trimmed = trim_to_budget(&reduced, mw, inner_max, eff);
    if trimmed.is_empty() {
        return ReduceResult::fail("无法在约束内缩减");
    }

    let name = format!("{prefix}{}{suffix}", format_ident(&trimmed, eff));
    if name.len() > mc {
        return ReduceResult::fail("超出预算（最短仍超 maxChars）");
    }
    if validate_ident(&name) {
        return ReduceResult::success(name);
    }

    // 保留字冲突：加下划线后缀再验（class -> class_），仍不行才报失败
    let fallback = format!("{name}_");
    if validate_ident(&fallback) {
        return ReduceResult::success(fallback);
    }
    ReduceResult::fail("保留字冲突且无法加后缀")
}
