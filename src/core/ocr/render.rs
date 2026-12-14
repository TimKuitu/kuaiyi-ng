use super::*;

// ---- 颜色采样与 GDI 贴字渲染 ----

/// 采样矩形外围 1-2px 主背景色（4-bit 量化众数桶求均值，抗锯齿毛边）
pub(super) fn sample_bg_color(
    bgra: &[u8],
    w: i32,
    h: i32,
    bx: i32,
    by: i32,
    bw: i32,
    bh: i32,
) -> COLORREF {
    let mut counts = [0i32; 4096];
    let mut sum_r = [0u64; 4096];
    let mut sum_g = [0u64; 4096];
    let mut sum_b = [0u64; 4096];

    let x0 = (bx - 2).max(0);
    let y0 = (by - 2).max(0);
    let x1 = (bx + bw + 1).min(w - 1);
    let y1 = (by + bh + 1).min(h - 1);

    let mut best_idx = 0usize;
    let mut best_cnt = 0i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x > bx + 1 && x < bx + bw - 2 && y > by + 1 && y < by + bh - 2 {
                continue;
            }
            let off = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let b = bgra[off] as usize;
            let g = bgra[off + 1] as usize;
            let r = bgra[off + 2] as usize;
            let idx = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
            counts[idx] += 1;
            sum_r[idx] += r as u64;
            sum_g[idx] += g as u64;
            sum_b[idx] += b as u64;
            if counts[idx] > best_cnt {
                best_cnt = counts[idx];
                best_idx = idx;
            }
        }
    }
    if best_cnt == 0 {
        return rgb(255, 255, 255);
    }
    let cnt = best_cnt as u64;
    rgb(
        (sum_r[best_idx] / cnt) as u8,
        (sum_g[best_idx] / cnt) as u8,
        (sum_b[best_idx] / cnt) as u8,
    )
}

/// 选择与背景高对比度的文字色（优先采样原文字主色）
pub(super) fn sample_fg_color(
    bgra: &[u8],
    w: i32,
    h: i32,
    box_rc: (i32, i32, i32, i32),
    bg: COLORREF,
) -> COLORREF {
    let (bx, by, bw, bh) = box_rc;
    let bg_r = get_r_value(bg);
    let bg_g = get_g_value(bg);
    let bg_b = get_b_value(bg);
    let bg_y = (299 * bg_r + 587 * bg_g + 114 * bg_b) / 1000;

    let x0 = bx.max(0);
    let y0 = by.max(0);
    let x1 = (bx + bw).min(w);
    let y1 = (by + bh).min(h);

    let mut sr = 0u64;
    let mut sg = 0u64;
    let mut sb = 0u64;
    let mut cnt = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let off = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let b = bgra[off] as i32;
            let g = bgra[off + 1] as i32;
            let r = bgra[off + 2] as i32;
            let diff = (r - bg_r).abs() + (g - bg_g).abs() + (b - bg_b).abs();
            if diff > 110 {
                sr += r as u64;
                sg += g as u64;
                sb += b as u64;
                cnt += 1;
            }
        }
    }
    if cnt >= 8 {
        let fr = (sr / cnt) as i32;
        let fg = (sg / cnt) as i32;
        let fb = (sb / cnt) as i32;
        let fy = (299 * fr + 587 * fg + 114 * fb) / 1000;
        if (fy - bg_y).abs() >= 75 {
            return rgb(fr as u8, fg as u8, fb as u8);
        }
    }
    if bg_y > 135 {
        rgb(22, 22, 22)
    } else {
        rgb(245, 245, 245)
    }
}

const OCR_MAX_WRAP_LINES: usize = 64;

#[derive(Clone, Copy)]
struct WrapLine {
    start: usize,
    len: usize,
    width: i32,
}

