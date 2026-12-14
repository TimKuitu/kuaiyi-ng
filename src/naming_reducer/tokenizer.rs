use super::*;

// ---------------- 拆词 ----------------

fn split_camel(tok: &str) -> Vec<String> {
    let bytes = tok.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..bytes.len() {
        let c = bytes[i];
        let prev = bytes[i - 1];
        let boundary = (c.is_ascii_uppercase() && prev.is_ascii_lowercase())
            || (c.is_ascii_uppercase()
                && prev.is_ascii_uppercase()
                && i + 1 < bytes.len()
                && bytes[i + 1].is_ascii_lowercase())
            || (c.is_ascii_lowercase() && prev.is_ascii_digit());
        if boundary {
            out.push(tok[start..i].to_ascii_lowercase());
            start = i;
        }
    }
    if start < bytes.len() {
        out.push(tok[start..].to_ascii_lowercase());
    }
    out
}

fn split_ascii_words(s: &str) -> Vec<String> {
    let mut cleaned = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            cleaned.push(c);
        } else if c == '\'' {
            // 撇号直接并入前词：user's -> users
        } else {
            cleaned.push(' ');
        }
    }
    let mut out = Vec::new();
    for tok in cleaned.split_whitespace() {
        out.extend(split_camel(tok));
    }
    out
}

/// 拆词入口：中文按词表正向最长匹配（内置最长 6 字，自定义可到 8 字），英文按空格/标点/驼峰。
/// 未收录的中文字以单字混进结果，由 `apply_reduction` 丢弃。
pub fn split_words(phrase: &str) -> Vec<String> {
    let s = phrase.trim();
    if s.is_empty() {
        return Vec::new();
    }
    if s.is_ascii() {
        return split_ascii_words(s);
    }

    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut ascii_buf = String::new();
    let mut term = String::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.len_utf8() >= 3 {
            // 3 字节及以上 UTF-8 ≈ 中日韩字符与全角标点
            if !ascii_buf.is_empty() {
                out.extend(split_ascii_words(&ascii_buf));
                ascii_buf.clear();
            }
            let mut matched = false;
            for len in (1..=8).rev() {
                if i + len <= chars.len() {
                    term.clear();
                    for &ch in &chars[i..i + len] {
                        term.push(ch);
                    }
                    // 自定义词库映射优先；被停用（中文=-）的内置映射视作无此词条，继续尝试更短词
                    let en: Option<&str> = if let Some(custom_en) = state.custom_zh.get(&term) {
                        Some(custom_en.as_str())
                    } else if let Some(&builtin_en) = BUILTIN.zh.get(term.as_str()) {
                        if !state.zh_off.contains(&term) {
                            Some(builtin_en)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(mapped) = en {
                        if !mapped.is_empty() {
                            for w in mapped.split(' ') {
                                if !w.is_empty() {
                                    out.push(w.to_string());
                                }
                            }
                            i += len;
                            matched = true;
                            break;
                        }
                    }
                }
            }
            if !matched {
                out.push(c.to_string());
                i += 1;
            }
        } else {
            if c.is_ascii() {
                ascii_buf.push(c);
            } else {
                // 非 ASCII 双字节字符等同标点视作分隔空格
                ascii_buf.push(' ');
            }
            i += 1;
        }
    }

    if !ascii_buf.is_empty() {
        out.extend(split_ascii_words(&ascii_buf));
    }
    out
}

// ---------------- 结构感知拆词与语义重排 ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StructuredToken {
    Word(String),
    MarkerDe,
    MarkerDone,
    MarkerNot,
    MarkerPend,
}

pub(super) fn split_structured_tokens(phrase: &str) -> Vec<StructuredToken> {
    let s = phrase.trim();
    if s.is_empty() {
        return Vec::new();
    }
    if s.is_ascii() {
        return split_ascii_words(s)
            .into_iter()
            .map(StructuredToken::Word)
            .collect();
    }

    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut ascii_buf = String::new();
    let mut term = String::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.len_utf8() >= 3 {
            if !ascii_buf.is_empty() {
                for w in split_ascii_words(&ascii_buf) {
                    out.push(StructuredToken::Word(w));
                }
                ascii_buf.clear();
            }

            // 1) 优先尝试词表长词（8..=2 字）
            let mut matched = false;
            for len in (2..=8).rev() {
                if i + len <= chars.len() {
                    term.clear();
                    for &ch in &chars[i..i + len] {
                        term.push(ch);
                    }
                    let en: Option<&str> = if let Some(custom_en) = state.custom_zh.get(&term) {
                        Some(custom_en.as_str())
                    } else if let Some(&builtin_en) = BUILTIN.zh.get(term.as_str()) {
                        if !state.zh_off.contains(&term) {
                            Some(builtin_en)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(mapped) = en {
                        if !mapped.is_empty() {
                            for w in mapped.split(' ') {
                                if !w.is_empty() {
                                    out.push(StructuredToken::Word(w.to_string()));
                                }
                            }
                            i += len;
                            matched = true;
                            break;
                        }
                    }
                }
            }
            if matched {
                continue;
            }

            // 2) 检查 2 字结构标记（如 后的 / 完的 / 过的 / 已经 / 没有 / 等待 / 准备）
            if i + 2 <= chars.len() {
                term.clear();
                term.push(chars[i]);
                term.push(chars[i + 1]);
                match term.as_str() {
                    "后的" | "完的" | "过的" => {
                        out.push(StructuredToken::MarkerDone);
                        out.push(StructuredToken::MarkerDe);
                        i += 2;
                        continue;
                    }
                    "已经" => {
                        out.push(StructuredToken::MarkerDone);
                        i += 2;
                        continue;
                    }
                    "没有" => {
                        out.push(StructuredToken::MarkerNot);
                        i += 2;
                        continue;
                    }
                    "等待" | "准备" => {
                        out.push(StructuredToken::MarkerPend);
                        i += 2;
                        continue;
                    }
                    _ => {}
                }
            }

            // 3) 尝试单字词表映射
            term.clear();
            term.push(c);
            let single_en: Option<&str> = if let Some(custom_en) = state.custom_zh.get(&term) {
                Some(custom_en.as_str())
            } else if let Some(&builtin_en) = BUILTIN.zh.get(term.as_str()) {
                if !state.zh_off.contains(&term) {
                    Some(builtin_en)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(mapped) = single_en {
                if !mapped.is_empty() {
                    for w in mapped.split(' ') {
                        if !w.is_empty() {
                            out.push(StructuredToken::Word(w.to_string()));
                        }
                    }
                    i += 1;
                    continue;
                }
            }

            // 4) 单字结构标记
            match c {
                '的' => out.push(StructuredToken::MarkerDe),
                '已' | '被' | '完' | '过' => out.push(StructuredToken::MarkerDone),
                '未' | '没' => out.push(StructuredToken::MarkerNot),
                '待' => out.push(StructuredToken::MarkerPend),
                _ => out.push(StructuredToken::Word(c.to_string())),
            }
            i += 1;
        } else {
            if c.is_ascii() {
                ascii_buf.push(c);
            } else {
                ascii_buf.push(' ');
            }
            i += 1;
        }
    }

    if !ascii_buf.is_empty() {
        for w in split_ascii_words(&ascii_buf) {
            out.push(StructuredToken::Word(w));
        }
    }
    out
}
