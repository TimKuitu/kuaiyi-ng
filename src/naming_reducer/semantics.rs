use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerbAspect {
    Plain,
    PassiveDone,
    Negated,
    Pending,
}

fn is_scope_noun(w: &str, state: &CustomState) -> bool {
    let norm = lookup_abbrev_with_state(w, state);
    BUILTIN.scope_nouns.contains(w) || BUILTIN.scope_nouns.contains(norm.as_str())
}

fn is_known_verb(w: &str) -> bool {
    BUILTIN.verbs.contains(w)
        || BUILTIN.pref_verbs.contains(w)
        || BUILTIN.verb_to_part.contains_key(w)
        || BUILTIN.part_to_base.contains_key(w)
}

fn is_participle_word(w: &str) -> bool {
    if BUILTIN.adj_ed_guard.contains(w) {
        return false;
    }
    if BUILTIN.part_to_base.contains_key(w) {
        return true;
    }
    w.len() > 4 && w.ends_with("ed")
}

fn is_container_or_attr_tail(words: &[&str], state: &CustomState) -> bool {
    let Some(&last) = words.last() else {
        return false;
    };
    let norm = lookup_abbrev_with_state(last, state);
    BUILTIN.container_nouns.contains(last) || BUILTIN.container_nouns.contains(norm.as_str())
}

fn reduce_single_word(w: &str, opts: NamingOptions, state: &CustomState) -> Option<String> {
    if w.is_empty() || !w.is_ascii() {
        return None;
    }
    if state.custom_ignore.contains(w) {
        return None;
    }
    if state.custom_abbr.contains_key(w) {
        return Some(lookup_abbrev_with_state(w, state));
    }
    if opts.verb_form == VerbForm::EmbeddedShort {
        if let Some(&short) = BUILTIN.emb_short.get(w) {
            return Some(short.to_string());
        }
    } else if w == "receive" {
        return Some("recv".to_string());
    }
    if BUILTIN.preferred.contains(w) || state.preferred_custom.contains(w) {
        return Some(w.to_string());
    }
    if BUILTIN.stop.contains(w) && !state.custom_keep.contains(w) {
        return None;
    }
    Some(lookup_abbrev_with_state(w, state))
}

fn reduce_word_slice(words: &[&str], opts: NamingOptions, state: &CustomState) -> Vec<String> {
    let mut out = Vec::new();
    for &w in words {
        if let Some(r) = reduce_single_word(w, opts, state) {
            push_dedup(&mut out, r);
        }
    }
    out
}

fn to_base_verb(w: &str) -> &str {
    BUILTIN.part_to_base.get(w).copied().unwrap_or(w)
}

fn to_participle(w: &str) -> String {
    if is_participle_word(w) {
        return w.to_string();
    }
    if let Some(&p) = BUILTIN.verb_to_part.get(w) {
        return p.to_string();
    }
    let base = to_base_verb(w);
    if let Some(&p) = BUILTIN.verb_to_part.get(base) {
        return p.to_string();
    }
    if base.ends_with('e') {
        format!("{base}d")
    } else {
        format!("{base}ed")
    }
}

