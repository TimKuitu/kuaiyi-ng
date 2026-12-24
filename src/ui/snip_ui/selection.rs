use super::*;

// ---- 贴图选中态与划选取字 ----

/// 窗口客户区坐标 → 图像像素坐标
pub(super) fn pin_img_pt(pin: &PinEntry, x: i32, y: i32) -> (f32, f32) {
    let z = if pin.zoom > 0.05 { pin.zoom } else { 1.0 };
    (x as f32 / z as f32, y as f32 / z as f32)
}

/// 图像像素矩形 → 窗口客户区矩形
pub(super) fn pin_win_rc(pin: &PinEntry, rc: &RECT) -> RECT {
    let z = if pin.zoom > 0.05 { pin.zoom } else { 1.0 };
    RECT {
        left: (rc.left as f64 * z).round() as i32,
        top: (rc.top as f64 * z).round() as i32,
        right: (rc.right as f64 * z).round() as i32,
        bottom: (rc.bottom as f64 * z).round() as i32,
    }
}

/// 结果窗图像左上角在客户区的位置（与 paint_result_window 的排版保持一致）
pub(super) fn result_img_origin(res: &ResultWinState, cw: i32, ch: i32) -> (i32, i32) {
    let dw = ((res.img_w as f64) * res.zoom).round() as i32;
    let dh = ((res.img_h as f64) * res.zoom).round() as i32;
    (((cw - dw) / 2).max(8), ((ch - 46 - dh) / 2).max(8))
}

/// 结果窗客户区坐标 → 图像像素坐标
pub(super) fn result_img_pt(res: &ResultWinState, cw: i32, ch: i32, x: i32, y: i32) -> (f32, f32) {
    let (dx, dy) = result_img_origin(res, cw, ch);
    let z = if res.zoom > 0.05 { res.zoom } else { 1.0 };
    (((x - dx) as f32) / z as f32, ((y - dy) as f32) / z as f32)
}

/// 图像像素矩形 → 结果窗客户区矩形
pub(super) fn result_win_rc(res: &ResultWinState, cw: i32, ch: i32, rc: &RECT) -> RECT {
    let (dx, dy) = result_img_origin(res, cw, ch);
    let z = if res.zoom > 0.05 { res.zoom } else { 1.0 };
    RECT {
        left: dx + (rc.left as f64 * z).round() as i32,
        top: dy + (rc.top as f64 * z).round() as i32,
        right: dx + (rc.right as f64 * z).round() as i32,
        bottom: dy + (rc.bottom as f64 * z).round() as i32,
    }
}

/// 客户区矩形 → 屏幕矩形（气泡定位用）
unsafe fn client_rect_to_screen(hwnd: HWND, rc: RECT) -> RECT {
    let mut tl = POINT {
        x: rc.left,
        y: rc.top,
    };
    let mut br = POINT {
        x: rc.right,
        y: rc.bottom,
    };
    ClientToScreen(hwnd, &mut tl);
    ClientToScreen(hwnd, &mut br);
    RECT {
        left: tl.x,
        top: tl.y,
        right: br.x,
        bottom: br.y,
    }
}

/// 命中哪一行（图像坐标），-1 表示没命中
pub(super) fn hit_ocr_line(lines: &[OcrLine], ix: f32, iy: f32) -> i32 {
    let mut best: i32 = -1;
    let mut best_area = f32::MAX;
    for (i, l) in lines.iter().enumerate() {
        if ix >= l.x && ix <= l.x + l.w && iy >= l.y && iy <= l.y + l.h {
            let area = l.w * l.h;
            if area < best_area {
                best_area = area;
                best = i as i32;
            }
        }
    }
    best
}

/// 与矩形相交的行索引（按阅读顺序：先 y 后 x）
pub(super) fn lines_in_img_rect(lines: &[OcrLine], rc: RECT) -> Vec<usize> {
    let mut hit: Vec<usize> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let ox = l.x.max(rc.left as f32) < (l.x + l.w).min(rc.right as f32);
        let oy = l.y.max(rc.top as f32) < (l.y + l.h).min(rc.bottom as f32);
        if ox && oy {
            hit.push(i);
        }
    }
    hit.sort_by(|&a, &b| {
        let la = &lines[a];
        let lb = &lines[b];
        (la.y as i32, la.x as i32).cmp(&(lb.y as i32, lb.x as i32))
    });
    hit
}