fn is_latin_token_w(c: u16) -> bool {
    (c >= b'A' as u16 && c <= b'Z' as u16)
        || (c >= b'a' as u16 && c <= b'z' as u16)
        || (c >= b'0' as u16 && c <= b'9' as u16)
        || c == b'_' as u16
        || c == b'.' as u16
        || c == b'-' as u16
}

fn measure_text_cx(hdc: HDC, slice: &[u16]) -> i32 {
    if slice.is_empty() {
        return 0;
    }
    let mut sz = SIZE::default();
    // SAFETY: hdc 为有效 DC，slice 指向 slice.len() 个 UTF-16 字符
    unsafe {
        let _ = GetTextExtentPoint32W(hdc, slice.as_ptr(), slice.len() as i32, &mut sz);
    }
    sz.cx
}

fn wrap_wide_text(
    hdc: HDC,
    wz: &[u16],
    max_w: i32,
    allow_wrap: bool,
) -> (Vec<WrapLine>, i32, bool) {
    if wz.is_empty() || max_w <= 0 {
        return (Vec::new(), 0, false);
    }
    if !allow_wrap {
        let cx = measure_text_cx(hdc, wz);
        return (
            vec![WrapLine {
                start: 0,
                len: wz.len(),
                width: cx,
            }],
            cx,
            false,
        );
    }

    let mut lines = Vec::new();
    let mut max_line_w = 0i32;
    let mut p = 0usize;
    let n = wz.len();

    while p < n {
        if wz[p] == b'\r' as u16 || wz[p] == b'\n' as u16 {
            p += 1;
            continue;
        }
        while p < n && (wz[p] == b' ' as u16 || wz[p] == b'\t' as u16) {
            p += 1;
        }
        if p >= n || wz[p] == b'\r' as u16 || wz[p] == b'\n' as u16 {
            continue;
        }
        if lines.len() >= OCR_MAX_WRAP_LINES {
            return (lines, max_line_w, true);
        }

        let line_start = p;
        let mut line_len = 0usize;
        while p < n && wz[p] != b'\r' as u16 && wz[p] != b'\n' as u16 {
            let tok_start = p;
            let mut tok_len = 1usize;
            if wz[p] == b' ' as u16 || wz[p] == b'\t' as u16 {
                while tok_start + tok_len < n
                    && (wz[tok_start + tok_len] == b' ' as u16
                        || wz[tok_start + tok_len] == b'\t' as u16)
                {
                    tok_len += 1;
                }
            } else if is_latin_token_w(wz[p]) {
                while tok_start + tok_len < n && is_latin_token_w(wz[tok_start + tok_len]) {
                    tok_len += 1;
                }
            }

            let cand_len = (tok_start + tok_len) - line_start;
            let cx = measure_text_cx(hdc, &wz[line_start..line_start + cand_len]);
            if cx <= max_w {
                line_len = cand_len;
                p = tok_start + tok_len;
            } else if line_len > 0 {
                break;
            } else {
                let mut fit = 1usize;
                for k in 2..=tok_len {
                    if measure_text_cx(hdc, &wz[line_start..line_start + k]) > max_w {
                        break;
                    }
                    fit = k;
                }
                line_len = fit;
                p = line_start + fit;
                break;
            }
        }

        while line_len > 0
            && (wz[line_start + line_len - 1] == b' ' as u16
                || wz[line_start + line_len - 1] == b'\t' as u16)
        {
            line_len -= 1;
        }
        if line_len > 0 {
            let line_w = measure_text_cx(hdc, &wz[line_start..line_start + line_len]);
            max_line_w = max_line_w.max(line_w);
            lines.push(WrapLine {
                start: line_start,
                len: line_len,
                width: line_w,
            });
        }
    }
    (lines, max_line_w, false)
}

fn create_overlay_font(fh: i32, n_width: i32) -> HFONT {
    let face = utf8_to_wide("Microsoft YaHei UI");
    // SAFETY: face 以 '\0' 结尾，参数符合 CreateFontW 要求
    unsafe {
        CreateFontW(
            -fh,
            n_width,
            0,
            0,
            FW_NORMAL,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            face.as_ptr(),
        )
    }
}