fn format_verb_tokens(
    raw_verb: &str,
    aspect: VerbAspect,
    force_base_for_func: bool,
    opts: NamingOptions,
    state: &CustomState,
) -> Vec<String> {
    let base = to_base_verb(raw_verb);
    if force_base_for_func && matches!(aspect, VerbAspect::Plain | VerbAspect::PassiveDone) {
        if let Some(r) = reduce_single_word(base, opts, state) {
            return vec![r];
        }
        return vec![base.to_string()];
    }

    match aspect {
        VerbAspect::Plain => {
            if let Some(r) = reduce_single_word(raw_verb, opts, state) {
                vec![r]
            } else {
                vec![raw_verb.to_string()]
            }
        }
        VerbAspect::PassiveDone => match opts.verb_form {
            VerbForm::ParticipleAbbr => {
                let part = to_participle(raw_verb);
                vec![lookup_abbrev_with_state(&part, state)]
            }
            VerbForm::BaseVerb => {
                let v = if base == "receive" && !state.custom_abbr.contains_key("receive") {
                    "recv".to_string()
                } else {
                    reduce_single_word(base, opts, state).unwrap_or_else(|| base.to_string())
                };
                vec![v]
            }
            VerbForm::EmbeddedShort => {
                let part = to_participle(raw_verb);
                if state.custom_abbr.contains_key(&part) {
                    vec![lookup_abbrev_with_state(&part, state)]
                } else if state.custom_abbr.contains_key(base) {
                    vec![lookup_abbrev_with_state(base, state)]
                } else if let Some(&short) = BUILTIN
                    .emb_short
                    .get(part.as_str())
                    .or_else(|| BUILTIN.emb_short.get(base))
                {
                    vec![short.to_string()]
                } else {
                    vec![lookup_abbrev_with_state(&part, state)]
                }
            }
        },
        VerbAspect::Negated => {
            if raw_verb == "unread" || raw_verb == "unsent" || raw_verb == "unreceived" {
                let mapped = if raw_verb == "unreceived" {
                    if opts.verb_form == VerbForm::EmbeddedShort {
                        "unrx"
                    } else {
                        "unrcvd"
                    }
                } else {
                    raw_verb
                };
                return vec![mapped.to_string()];
            }
            let neg = match base {
                "read" => "unread".to_string(),
                "send" | "sent" => "unsent".to_string(),
                "receive" | "recv" => {
                    if opts.verb_form == VerbForm::EmbeddedShort {
                        "unrx".to_string()
                    } else {
                        "unrcvd".to_string()
                    }
                }
                "init" | "initialize" => "uninit".to_string(),
                "valid" | "validate" => "invalid".to_string(),
                "lock" => "unlocked".to_string(),
                _ => {
                    let part = to_participle(base);
                    let abbr = lookup_abbrev_with_state(&part, state);
                    format!("un{abbr}")
                }
            };
            vec![neg]
        }
        VerbAspect::Pending => {
            if raw_verb == "pending"
                || matches!(base, "handle" | "process" | "execute" | "exec" | "run")
            {
                vec!["pending".to_string()]
            } else if opts.verb_form == VerbForm::EmbeddedShort {
                let v = BUILTIN.emb_short.get(base).copied().unwrap_or(base);
                vec![v.to_string(), "pend".to_string()]
            } else {
                let v = if base == "receive" && !state.custom_abbr.contains_key("receive") {
                    "recv".to_string()
                } else {
                    reduce_single_word(base, opts, state).unwrap_or_else(|| base.to_string())
                };
                vec!["to".to_string(), v]
            }
        }
    }
}

fn assemble_reordered(
    scope: &[&str],
    verb_tokens: Vec<String>,
    noun_words: &[&str],
    verb_first: bool,
    opts: NamingOptions,
    state: &CustomState,
) -> Vec<String> {
    let mut out = Vec::new();
    for w in reduce_word_slice(scope, opts, state) {
        push_dedup(&mut out, w);
    }
    let noun_reduced = reduce_word_slice(noun_words, opts, state);
    if verb_first {
        for w in verb_tokens {
            push_dedup(&mut out, w);
        }
        for w in noun_reduced {
            push_dedup(&mut out, w);
        }
    } else {
        for w in noun_reduced {
            push_dedup(&mut out, w);
        }
        for w in verb_tokens {
            push_dedup(&mut out, w);
        }
    }
    out
}