/// 按命中行取文本：原图态取英文行，译图态取所在块译文（贴图窗/结果窗共用）
pub(super) fn sel_text_from(
    lines: &[OcrLine],
    blocks: &[SnipBlock],
    show_zh: bool,
    has_zh: bool,
    idxs: &[usize],
) -> (String, bool) {
    let is_zh = show_zh && has_zh;
    let mut parts: Vec<String> = Vec::new();
    if is_zh {
        let mut used: Vec<String> = Vec::new();
        for &i in idxs {
            let Some(l) = lines.get(i) else { continue };
            let cx = l.x + l.w * 0.5;
            let cy = l.y + l.h * 0.5;
            let Some(b) = blocks.iter().find(|b| b.contains(cx, cy)) else {
                continue;
            };
            if used.iter().any(|u| u == &b.en) {
                continue;
            }
            used.push(b.en.clone());
            if !b.zh.is_empty() {
                parts.push(b.zh.clone());
            } else if !b.en.is_empty() {
                parts.push(b.en.clone());
            }
        }
    } else {
        for &i in idxs {
            if let Some(l) = lines.get(i) {
                if !l.text.is_empty() {
                    parts.push(l.text.clone());
                }
            }
        }
    }
    (parts.join("\n"), is_zh)
}

/// 贴图窗取文（薄封装）
pub(super) fn pin_sel_text(pin: &PinEntry, idxs: &[usize]) -> (String, bool) {
    sel_text_from(
        &pin.lines,
        &pin.blocks,
        pin.show_zh,
        !pin.bgra_zh.is_empty(),
        idxs,
    )
}

/// 行框懒加载：贴图还没翻译过时，进入选中态先跑一次纯 OCR
fn pin_ensure_lines(hwnd: HWND) {
    let need = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let p = mgr.pins.iter_mut().find(|x| x.hwnd == hwnd)?;
        if !p.lines.is_empty() || p.sel.loading {
            return None;
        }
        p.sel.loading = true;
        Some((p.img_w, p.img_h, p.bgra_orig.clone()))
    });
    let Some((w, h, bgra)) = need else {
        return;
    };
    request_lines(hwnd, w, h, bgra, 0);
}

fn request_lines(hwnd: HWND, w: i32, h: i32, bgra: Frame, kind: u8) {
    let target = hwnd as usize;
    let main = SNIP_MGR.with(|m| m.borrow().cfg.hwnd_main as usize);
    if main != 0
        && runtime::submit(Key::Lines(target), move |token| {
            let (lines, err) = match crate::core::ocr::snip_ocr_lines_task(&bgra, w, h, &token) {
                Ok(lines) => (lines, String::new()),
                Err(err) => (Vec::new(), err),
            };
            dispatch::post_task(
                token,
                main,
                WM_APP_PIN_LINES,
                0,
                PinLinesPayload {
                    target,
                    kind,
                    lines,
                    err,
                },
            );
        })
    {
        show_toast(hwnd, "正在识别文字…", Tone::Info);
    } else {
        SNIP_MGR.with(|m| {
            if let Some(sel) = selection_mut(&mut m.borrow_mut(), hwnd) {
                sel.loading = false;
                sel.mode = false;
            }
        });
        show_toast(hwnd, "识别任务已满，请稍后重试", Tone::Error);
    }
}

struct PinLinesPayload {
    target: usize,
    /// 0 = 贴图窗，1 = 结果窗
    kind: u8,
    lines: Vec<OcrLine>,
    err: String,
}

/// 主线程：把懒加载的行框塞回贴图
pub fn handle_pin_lines_message(lp: LPARAM) {
    let Some(payload) = dispatch::take_task::<PinLinesPayload>(WM_APP_PIN_LINES, 0, lp) else {
        return;
    };
    let hwnd = payload.target as HWND;
    if unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let empty = payload.lines.is_empty();
    let err = payload.err.clone();
    let is_result = payload.kind == 1;
    SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        if is_result {
            if mgr.result.hwnd == hwnd {
                mgr.result.sel.loading = false;
                if !empty {
                    mgr.result.lines = payload.lines.clone();
                }
            }
            return;
        }
        if let Some(p) = mgr.pins.iter_mut().find(|x| x.hwnd == hwnd) {
            p.sel.loading = false;
            if !empty {
                p.lines = payload.lines.clone();
            }
        }
    });
    if empty {
        let src = if err.is_empty() {
            "未识别到文本"
        } else {
            &err
        };
        let (tone, msg) = classify_snip_error(src);
        SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            if is_result {
                if mgr.result.hwnd == hwnd {
                    mgr.result.sel.mode = false;
                }
            } else if let Some(p) = mgr.pins.iter_mut().find(|x| x.hwnd == hwnd) {
                p.sel.mode = false;
            }
        });
        show_toast(hwnd, &msg, tone);
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// 结果窗：行框懒加载（预览态还没翻译时）
fn result_ensure_lines(hwnd: HWND) {
    let need = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        if mgr.result.hwnd != hwnd || !mgr.result.lines.is_empty() || mgr.result.sel.loading {
            return None;
        }
        let (w, h, orig) = (
            mgr.result.img_w,
            mgr.result.img_h,
            mgr.result.bgra_orig.clone(),
        );
        mgr.result.sel.loading = true;
        Some((w, h, orig))
    });
    let Some((w, h, bgra)) = need else {
        return;
    };
    request_lines(hwnd, w, h, bgra, 1);
}

