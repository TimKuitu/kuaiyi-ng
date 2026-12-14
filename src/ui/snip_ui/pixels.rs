use super::*;

/// 规范化矩形坐标，保证 left <= right 且 top <= bottom
#[inline]
pub fn norm_rect(x1: i32, y1: i32, x2: i32, y2: i32) -> RECT {
    RECT {
        left: x1.min(x2),
        top: y1.min(y2),
        right: x1.max(x2),
        bottom: y1.max(y2),
    }
}

/// 裁剪 32-bit top-down BGRA 子区域
pub fn crop_bgra(src: &[u8], src_w: i32, src_h: i32, rc: RECT) -> (i32, i32, Vec<u8>) {
    let x0 = rc.left.clamp(0, src_w);
    let y0 = rc.top.clamp(0, src_h);
    let x1 = rc.right.clamp(0, src_w);
    let y1 = rc.bottom.clamp(0, src_h);
    let cw = (x1 - x0).max(0);
    let ch = (y1 - y0).max(0);
    if cw <= 0 || ch <= 0 || src.len() < (src_w as usize) * (src_h as usize) * 4 {
        return (0, 0, Vec::new());
    }
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
    let src_stride = (src_w as usize) * 4;
    let dst_stride = (cw as usize) * 4;
    for row in 0..ch as usize {
        let s_off = ((y0 as usize) + row) * src_stride + (x0 as usize) * 4;
        let d_off = row * dst_stride;
        out[d_off..d_off + dst_stride].copy_from_slice(&src[s_off..s_off + dst_stride]);
        for px in out[d_off..d_off + dst_stride].as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    (cw, ch, out)
}

/// 判断点是否落在矩形内
#[inline]
pub(super) fn pt_in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

/// 两个矩形求交
#[inline]
pub(super) fn intersect_rects(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}

/// 比较两矩形是否完全一致
#[inline]
pub(super) fn rect_eq(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

/// 按 3 档线宽返回画笔半径（像素）
#[inline]
pub fn brush_radius_for_width(width: i32) -> i32 {
    if width <= 2 {
        10
    } else if width <= 4 {
        18
    } else {
        28
    }
}

/// 按 3 档线宽返回马赛克块大小（像素）
#[inline]
pub fn mosaic_block_for_width(width: i32) -> i32 {
    if width <= 2 {
        8
    } else if width <= 4 {
        12
    } else {
        16
    }
}

/// 按 3 档线宽返回模糊半径（像素）
#[inline]
pub fn blur_radius_for_width(width: i32) -> i32 {
    if width <= 2 {
        6
    } else if width <= 4 {
        10
    } else {
        14
    }
}

/// 按全图全局网格对 ROI 区域预计算块均值马赛克图层，返回规范化 ROI 与紧凑 BGRA 缓冲
pub fn compute_mosaic_layer(
    orig: &[u8],
    w: i32,
    h: i32,
    roi: RECT,
    block_px: i32,
) -> (RECT, Vec<u8>) {
    if w <= 0 || h <= 0 || orig.len() < (w as usize) * (h as usize) * 4 {
        return (RECT::default(), Vec::new());
    }
    let blk = block_px.clamp(4, 32);
    let x0 = roi.left.clamp(0, w);
    let y0 = roi.top.clamp(0, h);
    let x1 = roi.right.clamp(0, w);
    let y1 = roi.bottom.clamp(0, h);
    if x1 <= x0 || y1 <= y0 {
        return (RECT::default(), Vec::new());
    }
    let lw = (x1 - x0) as usize;
    let lh = (y1 - y0) as usize;
    let mut out = vec![0u8; lw * lh * 4];
    let bx_start = (x0 / blk) * blk;
    let by_start = (y0 / blk) * blk;

    let mut by = by_start;
    while by < y1 {
        let bh_end = (by + blk).min(h);
        let wy0 = by.max(y0);
        let wy1 = bh_end.min(y1);
        let mut bx = bx_start;
        while bx < x1 {
            let bw_end = (bx + blk).min(w);
            let wx0 = bx.max(x0);
            let wx1 = bw_end.min(x1);
            let mut sb = 0u64;
            let mut sg = 0u64;
            let mut sr = 0u64;
            let mut cnt = 0u64;
            for py in by..bh_end {
                let row_off = (py as usize) * (w as usize);
                for px in bx..bw_end {
                    let off = (row_off + (px as usize)) * 4;
                    sb += orig[off] as u64;
                    sg += orig[off + 1] as u64;
                    sr += orig[off + 2] as u64;
                    cnt += 1;
                }
            }
            if let (Some(ab), Some(ag), Some(ar)) = (
                sb.checked_div(cnt),
                sg.checked_div(cnt),
                sr.checked_div(cnt),
            ) {
                let (ab, ag, ar) = (ab as u8, ag as u8, ar as u8);
                for py in wy0..wy1 {
                    let dst_row = ((py - y0) as usize) * lw;
                    for px in wx0..wx1 {
                        let d_off = (dst_row + ((px - x0) as usize)) * 4;
                        out[d_off] = ab;
                        out[d_off + 1] = ag;
                        out[d_off + 2] = ar;
                        out[d_off + 3] = 255;
                    }
                }
            }
            bx += blk;
        }
        by += blk;
    }

    (
        RECT {
            left: x0,
            top: y0,
            right: x1,
            bottom: y1,
        },
        out,
    )
}

/// 将指定图层矩形拷贝回目标 BGRA 画布
fn blit_layer_rect_to_bgra(dst: &mut [u8], dst_w: i32, dst_h: i32, layer_rc: RECT, layer: &[u8]) {
    let lw = (layer_rc.right - layer_rc.left).max(0);
    let lh = (layer_rc.bottom - layer_rc.top).max(0);
    if dst_w <= 0
        || dst_h <= 0
        || lw <= 0
        || lh <= 0
        || dst.len() < (dst_w as usize) * (dst_h as usize) * 4
        || layer.len() < (lw as usize) * (lh as usize) * 4
    {
        return;
    }
    let row_bytes = (lw as usize) * 4;
    for row in 0..lh {
        let s_off = (row as usize) * row_bytes;
        let d_off =
            (((layer_rc.top + row) as usize) * (dst_w as usize) + (layer_rc.left as usize)) * 4;
        dst[d_off..d_off + row_bytes].copy_from_slice(&layer[s_off..s_off + row_bytes]);
    }
}

/// 对 top-down BGRA 指定矩形执行块均值马赛克
pub fn apply_mosaic_to_bgra(bgra: &mut [u8], w: i32, h: i32, rc: RECT, block_px: i32) {
    let (layer_rc, layer) = compute_mosaic_layer(bgra, w, h, rc, block_px);
    if !layer.is_empty() {
        blit_layer_rect_to_bgra(bgra, w, h, layer_rc, &layer);
    }
}

/// 滑动窗口水平 1D 盒式模糊（边缘 clamp 复制，消除边缘黑边）
fn box_blur_h(src: &[u8], dst: &mut [u8], pw: i32, ph: i32, rad: i32) {
    let ksize = (2 * rad + 1) as u32;
    let half = ksize / 2;
    let pw_u = pw as usize;
    for y in 0..ph as usize {
        let row = y * pw_u;
        let p0 = row * 4;
        let b0 = src[p0] as u32;
        let g0 = src[p0 + 1] as u32;
        let r0 = src[p0 + 2] as u32;
        let mut sb = b0 * ((rad as u32) + 1);
        let mut sg = g0 * ((rad as u32) + 1);
        let mut sr = r0 * ((rad as u32) + 1);
        for k in 1..=rad {
            let sx = k.min(pw - 1) as usize;
            let off = (row + sx) * 4;
            sb += src[off] as u32;
            sg += src[off + 1] as u32;
            sr += src[off + 2] as u32;
        }
        for x in 0..pw {
            let d_off = (row + (x as usize)) * 4;
            dst[d_off] = ((sb + half) / ksize) as u8;
            dst[d_off + 1] = ((sg + half) / ksize) as u8;
            dst[d_off + 2] = ((sr + half) / ksize) as u8;
            dst[d_off + 3] = 255;

            let add_x = (x + 1 + rad).min(pw - 1) as usize;
            let sub_x = (x - rad).max(0) as usize;
            let a_off = (row + add_x) * 4;
            let s_off = (row + sub_x) * 4;
            sb = sb + (src[a_off] as u32) - (src[s_off] as u32);
            sg = sg + (src[a_off + 1] as u32) - (src[s_off + 1] as u32);
            sr = sr + (src[a_off + 2] as u32) - (src[s_off + 2] as u32);
        }
    }
}

/// 行优先滑动窗口垂直 1D 盒式模糊（高缓存命中，无列跳跃）
fn box_blur_v(src: &[u8], dst: &mut [u8], pw: i32, ph: i32, rad: i32, col_sum: &mut [u32]) {
    let ksize = (2 * rad + 1) as u32;
    let half = ksize / 2;
    let pw_u = pw as usize;
    let mul0 = (rad as u32) + 1;
    for x in 0..pw_u {
        let off = x * 4;
        let c = x * 3;
        col_sum[c] = (src[off] as u32) * mul0;
        col_sum[c + 1] = (src[off + 1] as u32) * mul0;
        col_sum[c + 2] = (src[off + 2] as u32) * mul0;
    }
    for k in 1..=rad {
        let sy = k.min(ph - 1) as usize;
        let row_off = sy * pw_u;
        for x in 0..pw_u {
            let off = (row_off + x) * 4;
            let c = x * 3;
            col_sum[c] += src[off] as u32;
            col_sum[c + 1] += src[off + 1] as u32;
            col_sum[c + 2] += src[off + 2] as u32;
        }
    }
    for y in 0..ph {
        let d_row = (y as usize) * pw_u;
        for x in 0..pw_u {
            let d_off = (d_row + x) * 4;
            let c = x * 3;
            dst[d_off] = ((col_sum[c] + half) / ksize) as u8;
            dst[d_off + 1] = ((col_sum[c + 1] + half) / ksize) as u8;
            dst[d_off + 2] = ((col_sum[c + 2] + half) / ksize) as u8;
            dst[d_off + 3] = 255;
        }
        if y + 1 < ph {
            let add_y = (y + 1 + rad).min(ph - 1) as usize;
            let sub_y = (y - rad).max(0) as usize;
            let a_row = add_y * pw_u;
            let s_row = sub_y * pw_u;
            for x in 0..pw_u {
                let a_off = (a_row + x) * 4;
                let s_off = (s_row + x) * 4;
                let c = x * 3;
                col_sum[c] = col_sum[c] + (src[a_off] as u32) - (src[s_off] as u32);
                col_sum[c + 1] = col_sum[c + 1] + (src[a_off + 1] as u32) - (src[s_off + 1] as u32);
                col_sum[c + 2] = col_sum[c + 2] + (src[a_off + 2] as u32) - (src[s_off + 2] as u32);
            }
        }
    }
}

/// 对 ROI 区域基于外扩上下文执行 2 轮可分离平滑盒式模糊，返回规范化 ROI 与紧凑 BGRA 缓冲
pub fn compute_blur_layer(orig: &[u8], w: i32, h: i32, roi: RECT, radius: i32) -> (RECT, Vec<u8>) {
    if w <= 0 || h <= 0 || orig.len() < (w as usize) * (h as usize) * 4 {
        return (RECT::default(), Vec::new());
    }
    let rad = radius.clamp(2, 24);
    let rx0 = roi.left.clamp(0, w);
    let ry0 = roi.top.clamp(0, h);
    let rx1 = roi.right.clamp(0, w);
    let ry1 = roi.bottom.clamp(0, h);
    if rx1 <= rx0 || ry1 <= ry0 {
        return (RECT::default(), Vec::new());
    }
    let pad = (rad * 2).min(48);
    let px0 = (rx0 - pad).max(0);
    let py0 = (ry0 - pad).max(0);
    let px1 = (rx1 + pad).min(w);
    let py1 = (ry1 + pad).min(h);
    let (pw, ph, mut buf) = crop_bgra(
        orig,
        w,
        h,
        RECT {
            left: px0,
            top: py0,
            right: px1,
            bottom: py1,
        },
    );
    if pw <= 0 || ph <= 0 {
        return (RECT::default(), Vec::new());
    }
    let mut tmp = vec![0u8; buf.len()];
    let mut col_sum = vec![0u32; (pw as usize) * 3];
    for _ in 0..2 {
        box_blur_h(&buf, &mut tmp, pw, ph, rad);
        box_blur_v(&tmp, &mut buf, pw, ph, rad, &mut col_sum);
    }

    let (_, _, out) = crop_bgra(
        &buf,
        pw,
        ph,
        RECT {
            left: rx0 - px0,
            top: ry0 - py0,
            right: rx1 - px0,
            bottom: ry1 - py0,
        },
    );
    (
        RECT {
            left: rx0,
            top: ry0,
            right: rx1,
            bottom: ry1,
        },
        out,
    )
}

/// 对 top-down BGRA 指定矩形执行可分离平滑均值模糊
pub fn apply_blur_to_bgra(bgra: &mut [u8], w: i32, h: i32, rc: RECT, radius: i32) {
    let (layer_rc, layer) = compute_blur_layer(bgra, w, h, rc, radius);
    if !layer.is_empty() {
        blit_layer_rect_to_bgra(bgra, w, h, layer_rc, &layer);
    }
}

/// 将预计算滤镜图层沿线段 `(p0 -> p1)` 的圆角胶囊画笔范围印到目标 BGRA 画布
#[allow(clippy::too_many_arguments)]
pub fn stamp_brush_capsule(
    dst: &mut [u8],
    dst_w: i32,
    dst_h: i32,
    layer_rc: RECT,
    layer: &[u8],
    p0: (i32, i32),
    p1: (i32, i32),
    brush_r: i32,
    clip_rc: RECT,
) {
    let lw = layer_rc.right - layer_rc.left;
    let lh = layer_rc.bottom - layer_rc.top;
    if dst_w <= 0
        || dst_h <= 0
        || lw <= 0
        || lh <= 0
        || dst.len() < (dst_w as usize) * (dst_h as usize) * 4
        || layer.len() < (lw as usize) * (lh as usize) * 4
    {
        return;
    }
    let r = brush_r.max(1);
    let cap_rc = RECT {
        left: p0.0.min(p1.0) - r,
        top: p0.1.min(p1.1) - r,
        right: p0.0.max(p1.0) + r + 1,
        bottom: p0.1.max(p1.1) + r + 1,
    };
    let dst_rc = RECT {
        left: 0,
        top: 0,
        right: dst_w,
        bottom: dst_h,
    };
    let valid_rc = intersect_rects(
        intersect_rects(cap_rc, dst_rc),
        intersect_rects(layer_rc, clip_rc),
    );
    if valid_rc.right <= valid_rc.left || valid_rc.bottom <= valid_rc.top {
        return;
    }

    let vx = (p1.0 - p0.0) as f32;
    let vy = (p1.1 - p0.1) as f32;
    let len2 = vx * vx + vy * vy;
    let r2_i = (r as i64) * (r as i64);
    let r2_f = r2_i as f32;

    for py in valid_rc.top..valid_rc.bottom {
        let dst_row = (py as usize) * (dst_w as usize);
        let lyr_row = ((py - layer_rc.top) as usize) * (lw as usize);
        let dy0 = py - p0.1;
        for px in valid_rc.left..valid_rc.right {
            let hit = if len2 < 0.0001 {
                let dx0 = (px - p0.0) as i64;
                let dy0_i = dy0 as i64;
                dx0 * dx0 + dy0_i * dy0_i <= r2_i
            } else {
                let t = (((px - p0.0) as f32 * vx + (dy0 as f32) * vy) / len2).clamp(0.0, 1.0);
                let cx = (p0.0 as f32) + t * vx - (px as f32);
                let cy = (p0.1 as f32) + t * vy - (py as f32);
                cx * cx + cy * cy <= r2_f
            };
            if hit {
                let s_off = (lyr_row + ((px - layer_rc.left) as usize)) * 4;
                let d_off = (dst_row + (px as usize)) * 4;
                dst[d_off] = layer[s_off];
                dst[d_off + 1] = layer[s_off + 1];
                dst[d_off + 2] = layer[s_off + 2];
                dst[d_off + 3] = 255;
            }
        }
    }
}

/// 将整条自由涂抹路径从预计算滤镜图层印到目标 BGRA 画布
#[allow(clippy::too_many_arguments)]
pub fn apply_brush_stroke_from_layer(
    dst: &mut [u8],
    dst_w: i32,
    dst_h: i32,
    layer_rc: RECT,
    layer: &[u8],
    pts: &[(i32, i32)],
    brush_r: i32,
    clip_rc: RECT,
) {
    if pts.is_empty() {
        return;
    }
    if pts.len() == 1 {
        stamp_brush_capsule(
            dst, dst_w, dst_h, layer_rc, layer, pts[0], pts[0], brush_r, clip_rc,
        );
        return;
    }
    for seg in pts.windows(2) {
        stamp_brush_capsule(
            dst, dst_w, dst_h, layer_rc, layer, seg[0], seg[1], brush_r, clip_rc,
        );
    }
}