pub(super) fn apply_reduction_with_options(
    tokens: &[StructuredToken],
    kind: NameKind,
    opts: NamingOptions,
) -> Vec<String> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    let should_noun_first = match opts.word_order {
        WordOrder::Preserve => false,
        WordOrder::NounFirst => true,
        WordOrder::SmartByKind => kind != NameKind::Func,
    };
    let is_func_smart = opts.word_order == WordOrder::SmartByKind && kind == NameKind::Func;

    // 1) 若存在「的」（MarkerDe），按最后一个「的」拆分为修饰语 left 与中心语 right
    if let Some(de_idx) = tokens.iter().rposition(|t| *t == StructuredToken::MarkerDe) {
        let left = &tokens[..de_idx];
        let right: Vec<&str> = tokens[de_idx + 1..]
            .iter()
            .filter_map(|t| match t {
                StructuredToken::Word(w) if w.is_ascii() => Some(w.as_str()),
                _ => None,
            })
            .collect();

        // 提取 left 中的有效词与状态标记
        let mut left_words: Vec<&str> = Vec::new();
        let mut left_aspect = VerbAspect::Plain;
        for t in left {
            match t {
                StructuredToken::Word(w) if w.is_ascii() => left_words.push(w.as_str()),
                StructuredToken::MarkerDone => {
                    if left_aspect == VerbAspect::Plain {
                        left_aspect = VerbAspect::PassiveDone;
                    }
                }
                StructuredToken::MarkerNot => left_aspect = VerbAspect::Negated,
                StructuredToken::MarkerPend => left_aspect = VerbAspect::Pending,
                _ => {}
            }
        }

        // 查找 left_words 中的动词（跳过前置 scope 名词，且排除 bool 助动词和 -ed 纯形容词）
        let mut scope_end = 0;
        while scope_end + 1 < left_words.len() && is_scope_noun(left_words[scope_end], &state) {
            scope_end += 1;
        }
        if !right.is_empty() && scope_end < left_words.len() {
            let mut candidate = left_words[scope_end];
            if candidate == "configuration" {
                candidate = "config";
            }
            if !BUILTIN.bool_aux.contains(candidate)
                && !BUILTIN.adj_ed_guard.contains(candidate)
                && (is_known_verb(candidate) || is_participle_word(candidate))
                && scope_end + 1 == left_words.len()
            {
                let aspect = if left_aspect == VerbAspect::Plain {
                    VerbAspect::PassiveDone
                } else {
                    left_aspect
                };
                let verb_tokens =
                    format_verb_tokens(candidate, aspect, is_func_smart, opts, &state);
                let scope = &left_words[..scope_end];
                return assemble_reordered(
                    scope,
                    verb_tokens,
                    &right,
                    !should_noun_first,
                    opts,
                    &state,
                );
            }
        }

        // 纯属格（无动词，如「温度传感器的数值」）→ 直接拼接不倒装
        let mut merged = left_words;
        merged.extend(right);
        return reduce_word_slice(&merged, opts, &state);
    }

    // 2) 无「的」：提取前缀状态标记与词序列
    let mut words: Vec<&str> = Vec::new();
    let mut marker_aspect = VerbAspect::Plain;
    let mut marker_pos: Option<usize> = None;
    for t in tokens {
        match t {
            StructuredToken::Word(w) if w.is_ascii() => words.push(w.as_str()),
            StructuredToken::MarkerDone => {
                if marker_aspect == VerbAspect::Plain {
                    marker_aspect = VerbAspect::PassiveDone;
                    marker_pos = Some(words.len());
                }
            }
            StructuredToken::MarkerNot => {
                marker_aspect = VerbAspect::Negated;
                marker_pos = Some(words.len());
            }
            StructuredToken::MarkerPend => {
                marker_aspect = VerbAspect::Pending;
                marker_pos = Some(words.len());
            }
            StructuredToken::MarkerDe | StructuredToken::Word(_) => {}
        }
    }

    if words.is_empty() {
        return Vec::new();
    }

    // 剥离前导 scope 名词（如「串口接收数据」中的「串口」），仅在后面还有词时剥离
    let mut scope_end = 0;
    while scope_end + 1 < words.len() && is_scope_noun(words[scope_end], &state) {
        if marker_pos == Some(scope_end) {
            break;
        }
        scope_end += 1;
    }

    if scope_end + 1 < words.len() {
        let head = words[scope_end];
        let rest = &words[scope_end + 1..];
        let rest_starts_with_verb = rest
            .first()
            .is_some_and(|&w| is_known_verb(w) || is_participle_word(w));

        // 2a) 特殊状态词或英文过去分词在前：Received data / Sent message / Unread message / Pending task
        let is_special_state_word = matches!(head, "unread" | "unsent" | "unreceived" | "pending");
        if (is_special_state_word || is_participle_word(head)) && !rest_starts_with_verb {
            let aspect = if matches!(head, "unread" | "unsent" | "unreceived") {
                VerbAspect::Negated
            } else if head == "pending" {
                VerbAspect::Pending
            } else if marker_aspect != VerbAspect::Plain {
                marker_aspect
            } else {
                VerbAspect::PassiveDone
            };
            let verb_tokens = format_verb_tokens(head, aspect, is_func_smart, opts, &state);
            return assemble_reordered(
                &words[..scope_end],
                verb_tokens,
                rest,
                !should_noun_first,
                opts,
                &state,
            );
        }

        // 2b) 主动动词在前（如「读取温度」「初始化串口」「串口发送数据」「已发送消息」「待发送数据」）
        if is_known_verb(head) && !BUILTIN.bool_aux.contains(head) {
            let has_explicit_marker = marker_aspect != VerbAspect::Plain;
            let is_container_purpose = !has_explicit_marker
                && BUILTIN.purpose_verbs.contains(head)
                && is_container_or_attr_tail(rest, &state);

            if is_container_purpose {
                // 容器/属性用途定语护栏（接收缓冲区 -> recvBuf / rxBuf），不倒装
                let verb_tokens = format_verb_tokens(head, VerbAspect::Plain, false, opts, &state);
                return assemble_reordered(
                    &words[..scope_end],
                    verb_tokens,
                    rest,
                    true,
                    opts,
                    &state,
                );
            }

            let aspect = if has_explicit_marker {
                marker_aspect
            } else {
                VerbAspect::Plain
            };
            let verb_tokens = format_verb_tokens(head, aspect, is_func_smart, opts, &state);
            return assemble_reordered(
                &words[..scope_end],
                verb_tokens,
                rest,
                !should_noun_first,
                opts,
                &state,
            );
        }
    }

    reduce_word_slice(&words, opts, &state)
}