/// 结果窗 Ctrl+左键：进/出选字模式
pub(super) fn result_toggle_sel(hwnd: HWND) {
    let (now_on, has_lines, can_ocr) = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        if mgr.result.hwnd != hwnd {
            return (false, false, false);
        }
        let on = !mgr.result.sel.mode;
        mgr.result.sel.mode = on;
        mgr.result.sel.dragging = false;
        mgr.result.sel.has_rect = false;
        mgr.result.sel.text.clear();
        (on, !mgr.result.lines.is_empty(), mgr.cfg.hwnd_main != 0)
    });
    if now_on {
        if !has_lines && can_ocr {
            result_ensure_lines(hwnd);
        }
        show_toast(
            hwnd,
            "选字模式：拖选文字复制 · 空白单击复制图片",
            Tone::Info,
        );
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// 结果窗划选结束
pub(super) fn result_finish_selection(hwnd: HWND) {
    let out = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        if mgr.result.hwnd != hwnd || !mgr.result.sel.dragging {
            return None;
        }
        let mut rc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut rc) };
        let (cw, ch) = (rc.right, rc.bottom);
        let r = &mut mgr.result;
        r.sel.dragging = false;
        let (x1, y1) = (r.sel.from.x, r.sel.from.y);
        let (x2, y2) = (r.sel.to.x, r.sel.to.y);
        let sel_rc = RECT {
            left: x1.min(x2),
            top: y1.min(y2),
            right: x1.max(x2),
            bottom: y1.max(y2),
        };
        if (x2 - x1).abs() < 4 && (y2 - y1).abs() < 4 {
            r.sel.has_rect = false;
            return Some((true, String::new(), false, sel_rc, cw, ch));
        }
        let (ix1, iy1) = result_img_pt(r, cw, ch, sel_rc.left, sel_rc.top);
        let (ix2, iy2) = result_img_pt(r, cw, ch, sel_rc.right, sel_rc.bottom);
        let img_rc = RECT {
            left: ix1.floor() as i32,
            top: iy1.floor() as i32,
            right: ix2.ceil() as i32,
            bottom: iy2.ceil() as i32,
        };
        let idxs = lines_in_img_rect(&r.lines, img_rc);
        let (text, is_zh) = sel_text_from(
            &r.lines,
            &r.blocks,
            !r.show_orig,
            !r.bgra_zh.is_empty(),
            &idxs,
        );
        r.sel.rect = sel_rc;
        r.sel.has_rect = true;
        r.sel.text = text.clone();
        r.sel.is_zh = is_zh;
        Some((false, text, is_zh, sel_rc, cw, ch))
    });
    let Some((blank, text, is_zh, sel_rc, cw, ch)) = out else {
        return;
    };
    let (win_rc, bgra, w, h) = SNIP_MGR.with(|m| {
        let r = &m.borrow().result;
        (
            result_win_rc(r, cw, ch, &sel_rc),
            result_active_bgra(r),
            r.img_w,
            r.img_h,
        )
    });
    if blank || text.is_empty() {
        if let Some(suffix) = copy_snip_image(hwnd, &bgra, w, h) {
            show_toast(hwnd, &format!("已复制图片{suffix}"), Tone::Info);
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let Some(suffix) = copy_snip_text(hwnd, &text) else {
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    };
    let preview: String = text.chars().take(90).collect();
    let tag = if is_zh {
        "已复制译文"
    } else {
        "已复制原文"
    };
    let scr = unsafe { client_rect_to_screen(hwnd, win_rc) };
    show_bubble(scr, vec![preview, format!("{tag}{suffix}")], Tone::Info);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn selection_mut(mgr: &mut SnipManager, hwnd: HWND) -> Option<&mut TextSel> {
    if mgr.result.hwnd == hwnd {
        Some(&mut mgr.result.sel)
    } else {
        mgr.pins
            .iter_mut()
            .find(|p| p.hwnd == hwnd)
            .map(|p| &mut p.sel)
    }
}

fn accepts_translation(sel: &TextSel, id: usize, text: &str) -> bool {
    sel.translation_id == id
        && sel.mode
        && !sel.dragging
        && sel.has_rect
        && !sel.is_zh
        && sel.text.trim() == text
}

/// 选区翻译（贴图窗/结果窗共用）：后台翻，回来弹气泡
fn translate_selection_async(hwnd: HWND, text: String, win_rc: RECT) {
    let cfg = SNIP_MGR.with(|m| m.borrow().cfg.clone());
    let hwnd_main = cfg.hwnd_main;
    if hwnd_main == 0 {
        return;
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    SNIP_MGR.with(|m| {
        if let Some(sel) = selection_mut(&mut m.borrow_mut(), hwnd) {
            sel.translation_id = id;
        }
    });
    show_toast(hwnd, "翻译中…", Tone::Info);
    let target = hwnd as usize;
    if !runtime::submit(Key::Selection(target), move |token| {
        let zh = cfg
            .translator()
            .translate_task(
                &text,
                crate::core::FY_EN2ZH,
                crate::core::FY_CHAIN_NO_DICT,
                &token,
            )
            .map(|r| r.text)
            .unwrap_or_default();
        dispatch::post_task(
            token,
            hwnd_main as usize,
            WM_APP_SEL_TRANS,
            0,
            SelTransPayload {
                id,
                target,
                src: text,
                zh,
                rc: win_rc,
            },
        );
    }) {
        show_toast(hwnd, "翻译任务已满，请稍后重试", Tone::Error);
    }
}

/// 结果窗选中态下按 F2：翻译选中文字
pub(super) fn result_translate_selection(hwnd: HWND) -> bool {
    let job = SNIP_MGR.with(|m| {
        let mgr = m.borrow();
        let r = &mgr.result;
        if r.hwnd != hwnd || !r.sel.mode || !r.sel.has_rect || r.sel.is_zh {
            return None;
        }
        let text = r.sel.text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let mut rc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut rc) };
        Some((text, result_win_rc(r, rc.right, rc.bottom, &r.sel.rect)))
    });
    match job {
        Some((text, win_rc)) => {
            translate_selection_async(hwnd, text, win_rc);
            true
        }
        None => false,
    }
}

/// Ctrl+左键：进入/退出选中态（贴图不关）
pub(super) fn pin_toggle_sel(hwnd: HWND) {
    let (now_on, has_lines, has_ocr_job) = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let Some(p) = mgr.pins.iter_mut().find(|x| x.hwnd == hwnd) else {
            return (false, false, false);
        };
        p.sel.mode = !p.sel.mode;
        p.sel.dragging = false;
        p.sel.has_rect = false;
        p.sel.text.clear();
        (p.sel.mode, !p.lines.is_empty(), mgr.cfg.hwnd_main != 0)
    });
    if now_on {
        if !has_lines && has_ocr_job {
            pin_ensure_lines(hwnd);
        }
        show_toast(
            hwnd,
            "选字模式：拖选文字复制 · 空白单击复制图片",
            Tone::Info,
        );
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// 划选结束：有字→复制文本 + 气泡；没字→复制整图（贴图保留）
pub(super) fn pin_finish_selection(hwnd: HWND) {
    let payload = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let p = mgr.pins.iter_mut().find(|x| x.hwnd == hwnd)?;
        if !p.sel.dragging {
            return None;
        }
        p.sel.dragging = false;
        let (x1, y1) = (p.sel.from.x, p.sel.from.y);
        let (x2, y2) = (p.sel.to.x, p.sel.to.y);
        let rc = RECT {
            left: x1.min(x2),
            top: y1.min(y2),
            right: x1.max(x2),
            bottom: y1.max(y2),
        };
        // 单击（拖框小于 4px）不算划选
        if (x2 - x1).abs() < 4 && (y2 - y1).abs() < 4 {
            p.sel.has_rect = false;
            return Some((true, String::new(), false, rc, p.img_w, p.img_h));
        }
        let (ix1, iy1) = pin_img_pt(p, rc.left, rc.top);
        let (ix2, iy2) = pin_img_pt(p, rc.right, rc.bottom);
        let img_rc = RECT {
            left: ix1.floor() as i32,
            top: iy1.floor() as i32,
            right: ix2.ceil() as i32,
            bottom: iy2.ceil() as i32,
        };
        let idxs = lines_in_img_rect(&p.lines, img_rc);
        let (text, is_zh) = pin_sel_text(p, &idxs);
        p.sel.rect = rc;
        p.sel.has_rect = true;
        p.sel.text = text.clone();
        p.sel.is_zh = is_zh;
        Some((false, text, is_zh, rc, p.img_w, p.img_h))
    });
    let Some((blank, text, is_zh, rc, img_w, img_h)) = payload else {
        return;
    };
    let win_rc = SNIP_MGR.with(|m| {
        m.borrow()
            .pins
            .iter()
            .find(|p| p.hwnd == hwnd)
            .map(|p| pin_win_rc(p, &rc))
            .unwrap_or(rc)
    });
    if blank || text.is_empty() {
        let img = SNIP_MGR.with(|m| {
            m.borrow().pins.iter().find(|p| p.hwnd == hwnd).map(|p| {
                if p.show_zh && !p.bgra_zh.is_empty() {
                    p.bgra_zh.clone()
                } else {
                    p.bgra_orig.clone()
                }
            })
        });
        if let Some(bgra) = img {
            if let Some(suffix) = copy_snip_image(hwnd, &bgra, img_w, img_h) {
                show_toast(hwnd, &format!("已复制图片{suffix}"), Tone::Info);
            }
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let Some(suffix) = copy_snip_text(hwnd, &text) else {
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    };
    let preview: String = text.chars().take(90).collect();
    let tag = if is_zh {
        "已复制译文"
    } else {
        "已复制原文"
    };
    let scr = unsafe { client_rect_to_screen(hwnd, win_rc) };
    show_bubble(scr, vec![preview, format!("{tag}{suffix}")], Tone::Info);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// F2（选中态且有选区）：翻译所选文字
pub(super) fn pin_translate_selection(hwnd: HWND) {
    let job = SNIP_MGR.with(|m| {
        let mgr = m.borrow();
        let p = mgr.pins.iter().find(|x| x.hwnd == hwnd)?;
        if !p.sel.mode || !p.sel.has_rect || p.sel.is_zh {
            return None;
        }
        let text = p.sel.text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let win_rc = pin_win_rc(p, &p.sel.rect);
        Some((text, win_rc))
    });
    let Some((text, win_rc)) = job else {
        return;
    };
    translate_selection_async(hwnd, text, win_rc);
}

struct SelTransPayload {
    id: usize,
    target: usize,
    src: String,
    zh: String,
    rc: RECT,
}

/// 主线程：选区翻译结果 → 气泡（原文 + 译文），顺手复制译文
pub fn handle_sel_trans_message(lp: LPARAM) {
    let Some(payload) = dispatch::take_task::<SelTransPayload>(WM_APP_SEL_TRANS, 0, lp) else {
        return;
    };
    let hwnd = payload.target as HWND;
    if unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let current = SNIP_MGR.with(|m| {
        selection_mut(&mut m.borrow_mut(), hwnd)
            .is_some_and(|sel| accepts_translation(sel, payload.id, &payload.src))
    });
    if !current {
        return;
    }
    let scr = unsafe { client_rect_to_screen(hwnd, payload.rc) };
    if payload.zh.trim().is_empty() {
        show_toast(hwnd, "翻译失败，详情见运行日志", Tone::Error);
        return;
    }
    let src: String = payload.src.chars().take(90).collect();
    let zh: String = payload.zh.chars().take(90).collect();
    if !set_clipboard_text(&payload.zh) {
        show_bubble(scr, vec![src, zh, COPY_FAILED.into()], Tone::Warn);
        return;
    }
    let suffix = auto_save_copied_text(&payload.zh);
    show_bubble(
        scr,
        vec![src, zh, format!("已复制译文{suffix}")],
        Tone::Info,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_selection_must_not_overwrite_clipboard() {
        let mut sel = TextSel {
            translation_id: 2,
            mode: true,
            has_rect: true,
            text: "hello".into(),
            ..Default::default()
        };
        assert!(accepts_translation(&sel, 2, "hello"));
        assert!(!accepts_translation(&sel, 1, "hello"));
        assert!(!accepts_translation(&sel, 2, "previous"));
        sel.mode = false;
        assert!(!accepts_translation(&sel, 2, "hello"));
    }
}