fn calc_visual_total_h(fh: i32, n_lines: usize) -> (i32, i32, i32) {
    let vis_h = (((fh as f32) * 0.90).ceil() as i32).max(5);
    let step = (((fh as f32) * 1.15).ceil() as i32).max(vis_h + 1);
    let total = if n_lines <= 1 {
        vis_h
    } else {
        ((n_lines as i32) - 1) * step + vis_h
    };
    (total, vis_h, step)
}

fn test_font_fit(
    hdc: HDC,
    wz: &[u16],
    avail_w: i32,
    avail_h: i32,
    fh: i32,
    allow_wrap: bool,
) -> bool {
    let f = create_overlay_font(fh, 0);
    if f.is_null() {
        return false;
    }
    // SAFETY: f 为有效 HFONT，先选中测量再恢复并释放
    let (lines, max_lw, overflow) = unsafe {
        let old_f = SelectObject(hdc, f);
        let res = wrap_wide_text(hdc, wz, avail_w, allow_wrap);
        let _ = SelectObject(hdc, old_f);
        let _ = DeleteObject(f);
        res
    };
    if overflow || lines.is_empty() || max_lw > avail_w {
        return false;
    }
    let (total_h, _, _) = calc_visual_total_h(fh, lines.len());
    total_h <= avail_h
}

