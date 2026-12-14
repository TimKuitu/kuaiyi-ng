use super::*;

// ---- 段落聚合与译文清理 ----

fn should_merge_lines(blk: &TextBlock, ln: &OcrLineBox) -> bool {
    if blk.skip_translate != (!ln.need_trans) {
        return false;
    }
    let prev_bottom = blk.y + blk.h;
    let gap = (ln.y as i32) - prev_bottom;
    let ln_h = ln.h as i32;
    let ref_h = blk.line_h.max(ln_h);
    let min_h = blk.line_h.min(ln_h);
    if ref_h <= 0 || min_h <= 0 {
        return false;
    }
    if gap > ((ref_h as f32) * 0.65) as i32 || gap < -(((min_h as f32) * 0.3) as i32) {
        return false;
    }
    if (min_h as f32) / (ref_h as f32) < 0.68 {
        return false;
    }
    let left_diff = ((ln.x as i32) - blk.x).abs();
    left_diff <= ((ref_h as f32) * 1.4) as i32
}

pub(super) fn group_lines(lines: &[OcrLineBox]) -> Vec<TextBlock> {
    let mut blks: Vec<TextBlock> = Vec::with_capacity(lines.len());
    for ln in lines {
        if let Some(last) = blks.last_mut() {
            if should_merge_lines(last, ln) {
                let nx1 = last.x.min(ln.x as i32);
                let ny1 = last.y.min(ln.y as i32);
                let nx2 = (last.x + last.w).max((ln.x + ln.w) as i32);
                let ny2 = (last.y + last.h).max((ln.y + ln.h) as i32);
                last.x = nx1;
                last.y = ny1;
                last.w = nx2 - nx1;
                last.h = ny2 - ny1;
                last.line_h = (last.line_h * last.n_lines + (ln.h as i32)) / (last.n_lines + 1);
                last.n_lines += 1;
                last.en.push(' ');
                last.en.push_str(&ln.text);
                last.skip_translate = !should_translate_block(&last.en);
                continue;
            }
        }
        let h_px = ln.h.ceil() as i32;
        blks.push(TextBlock {
            x: ln.x.floor() as i32,
            y: ln.y.floor() as i32,
            w: ln.w.ceil() as i32,
            h: h_px,
            line_h: if h_px > 0 { h_px } else { 14 },
            n_lines: 1,
            skip_translate: !ln.need_trans,
            en: ln.text.clone(),
            zh: String::new(),
        });
    }
    blks
}

/// 清理译文中的词典音标/拼音附加行及回退提示，适合直接覆盖到截图原图上
pub fn clean_zh_for_overlay(raw: &str, single_line: bool) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut p = raw;
    if p.starts_with('（') {
        if let Some(nl) = p.find('\n') {
            if p[..nl].contains("已用必应翻译") {
                p = &p[nl + 1..];
            }
        }
    }

    let mut out_lines = Vec::new();
    for raw_line in p.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty()
            || line.starts_with("拼音：")
            || line.starts_with("美[")
            || line.starts_with("英[")
            || line.starts_with('[')
        {
            continue;
        }
        out_lines.push(line);
        if single_line {
            break;
        }
    }
    if out_lines.is_empty() {
        p.to_string()
    } else {
        out_lines.join("\n")
    }
}

pub(super) fn join_block_texts(blks: &[TextBlock], is_zh: bool) -> String {
    let mut parts = Vec::new();
    for b in blks {
        if b.skip_translate {
            continue;
        }
        let s = if is_zh { &b.zh } else { &b.en };
        if !s.is_empty() {
            parts.push(s.as_str());
        }
    }
    parts.join("\n")
}
