use super::*;

// ---------------- 缩减 ----------------

pub(super) fn lookup_abbrev_with_state(w: &str, state: &CustomState) -> String {
    if let Some(a) = state.active_abbr.get(w) {
        return if a == "-" { w.to_string() } else { a.clone() };
    }
    if w.len() > 3 && w.ends_with('s') {
        let base = &w[..w.len() - 1];
        if BUILTIN.preferred.contains(base) || state.preferred_custom.contains(base) {
            // 常用词（含自定义）的复数不缩写：buttons -> buttons
            return w.to_string();
        }
        if let Some(a) = state.active_abbr.get(base) {
            return if a == "-" {
                w.to_string()
            } else {
                format!("{a}s")
            };
        }
        if let Some(stem) = base.strip_suffix("es") {
            if let Some(a) = state.active_abbr.get(stem) {
                return if a == "-" {
                    w.to_string()
                } else {
                    format!("{a}s")
                };
            }
        }
    }
    w.to_string()
}

pub(super) fn push_dedup(out: &mut Vec<String>, word: String) {
    if out.last().map(String::as_str) != Some(word.as_str()) {
        out.push(word);
    }
}

/// 删泛词/忽略词 + 缩写映射 + 相邻去重；未收录中文字在此丢弃。
///
/// 优先级：自定义忽略 > 自定义缩写 > 常用词库（原样保留）> 内置泛词/内置缩写。
pub fn apply_reduction(words: &[String]) -> Vec<String> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();

    for w in words {
        if w.is_empty() || !w.is_ascii() {
            continue;
        }
        if state.custom_ignore.contains(w) {
            continue;
        }
        if state.custom_abbr.contains_key(w) {
            // 用户显式定义的缩写优先于常用词库
            let a = lookup_abbrev_with_state(w, &state);
            push_dedup(&mut out, a);
            continue;
        }
        if BUILTIN.preferred.contains(w.as_str()) || state.preferred_custom.contains(w) {
            push_dedup(&mut out, w.clone());
            continue;
        }
        if BUILTIN.stop.contains(w.as_str()) && !state.custom_keep.contains(w) {
            continue;
        }
        let a = lookup_abbrev_with_state(w, &state);
        push_dedup(&mut out, a);
    }
    out
}