fn find_best_fh(
    hdc: HDC,
    wz: &[u16],
    avail_w: i32,
    avail_h: i32,
    min_fh: i32,
    max_fh: i32,
    allow_wrap: bool,
) -> i32 {
    if max_fh < min_fh {
        return 0;
    }
    let mut lo = min_fh;
    let mut hi = max_fh;
    let mut best = 0;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        if test_font_fit(hdc, wz, avail_w, avail_h, mid, allow_wrap) {
            best = mid;
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    best
}

pub(super) fn compute_safe_vpad(
    blks: &[TextBlock],
    idx: usize,
    img_h: i32,
    orig_h: i32,
) -> (i32, i32) {
    let b = &blks[idx];
    let mut gap_top = b.y.max(0);
    let mut gap_bot = (img_h - (b.y + b.h)).max(0);

    for (j, o) in blks.iter().enumerate() {
        if j == idx {
            continue;
        }
        if o.x + o.w <= b.x - 2 || o.x >= b.x + b.w + 2 {
            continue;
        }
        if o.y + o.h <= b.y {
            gap_top = gap_top.min(b.y - (o.y + o.h));
        } else if o.y >= b.y + b.h {
            gap_bot = gap_bot.min(o.y - (b.y + b.h));
        }
    }

    let pad_cap = (((orig_h as f32) * 0.28).ceil() as i32).max(2);
    let pt = if gap_top > 2 {
        (gap_top - 1) / 2
    } else if gap_top > 0 {
        1
    } else {
        0
    }
    .min(pad_cap);
    let pb = if gap_bot > 2 {
        (gap_bot - 1) / 2
    } else if gap_bot > 0 {
        1
    } else {
        0
    }
    .min(pad_cap);
    (pt, pb)
}

pub(super) fn render_blocks(
    bgra_in: &[u8],
    bgra_out: &mut [u8],
    w: i32,
    h: i32,
    blks: &[TextBlock],
) {
    let img_bytes = (w as usize) * (h as usize) * 4;
    bgra_out[..img_bytes].copy_from_slice(&bgra_in[..img_bytes]);
    if blks.is_empty() {
        return;
    }

    let Some(mut surface) = dib::Surface::new(w, h) else {
        return;
    };
    if surface.write(bgra_in).is_none() {
        return;
    }
    let hdc = surface.dc();
    // SAFETY: surface 在绘制完成前持有内存 DC 和位图。
    unsafe {
        let _ = SetBkMode(hdc, TRANSPARENT);

        for (i, b) in blks.iter().enumerate() {
            if b.skip_translate || b.zh.is_empty() {
                continue;
            }
            let wz_full = utf8_to_wide(&b.zh);
            let wz = &wz_full[..wz_full.len().saturating_sub(1)];
            if wz.is_empty() {
                continue;
            }

            let orig_h = (if b.n_lines > 1 { b.line_h } else { b.h }).max(8);
            let (pad_top, pad_bot) = compute_safe_vpad(blks, i, h, orig_h);

            let safe_rc = RECT {
                left: b.x.max(0),
                right: (b.x + b.w + 2).min(w),
                top: (b.y - pad_top).max(0),
                bottom: (b.y + b.h + pad_bot).min(h),
            };
            let avail_w = safe_rc.right - safe_rc.left;
            let avail_h = safe_rc.bottom - safe_rc.top;
            if avail_w <= 2 || avail_h <= 2 {
                continue;
            }

            let base_fh = ((orig_h as f32) * 1.05 + 0.5).floor() as i32;
            let max_fh = (((orig_h as f32) * 1.05 * 1.15 + 0.5).floor() as i32).clamp(10, 72);
            let min_fh = (if orig_h < 10 { 7 } else { 8 }).min(max_fh);

            let mut use_wrap = b.n_lines > 1;
            let mut best_fh = if !use_wrap {
                let fh_single = find_best_fh(hdc, wz, avail_w, avail_h, min_fh, max_fh, false);
                let fh_wrap =
                    if fh_single < (((base_fh as f32) * 0.85) as i32) && avail_h >= min_fh * 2 {
                        find_best_fh(hdc, wz, avail_w, avail_h, min_fh, max_fh, true)
                    } else {
                        0
                    };
                if fh_wrap > fh_single {
                    use_wrap = true;
                    fh_wrap
                } else {
                    fh_single
                }
            } else {
                find_best_fh(hdc, wz, avail_w, avail_h, min_fh, max_fh, true)
            };

            let mut n_width = 0;
            let mut need_ellipsis = false;
            if best_fh == 0 {
                best_fh = min_fh;
                let ftmp = create_overlay_font(best_fh, 0);
                if !ftmp.is_null() {
                    let old_f = SelectObject(hdc, ftmp);
                    let cx = measure_text_cx(hdc, wz);
                    let mut tm = TEXTMETRICW::default();
                    if cx > avail_w && GetTextMetricsW(hdc, &mut tm) != 0 && tm.tmAveCharWidth > 0 {
                        let ratio = ((avail_w as f32) / (cx as f32)).max(0.70);
                        let nw = ((tm.tmAveCharWidth as f32) * ratio) as i32;
                        if nw >= 2 && nw < tm.tmAveCharWidth {
                            n_width = nw;
                        }
                    }
                    let _ = SelectObject(hdc, old_f);
                    let _ = DeleteObject(ftmp);
                }
                need_ellipsis = true;
            }

            let hf = create_overlay_font(best_fh, n_width);
            if hf.is_null() {
                continue;
            }
            let old_f = SelectObject(hdc, hf);
            let (mut lines, _, _) = wrap_wide_text(hdc, wz, avail_w, use_wrap);
            if lines.len() > OCR_MAX_WRAP_LINES {
                lines.truncate(OCR_MAX_WRAP_LINES);
            }

            let (mut total_h, vis_h, line_step) = calc_visual_total_h(best_fh, lines.len().max(1));
            if lines.len() > 1 && total_h > avail_h {
                let max_fit_lines = (1 + if avail_h > vis_h {
                    (avail_h - vis_h) / line_step
                } else {
                    0
                }) as usize;
                if lines.len() > max_fit_lines {
                    lines.truncate(max_fit_lines);
                    need_ellipsis = true;
                    let res = calc_visual_total_h(best_fh, lines.len());
                    total_h = res.0;
                }
            }

            let bg = sample_bg_color(bgra_in, w, h, b.x, b.y, b.w, b.h);
            let fg = sample_fg_color(bgra_in, w, h, (b.x, b.y, b.w, b.h), bg);

            let mut fill_rc = RECT {
                left: (b.x - 2).max(0),
                right: (b.x + b.w + 2).min(w),
                top: (b.y - 1).max(0),
                bottom: (b.y + b.h + 1).min(h),
            };
            let mut fill_h = fill_rc.bottom - fill_rc.top;
            let need_h = total_h + 4;
            if need_h > fill_h {
                let center_y = (fill_rc.top + fill_rc.bottom) / 2;
                let mut nt = center_y - need_h / 2;
                let mut nb_y = nt + need_h;
                if nt < safe_rc.top {
                    nt = safe_rc.top;
                    nb_y = nt + need_h;
                }
                if nb_y > safe_rc.bottom {
                    nb_y = safe_rc.bottom;
                    nt = nb_y - need_h;
                }
                if nt < safe_rc.top {
                    nt = safe_rc.top;
                }
                if nt < fill_rc.top {
                    fill_rc.top = nt;
                }
                if nb_y > fill_rc.bottom {
                    fill_rc.bottom = nb_y;
                }
                fill_h = fill_rc.bottom - fill_rc.top;
            }

            let br: HBRUSH = CreateSolidBrush(bg);
            if !br.is_null() {
                let _ = FillRect(hdc, &fill_rc, br);
                let _ = DeleteObject(br);
            }

            let _ = SetTextColor(hdc, fg);
            let mut tm = TEXTMETRICW::default();
            let ink_offset = if GetTextMetricsW(hdc, &mut tm) != 0 {
                ((tm.tmInternalLeading * 2) / 3).max(0)
            } else {
                0
            };

            let ink_top = fill_rc.top + (fill_h - total_h) / 2;
            let clip_rc = RECT {
                left: safe_rc.left,
                top: fill_rc.top,
                right: safe_rc.right,
                bottom: fill_rc.bottom,
            };

            for (r, ln) in lines.iter().enumerate() {
                let draw_y = ink_top + (r as i32) * line_step - ink_offset;
                let is_last = r + 1 == lines.len();
                let line_slice = &wz[ln.start..ln.start + ln.len];
                if is_last && (need_ellipsis || ln.width > avail_w) {
                    let mut k = ln.len;
                    let mut ebuf = Vec::with_capacity(ln.len + 1);
                    while k > 0 {
                        ebuf.clear();
                        ebuf.extend_from_slice(&line_slice[..k]);
                        ebuf.push(0x2026); // '…'
                        if measure_text_cx(hdc, &ebuf) <= avail_w {
                            break;
                        }
                        k -= 1;
                    }
                    if k > 0 {
                        let _ = ExtTextOutW(
                            hdc,
                            safe_rc.left,
                            draw_y,
                            ETO_CLIPPED,
                            &clip_rc,
                            ebuf.as_ptr(),
                            ebuf.len() as UINT,
                            null(),
                        );
                    } else {
                        let _ = ExtTextOutW(
                            hdc,
                            safe_rc.left,
                            draw_y,
                            ETO_CLIPPED,
                            &clip_rc,
                            line_slice.as_ptr(),
                            line_slice.len() as UINT,
                            null(),
                        );
                    }
                } else {
                    let _ = ExtTextOutW(
                        hdc,
                        safe_rc.left,
                        draw_y,
                        ETO_CLIPPED,
                        &clip_rc,
                        line_slice.as_ptr(),
                        line_slice.len() as UINT,
                        null(),
                    );
                }
            }

            let _ = SelectObject(hdc, old_f);
            let _ = DeleteObject(hf);
        }
    }
    if surface.read(bgra_out).is_none() {
        log_write("OCR", "GDI 读回失败，保留原图");
    }
}
