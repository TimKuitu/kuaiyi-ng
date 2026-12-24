use super::*;

// ---- Overlay 绘制与事件处理 ----

unsafe fn draw_overlay_tool_icon(g: *mut c_void, id: i32, rc: RECT, col: u32) {
    let cx = (rc.left + rc.right) as f32 * 0.5;
    let cy = (rc.top + rc.bottom) as f32 * 0.5;
    let mut pen: *mut c_void = null_mut();
    let mut br: *mut c_void = null_mut();
    GdipCreatePen1(col, 1.6, GP_UNIT_PIXEL, &mut pen);
    GdipCreateSolidFill(col, &mut br);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, GP_LINE_CAP_ROUND);
        GdipSetPenEndCap(pen, GP_LINE_CAP_ROUND);
        GdipSetPenLineJoin(pen, GP_LINE_JOIN_ROUND);
    }
    match id {
        BTN_RECT if !pen.is_null() => {
            GdipDrawRectangle(g, pen, cx - 6.5, cy - 5.0, 13.0, 10.0);
        }
        BTN_ELLIPSE if !pen.is_null() => {
            GdipDrawEllipse(g, pen, cx - 6.5, cy - 5.0, 13.0, 10.0);
        }
        BTN_LINE if !pen.is_null() => {
            GdipDrawLine(g, pen, cx - 6.0, cy + 5.0, cx + 6.0, cy - 5.0);
        }
        BTN_ARROW if !pen.is_null() => {
            GdipDrawLine(g, pen, cx - 5.5, cy + 5.5, cx + 5.5, cy - 5.5);
            GdipDrawLine(g, pen, cx + 5.5, cy - 5.5, cx + 0.5, cy - 5.5);
            GdipDrawLine(g, pen, cx + 5.5, cy - 5.5, cx + 5.5, cy - 0.5);
        }
        BTN_PEN if !pen.is_null() => {
            let pts = [
                GpPointF {
                    x: cx - 6.0,
                    y: cy + 3.0,
                },
                GpPointF {
                    x: cx - 2.0,
                    y: cy - 4.0,
                },
                GpPointF {
                    x: cx + 2.0,
                    y: cy + 4.0,
                },
                GpPointF {
                    x: cx + 6.0,
                    y: cy - 3.0,
                },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), 4);
        }
        BTN_MARKER => {
            let mut pw: *mut c_void = null_mut();
            if GdipCreatePen1(
                (col & 0x00FF_FFFF) | (135 << 24),
                5.0,
                GP_UNIT_PIXEL,
                &mut pw,
            ) == GP_OK
                && !pw.is_null()
            {
                GdipSetPenStartCap(pw, GP_LINE_CAP_ROUND);
                GdipSetPenEndCap(pw, GP_LINE_CAP_ROUND);
                GdipDrawLine(g, pw, cx - 5.0, cy + 4.0, cx + 5.0, cy - 4.0);
                GdipDeletePen(pw);
            }
            if !pen.is_null() {
                GdipDrawLine(g, pen, cx - 5.5, cy + 6.0, cx + 5.5, cy + 6.0);
            }
        }
        BTN_NUMBER if !pen.is_null() => {
            GdipDrawEllipse(g, pen, cx - 6.5, cy - 6.5, 13.0, 13.0);
            GdipDrawLine(g, pen, cx, cy - 3.0, cx, cy + 3.5);
        }
        BTN_TEXT if !pen.is_null() => {
            let pts = [
                GpPointF {
                    x: cx - 4.5,
                    y: cy + 5.5,
                },
                GpPointF { x: cx, y: cy - 5.5 },
                GpPointF {
                    x: cx + 4.5,
                    y: cy + 5.5,
                },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), 3);
            GdipDrawLine(g, pen, cx - 2.8, cy + 1.5, cx + 2.8, cy + 1.5);
        }
        BTN_MOSAIC if !br.is_null() => {
            for r in 0..3 {
                for c in 0..3 {
                    if ((r + c) & 1) == 0 {
                        GdipFillRectangle(
                            g,
                            br,
                            cx - 6.0 + (c as f32) * 4.2,
                            cy - 6.0 + (r as f32) * 4.2,
                            3.6,
                            3.6,
                        );
                    }
                }
            }
        }
        BTN_BLUR if !pen.is_null() => {
            GdipDrawEllipse(g, pen, cx - 6.0, cy - 6.0, 12.0, 12.0);
            GdipDrawEllipse(g, pen, cx - 2.8, cy - 2.8, 5.6, 5.6);
        }
        BTN_UNDO if !pen.is_null() => {
            let pts = [
                GpPointF {
                    x: cx - 5.5,
                    y: cy - 1.5,
                },
                GpPointF {
                    x: cx + 2.0,
                    y: cy - 4.5,
                },
                GpPointF {
                    x: cx + 5.5,
                    y: cy + 0.5,
                },
                GpPointF {
                    x: cx + 1.5,
                    y: cy + 4.5,
                },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), 4);
            GdipDrawLine(g, pen, cx - 5.5, cy - 1.5, cx - 1.5, cy - 4.5);
            GdipDrawLine(g, pen, cx - 5.5, cy - 1.5, cx - 2.5, cy + 2.2);
        }
        BTN_REDO if !pen.is_null() => {
            let pts = [
                GpPointF {
                    x: cx + 5.5,
                    y: cy - 1.5,
                },
                GpPointF {
                    x: cx - 2.0,
                    y: cy - 4.5,
                },
                GpPointF {
                    x: cx - 5.5,
                    y: cy + 0.5,
                },
                GpPointF {
                    x: cx - 1.5,
                    y: cy + 4.5,
                },
            ];
            GdipDrawLines(g, pen, pts.as_ptr(), 4);
            GdipDrawLine(g, pen, cx + 5.5, cy - 1.5, cx + 1.5, cy - 4.5);
            GdipDrawLine(g, pen, cx + 5.5, cy - 1.5, cx + 2.5, cy + 2.2);
        }
        _ => {}
    }
    if !pen.is_null() {
        GdipDeletePen(pen);
    }
    if !br.is_null() {
        GdipDeleteBrush(br);
    }
}

unsafe fn draw_overlay_magnifier(
    hdc_back: HDC,
    hdc_orig: HDC,
    ov: &OverlayState,
    sel: RECT,
    hf_mag: HFONT,
) {
    let mx = ov.mouse_pt.x;
    let my = ov.mouse_pt.y;
    if mx < 0 || my < 0 || mx >= ov.vw || my >= ov.vh {
        return;
    }
    const BOX_W: i32 = 132;
    const MAG_H: i32 = 96;
    const INFO_H: i32 = 76;
    const BOX_H: i32 = MAG_H + INFO_H;

    let mon = monitor_bounds_for_point(&ov.mon_rects, ov.vw, ov.vh, mx, my);
    let mut bx = mx + 18;
    let mut by = my + 22;
    if bx + BOX_W > mon.right - 6 {
        bx = mx - BOX_W - 18;
    }
    if by + BOX_H > mon.bottom - 6 {
        by = my - BOX_H - 18;
    }
    bx = bx.clamp(mon.left + 4, (mon.right - BOX_W - 4).max(mon.left + 4));
    by = by.clamp(mon.top + 4, (mon.bottom - BOX_H - 4).max(mon.top + 4));

    let full_rc = RECT {
        left: bx,
        top: by,
        right: bx + BOX_W,
        bottom: by + BOX_H,
    };
    let bg = CreateSolidBrush(rgb(24, 27, 34));
    FillRect(hdc_back, &full_rc, bg);
    DeleteObject(bg);

    let sx = mx - 5;
    let sy = my - 4;
    let cl = sx.max(0);
    let ct = sy.max(0);
    let cr = (sx + 11).min(ov.vw);
    let cb = (sy + 8).min(ov.vh);
    if cr > cl && cb > ct {
        SetStretchBltMode(hdc_back, COLORONCOLOR);
        StretchBlt(
            hdc_back,
            bx + (cl - sx) * 12,
            by + (ct - sy) * 12,
            (cr - cl) * 12,
            (cb - ct) * 12,
            hdc_orig,
            cl,
            ct,
            cr - cl,
            cb - ct,
            SRCCOPY,
        );
    }

    let pen_cross = CreatePen(PS_SOLID, 1, rgb(59, 130, 246));
    let op = SelectObject(hdc_back, pen_cross);
    let ob = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
    crate::ui::win32_ui::Rectangle(hdc_back, bx + 60, by + 48, bx + 72, by + 60);
    SelectObject(hdc_back, ob);
    SelectObject(hdc_back, op);
    DeleteObject(pen_cross);

    let off = ((my as usize) * (ov.vw as usize) + (mx as usize)) * 4;
    let (b_v, g_v, r_v) = (
        ov.orig_bgra[off],
        ov.orig_bgra[off + 1],
        ov.orig_bgra[off + 2],
    );
    let hex_s = format!("#{r_v:02X}{g_v:02X}{b_v:02X}");

    let sw_rc = RECT {
        left: bx + 8,
        top: by + MAG_H + 8,
        right: bx + 22,
        bottom: by + MAG_H + 22,
    };
    let sw_br = CreateSolidBrush(rgb(r_v, g_v, b_v));
    FillRect(hdc_back, &sw_rc, sw_br);
    DeleteObject(sw_br);

    let own_hf = if hf_mag.is_null() {
        let wf = utf8_to_wide("Microsoft YaHei UI");
        CreateFontW(
            -11,
            0,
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
            wf.as_ptr(),
        )
    } else {
        null_mut()
    };
    let use_hf = if hf_mag.is_null() { own_hf } else { hf_mag };
    let old_f = SelectObject(hdc_back, use_hf);
    SetBkMode(hdc_back, TRANSPARENT);
    SetTextColor(hdc_back, rgb(236, 242, 252));
    let sw = (sel.right - sel.left).max(0);
    let sh = (sel.bottom - sel.top).max(0);
    let mut r1 = RECT {
        left: bx + 28,
        top: by + MAG_H + 5,
        right: bx + BOX_W - 4,
        bottom: by + MAG_H + 24,
    };
    let wt1 = utf8_to_wide(&format!("{hex_s}  {sw}×{sh}"));
    DrawTextW(
        hdc_back,
        wt1.as_ptr(),
        -1,
        &mut r1,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SetTextColor(hdc_back, rgb(148, 163, 184));
    let mut r2 = RECT {
        left: bx + 8,
        top: by + MAG_H + 25,
        right: bx + BOX_W - 4,
        bottom: by + BOX_H - 4,
    };
    let hint_line = if !ov.has_sel && ov.hover_levels_len > 1 {
        if ov.hover_depth < ov.hover_whole_idx {
            "\n滚轮/Tab 选整窗"
        } else {
            "\n滚轮/Tab 选分区"
        }
    } else {
        ""
    };
    let wt2 = utf8_to_wide(&format!("RGB({r_v},{g_v},{b_v})\n按 C 复制色值{hint_line}"));
    DrawTextW(
        hdc_back,
        wt2.as_ptr(),
        -1,
        &mut r2,
        DT_LEFT | DT_TOP | DT_NOPREFIX,
    );
    SelectObject(hdc_back, old_f);
    if !own_hf.is_null() {
        DeleteObject(own_hf);
    }

    let pen_bd = CreatePen(PS_SOLID, 1, rgb(68, 76, 92));
    let op2 = SelectObject(hdc_back, pen_bd);
    let ob2 = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
    crate::ui::win32_ui::Rectangle(hdc_back, bx, by, bx + BOX_W, by + BOX_H);
    SelectObject(hdc_back, ob2);
    SelectObject(hdc_back, op2);
    DeleteObject(pen_bd);
}

unsafe fn paint_overlay(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    SNIP_MGR.with(|m| {
        let Ok(mgr) = m.try_borrow() else {
            return;
        };
        let ov = &mgr.overlay;
        let gdi = &ov.gdi;
        if ov.vw <= 0 || ov.vh <= 0 || gdi.hdc_back.is_null() {
            return;
        }
        let hdc_back = gdi.hdc_back;

        // 1. 极速复制预暗化全屏底图（零 AlphaBlend / 零每帧位图分配）
        BitBlt(hdc_back, 0, 0, ov.vw, ov.vh, gdi.hdc_dim, 0, 0, SRCCOPY);

        let sel = if ov.has_sel {
            norm_rect(
                ov.sel_rc.left,
                ov.sel_rc.top,
                ov.sel_rc.right,
                ov.sel_rc.bottom,
            )
        } else if ov.hover_win_rc.right > ov.hover_win_rc.left {
            ov.hover_win_rc
        } else {
            RECT::default()
        };

        let show_brush_ring = ov.has_sel
            && !ov.dragging_sel
            && matches!(ov.cur_tool, AnnotTool::Mosaic | AnnotTool::Blur)
            && pt_in_rect(sel, ov.mouse_pt.x, ov.mouse_pt.y)
            && !pt_in_rect(ov.bar_rc, ov.mouse_pt.x, ov.mouse_pt.y)
            && (ov.cur_tool == AnnotTool::None
                || !pt_in_rect(ov.sub_bar_rc, ov.mouse_pt.x, ov.mouse_pt.y));

        // 2. 将选区（含已涂抹工作底图）BitBlt 到高亮区，并裁剪绘制矢量标注与画笔预览圈
        if sel.right > sel.left && sel.bottom > sel.top {
            BitBlt(
                hdc_back,
                sel.left,
                sel.top,
                sel.right - sel.left,
                sel.bottom - sel.top,
                gdi.hdc_work,
                sel.left,
                sel.top,
                SRCCOPY,
            );

            let has_vectors = ov
                .annots
                .iter()
                .any(|it| !matches!(it.tool, AnnotTool::Mosaic | AnnotTool::Blur))
                || ov
                    .draft_annot
                    .as_ref()
                    .is_some_and(|d| !matches!(d.tool, AnnotTool::Mosaic | AnnotTool::Blur));

            if has_vectors || show_brush_ring {
                let hrgn = CreateRectRgn(sel.left, sel.top, sel.right, sel.bottom);
                SelectClipRgn(hdc_back, hrgn);
                if has_vectors {
                    draw_vector_annots_with_draft(
                        hdc_back,
                        &ov.annots,
                        ov.draft_annot.as_ref(),
                        0,
                        0,
                    );
                }
                if show_brush_ring {
                    ensure_gdiplus();
                    let mut g_br: *mut c_void = null_mut();
                    if GdipCreateFromHDC(hdc_back, &mut g_br) == GP_OK && !g_br.is_null() {
                        GdipSetSmoothingMode(g_br, GP_SMOOTHING_ANTIALIAS);
                        let r = brush_radius_for_width(SIZE_WIDTHS[ov.cur_size_idx]) as f32;
                        let bx = (ov.mouse_pt.x as f32) - r;
                        let by = (ov.mouse_pt.y as f32) - r;
                        let d = r * 2.0;
                        let mut p_outer: *mut c_void = null_mut();
                        if GdipCreatePen1(argb(20, 24, 32, 200), 2.2, GP_UNIT_PIXEL, &mut p_outer)
                            == GP_OK
                            && !p_outer.is_null()
                        {
                            GdipDrawEllipse(g_br, p_outer, bx, by, d, d);
                            GdipDeletePen(p_outer);
                        }
                        let mut p_inner: *mut c_void = null_mut();
                        if GdipCreatePen1(
                            argb(255, 255, 255, 235),
                            1.2,
                            GP_UNIT_PIXEL,
                            &mut p_inner,
                        ) == GP_OK
                            && !p_inner.is_null()
                        {
                            GdipDrawEllipse(g_br, p_inner, bx, by, d, d);
                            GdipDeletePen(p_inner);
                        }
                        GdipDeleteGraphics(g_br);
                    }
                }
                SelectClipRgn(hdc_back, null_mut());
                if !hrgn.is_null() {
                    DeleteObject(hrgn);
                }
            }

            // 3. 选区亮蓝边界与 8 个调节手柄 + 尺寸角标
            let pen = CreatePen(PS_SOLID, 2, rgb(59, 130, 246));
            let op = SelectObject(hdc_back, pen);
            let ob = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
            crate::ui::win32_ui::Rectangle(hdc_back, sel.left, sel.top, sel.right, sel.bottom);
            SelectObject(hdc_back, ob);
            SelectObject(hdc_back, op);
            DeleteObject(pen);

            if ov.has_sel {
                let hs = HANDLE_SIZE / 2;
                let pts = [
                    (sel.left, sel.top),
                    ((sel.left + sel.right) / 2, sel.top),
                    (sel.right, sel.top),
                    (sel.right, (sel.top + sel.bottom) / 2),
                    (sel.right, sel.bottom),
                    ((sel.left + sel.right) / 2, sel.bottom),
                    (sel.left, sel.bottom),
                    (sel.left, (sel.top + sel.bottom) / 2),
                ];
                let br_w = CreateSolidBrush(rgb(255, 255, 255));
                let pen_h = CreatePen(PS_SOLID, 1, rgb(59, 130, 246));
                let op_h = SelectObject(hdc_back, pen_h);
                for (hx, hy) in pts {
                    let r = RECT {
                        left: hx - hs,
                        top: hy - hs,
                        right: hx + hs + 1,
                        bottom: hy + hs + 1,
                    };
                    FillRect(hdc_back, &r, br_w);
                    let ob_h = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
                    crate::ui::win32_ui::Rectangle(hdc_back, r.left, r.top, r.right, r.bottom);
                    SelectObject(hdc_back, ob_h);
                }
                SelectObject(hdc_back, op_h);
                DeleteObject(pen_h);
                DeleteObject(br_w);
            }

            // 左上角尺寸提示徽标（按当前所在显示器边界夹紧）
            let sz_txt = format!("{} × {}", sel.right - sel.left, sel.bottom - sel.top);
            let badge_mon = monitor_bounds_for_point(
                &ov.mon_rects,
                ov.vw,
                ov.vh,
                sel.left.clamp(0, (ov.vw - 1).max(0)),
                sel.top.clamp(0, (ov.vh - 1).max(0)),
            );
            let tag_y = if sel.top - badge_mon.top >= 26 {
                sel.top - 24
            } else {
                sel.top + 4
            }
            .clamp(
                badge_mon.top + 4,
                (badge_mon.bottom - 24).max(badge_mon.top + 4),
            );
            let tag_x = sel.left.clamp(
                badge_mon.left + 4,
                (badge_mon.right - 110).max(badge_mon.left + 4),
            );
            let mut tr = RECT {
                left: tag_x,
                top: tag_y,
                right: (tag_x + 104).min(badge_mon.right - 4),
                bottom: tag_y + 20,
            };
            let br_t = CreateSolidBrush(rgb(20, 24, 32));
            FillRect(hdc_back, &tr, br_t);
            DeleteObject(br_t);
            let old_f = if !gdi.hf_badge.is_null() {
                SelectObject(hdc_back, gdi.hf_badge)
            } else {
                null_mut()
            };
            SetBkMode(hdc_back, TRANSPARENT);
            SetTextColor(hdc_back, rgb(240, 244, 250));
            let wt = utf8_to_wide(&sz_txt);
            DrawTextW(
                hdc_back,
                wt.as_ptr(),
                -1,
                &mut tr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            if !old_f.is_null() {
                SelectObject(hdc_back, old_f);
            }
        }

        // 4. 选区完成且非翻译极速模式下绘制悬浮工具栏与子栏
        if ov.has_sel && !ov.dragging_sel && !ov.trans_mode && !ov.btns.is_empty() {
            let br_bar = CreateSolidBrush(rgb(30, 34, 42));
            FillRect(hdc_back, &ov.bar_rc, br_bar);
            DeleteObject(br_bar);
            let p_bd = CreatePen(PS_SOLID, 1, rgb(68, 76, 92));
            let op_b = SelectObject(hdc_back, p_bd);
            let ob_b = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
            crate::ui::win32_ui::Rectangle(
                hdc_back,
                ov.bar_rc.left,
                ov.bar_rc.top,
                ov.bar_rc.right,
                ov.bar_rc.bottom,
            );
            SelectObject(hdc_back, ob_b);
            SelectObject(hdc_back, op_b);
            DeleteObject(p_bd);

            ensure_gdiplus();
            let mut g_ic: *mut c_void = null_mut();
            if GdipCreateFromHDC(hdc_back, &mut g_ic) == GP_OK && !g_ic.is_null() {
                GdipSetSmoothingMode(g_ic, GP_SMOOTHING_ANTIALIAS);
            }

            let old_f = if !gdi.hf_btn.is_null() {
                SelectObject(hdc_back, gdi.hf_btn)
            } else {
                null_mut()
            };
            SetBkMode(hdc_back, TRANSPARENT);
            let active_id = tool_to_btn(ov.cur_tool);
            let mut hover_tip = "";
            let mut hover_rc = RECT::default();

            for b in &ov.btns {
                let hot = ov.hover_btn == b.id;
                let active = active_id != 0 && b.id == active_id;
                let dis = (b.id == BTN_UNDO && ov.annots.is_empty())
                    || (b.id == BTN_REDO && ov.redo_stack.is_empty());
                let b_col = if b.id == BTN_COPY {
                    if hot {
                        rgb(79, 145, 250)
                    } else {
                        rgb(59, 130, 246)
                    }
                } else if b.id == BTN_CANCEL && hot {
                    rgb(200, 62, 62)
                } else if active {
                    rgb(59, 130, 246)
                } else if hot && !dis {
                    rgb(64, 72, 88)
                } else {
                    rgb(42, 48, 58)
                };
                let br_b = CreateSolidBrush(b_col);
                let mut r = b.rect;
                FillRect(hdc_back, &r, br_b);
                DeleteObject(br_b);
                let t_col = if dis {
                    rgb(105, 114, 130)
                } else {
                    rgb(242, 246, 252)
                };
                if b.id <= BTN_REDO && !g_ic.is_null() {
                    let c_gp = argb(
                        crate::ui::win32_ui::get_r_value(t_col) as u8,
                        crate::ui::win32_ui::get_g_value(t_col) as u8,
                        crate::ui::win32_ui::get_b_value(t_col) as u8,
                        if dis { 100 } else { 245 },
                    );
                    draw_overlay_tool_icon(g_ic, b.id, r, c_gp);
                } else {
                    SetTextColor(hdc_back, t_col);
                    let wl = utf8_to_wide(b.label);
                    DrawTextW(
                        hdc_back,
                        wl.as_ptr(),
                        -1,
                        &mut r,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
                if hot && !b.tip.is_empty() {
                    hover_tip = b.tip;
                    hover_rc = r;
                }
            }

            // 二级子属性栏
            if ov.cur_tool != AnnotTool::None && ov.sub_bar_rc.right > ov.sub_bar_rc.left {
                let br_s = CreateSolidBrush(rgb(26, 30, 38));
                FillRect(hdc_back, &ov.sub_bar_rc, br_s);
                DeleteObject(br_s);
                if !g_ic.is_null() {
                    let diams = [5.0f32, 9.0, 13.0];
                    for (i, &d) in diams.iter().enumerate() {
                        let r = ov.size_rcs[i];
                        let act = ov.cur_size_idx == i;
                        let hot = ov.sub_hover == SUB_SIZE_0 + (i as i32);
                        if act || hot {
                            let mut bg_c: *mut c_void = null_mut();
                            let cc = if act {
                                argb(59, 130, 246, 90)
                            } else {
                                argb(255, 255, 255, 32)
                            };
                            if GdipCreateSolidFill(cc, &mut bg_c) == GP_OK && !bg_c.is_null() {
                                GdipFillEllipse(
                                    g_ic,
                                    bg_c,
                                    (r.left + 2) as f32,
                                    (r.top + 2) as f32,
                                    20.0,
                                    20.0,
                                );
                                GdipDeleteBrush(bg_c);
                            }
                        }
                        let cx = (r.left + r.right) as f32 * 0.5 - d * 0.5;
                        let cy = (r.top + r.bottom) as f32 * 0.5 - d * 0.5;
                        let mut dc: *mut c_void = null_mut();
                        let col = if act {
                            argb(96, 165, 250, 255)
                        } else {
                            argb(218, 226, 238, 255)
                        };
                        if GdipCreateSolidFill(col, &mut dc) == GP_OK && !dc.is_null() {
                            GdipFillEllipse(g_ic, dc, cx, cy, d, d);
                            GdipDeleteBrush(dc);
                        }
                    }
                }
                if matches!(ov.cur_tool, AnnotTool::Rect | AnnotTool::Ellipse) {
                    let mut fr = ov.fill_rc;
                    let fc = if ov.cur_filled {
                        rgb(59, 130, 246)
                    } else if ov.sub_hover == SUB_FILL {
                        rgb(64, 72, 88)
                    } else {
                        rgb(42, 48, 58)
                    };
                    let br_f = CreateSolidBrush(fc);
                    FillRect(hdc_back, &fr, br_f);
                    DeleteObject(br_f);
                    SetTextColor(hdc_back, rgb(240, 244, 250));
                    let wf_t = utf8_to_wide(if ov.cur_filled { "实心" } else { "空心" });
                    DrawTextW(
                        hdc_back,
                        wf_t.as_ptr(),
                        -1,
                        &mut fr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
                if !matches!(ov.cur_tool, AnnotTool::Mosaic | AnnotTool::Blur) {
                    for (i, &(r, g, b)) in ANNOT_COLORS.iter().enumerate() {
                        let rc = ov.color_rcs[i];
                        let br_sw = CreateSolidBrush(rgb(r, g, b));
                        FillRect(hdc_back, &rc, br_sw);
                        DeleteObject(br_sw);
                        if ov.cur_color_idx == i || ov.sub_hover == SUB_COLOR_BASE + (i as i32) {
                            let ring = if ov.cur_color_idx == i {
                                rgb(255, 255, 255)
                            } else {
                                rgb(147, 197, 253)
                            };
                            let rp = CreatePen(
                                PS_SOLID,
                                if ov.cur_color_idx == i { 2 } else { 1 },
                                ring,
                            );
                            let op_r = SelectObject(hdc_back, rp);
                            let ob_r = SelectObject(hdc_back, GetStockObject(NULL_BRUSH));
                            crate::ui::win32_ui::Rectangle(
                                hdc_back,
                                rc.left - 2,
                                rc.top - 2,
                                rc.right + 2,
                                rc.bottom + 2,
                            );
                            SelectObject(hdc_back, ob_r);
                            SelectObject(hdc_back, op_r);
                            DeleteObject(rp);
                        }
                    }
                } else {
                    let mut hrc = RECT {
                        left: ov.size_rcs[2].right + 10,
                        top: ov.sub_bar_rc.top,
                        right: ov.sub_bar_rc.right - 6,
                        bottom: ov.sub_bar_rc.bottom,
                    };
                    SetTextColor(hdc_back, rgb(158, 170, 190));
                    let wh = utf8_to_wide("笔刷粗细 (左选圆点)");
                    DrawTextW(
                        hdc_back,
                        wh.as_ptr(),
                        -1,
                        &mut hrc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            }

            if !hover_tip.is_empty() {
                let wt = utf8_to_wide(hover_tip);
                let mut cr = RECT::default();
                DrawTextW(
                    hdc_back,
                    wt.as_ptr(),
                    -1,
                    &mut cr,
                    DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
                );
                let tw = (cr.right - cr.left + 16).clamp(54, 340);
                let tip_mon = monitor_bounds_for_point(
                    &ov.mon_rects,
                    ov.vw,
                    ov.vh,
                    ((hover_rc.left + hover_rc.right) / 2).clamp(0, (ov.vw - 1).max(0)),
                    hover_rc.top.clamp(0, (ov.vh - 1).max(0)),
                );
                let tx = ((hover_rc.left + hover_rc.right - tw) / 2).clamp(
                    tip_mon.left + 4,
                    (tip_mon.right - tw - 4).max(tip_mon.left + 4),
                );
                let ty = if ov.bar_rc.top - tip_mon.top >= 26 {
                    ov.bar_rc.top - 24
                } else {
                    ov.bar_rc.bottom + 6
                };
                let mut tr = RECT {
                    left: tx,
                    top: ty,
                    right: tx + tw,
                    bottom: ty + 20,
                };
                let tb = CreateSolidBrush(rgb(20, 24, 32));
                FillRect(hdc_back, &tr, tb);
                DeleteObject(tb);
                SetTextColor(hdc_back, rgb(230, 238, 250));
                DrawTextW(
                    hdc_back,
                    wt.as_ptr(),
                    -1,
                    &mut tr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }

            if !g_ic.is_null() {
                GdipDeleteGraphics(g_ic);
            }
            if !old_f.is_null() {
                SelectObject(hdc_back, old_f);
            }
        }

        // 5. 未确定选区或正在调整选区大小时显示 12x 放大镜取色器
        if !ov.has_sel || ov.dragging_sel {
            draw_overlay_magnifier(hdc_back, gdi.hdc_work, ov, sel, gdi.hf_mag);
        }

        BitBlt(hdc, 0, 0, ov.vw, ov.vh, hdc_back, 0, 0, SRCCOPY);
    });
    EndPaint(hwnd, &ps);
}

pub(super) fn hit_test_handles(sel: RECT, x: i32, y: i32) -> i32 {
    let l = sel.left;
    let r = sel.right;
    let t = sel.top;
    let b = sel.bottom;

    const CORNER_TOL: i32 = 8;
    let border_tol = SNAP_DIST;

    // 1. 优先判定四个角点（10=TL, 12=TR, 14=BR, 16=BL）
    if (x - l).abs() <= CORNER_TOL && (y - t).abs() <= CORNER_TOL {
        return 10;
    }
    if (x - r).abs() <= CORNER_TOL && (y - t).abs() <= CORNER_TOL {
        return 12;
    }
    if (x - r).abs() <= CORNER_TOL && (y - b).abs() <= CORNER_TOL {
        return 14;
    }
    if (x - l).abs() <= CORNER_TOL && (y - b).abs() <= CORNER_TOL {
        return 16;
    }

    // 2. 判定四条边（11=T, 13=R, 15=B, 17=L，支持沿整个边界拖动调整尺寸）
    if (y - t).abs() <= border_tol && x >= l - border_tol && x <= r + border_tol {
        return 11;
    }
    if (y - b).abs() <= border_tol && x >= l - border_tol && x <= r + border_tol {
        return 15;
    }
    if (x - l).abs() <= border_tol && y >= t - border_tol && y <= b + border_tol {
        return 17;
    }
    if (x - r).abs() <= border_tol && y >= t - border_tol && y <= b + border_tol {
        return 13;
    }

    0
}

pub(super) unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_overlay(hwnd);
            0
        }
        WM_SETCURSOR => {
            let cur = SNIP_MGR.with(|m| {
                let ov = &m.borrow().overlay;
                let (x, y) = (ov.mouse_pt.x, ov.mouse_pt.y);
                if ov.has_sel && !ov.dragging_sel {
                    if ov.hover_btn != 0 || ov.sub_hover != 0 {
                        return IDC_ARROW;
                    }
                    let hm = hit_test_handles(ov.sel_rc, x, y);
                    match hm {
                        10 | 14 => IDC_SIZENWSE,
                        12 | 16 => IDC_SIZENESW,
                        11 | 15 => IDC_SIZENS,
                        13 | 17 => IDC_SIZEWE,
                        _ if pt_in_rect(ov.sel_rc, x, y) => {
                            if ov.cur_tool == AnnotTool::None {
                                IDC_ARROW
                            } else if ov.cur_tool == AnnotTool::Text {
                                IDC_IBEAM
                            } else {
                                IDC_CROSS
                            }
                        }
                        _ => IDC_CROSS,
                    }
                } else {
                    IDC_CROSS
                }
            });
            SetCursor(LoadCursorW(null_mut(), cur));
            1
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let need_repaint = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                let ov = &mut mgr.overlay;
                let prev_pt = ov.mouse_pt;
                ov.mouse_pt = POINT { x, y };

                if ov.dragging_sel {
                    let dx = x - ov.drag_start_pt.x;
                    let dy = y - ov.drag_start_pt.y;
                    match ov.drag_mode {
                        1 => {
                            ov.sel_rc = norm_rect(ov.drag_start_pt.x, ov.drag_start_pt.y, x, y);
                            ov.has_sel = true;
                        }
                        2 => {
                            let w = ov.drag_orig_rc.right - ov.drag_orig_rc.left;
                            let h = ov.drag_orig_rc.bottom - ov.drag_orig_rc.top;
                            let nx = (ov.drag_orig_rc.left + dx).clamp(0, (ov.vw - w).max(0));
                            let ny = (ov.drag_orig_rc.top + dy).clamp(0, (ov.vh - h).max(0));
                            ov.sel_rc = RECT {
                                left: nx,
                                top: ny,
                                right: nx + w,
                                bottom: ny + h,
                            };
                        }
                        10..=17 => {
                            let mut r = ov.drag_orig_rc;
                            if matches!(ov.drag_mode, 10 | 16 | 17) {
                                r.left += dx;
                            }
                            if matches!(ov.drag_mode, 12..=14) {
                                r.right += dx;
                            }
                            if matches!(ov.drag_mode, 10..=12) {
                                r.top += dy;
                            }
                            if matches!(ov.drag_mode, 14..=16) {
                                r.bottom += dy;
                            }
                            ov.sel_rc = norm_rect(r.left, r.top, r.right, r.bottom);
                        }
                        _ => {}
                    }
                    return true;
                }

                if ov.drawing_annot {
                    let sel = norm_rect(
                        ov.sel_rc.left,
                        ov.sel_rc.top,
                        ov.sel_rc.right,
                        ov.sel_rc.bottom,
                    );
                    struct StampSeg {
                        tool: AnnotTool,
                        width: i32,
                        p0: (i32, i32),
                        p1: (i32, i32),
                    }
                    let mut stamp_info: Option<StampSeg> = None;
                    let mut repaint = false;
                    if let Some(d) = ov.draft_annot.as_mut() {
                        match d.tool {
                            AnnotTool::Mosaic | AnnotTool::Blur => {
                                let cx = x.clamp(sel.left, (sel.right - 1).max(sel.left));
                                let cy = y.clamp(sel.top, (sel.bottom - 1).max(sel.top));
                                d.x2 = cx;
                                d.y2 = cy;
                                if let Some(&last) = d.pts.last() {
                                    let dx = cx - last.0;
                                    let dy = cy - last.1;
                                    if dx * dx + dy * dy >= 4 {
                                        d.pts.push((cx, cy));
                                        stamp_info = Some(StampSeg {
                                            tool: d.tool,
                                            width: d.width,
                                            p0: last,
                                            p1: (cx, cy),
                                        });
                                    }
                                } else {
                                    d.pts.push((cx, cy));
                                    stamp_info = Some(StampSeg {
                                        tool: d.tool,
                                        width: d.width,
                                        p0: (cx, cy),
                                        p1: (cx, cy),
                                    });
                                }
                                repaint = true;
                            }
                            AnnotTool::Pen | AnnotTool::Marker => {
                                d.x2 = x;
                                d.y2 = y;
                                let push_pt = d.pts.last().is_none_or(|&(lx, ly)| {
                                    let dx = x - lx;
                                    let dy = y - ly;
                                    dx * dx + dy * dy >= 4
                                });
                                if push_pt {
                                    d.pts.push((x, y));
                                    repaint = true;
                                }
                            }
                            _ => {
                                if d.x2 != x || d.y2 != y {
                                    d.x2 = x;
                                    d.y2 = y;
                                    repaint = true;
                                }
                            }
                        }
                    }
                    if let Some(seg) = stamp_info {
                        apply_brush_segment_to_work(ov, seg.tool, seg.width, seg.p0, seg.p1);
                    }
                    return repaint;
                }

                if !ov.has_sel {
                    let shift_down = (GetAsyncKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
                    update_overlay_hover_state(ov, x, y, shift_down);
                    prev_pt.x != x || prev_pt.y != y
                } else {
                    let prev_hover_btn = ov.hover_btn;
                    let prev_sub_hover = ov.sub_hover;
                    ov.hover_btn = 0;
                    for b in &ov.btns {
                        if pt_in_rect(b.rect, x, y) {
                            ov.hover_btn = b.id;
                            break;
                        }
                    }
                    ov.sub_hover = 0;
                    if ov.cur_tool != AnnotTool::None {
                        for (i, &r) in ov.size_rcs.iter().enumerate() {
                            if pt_in_rect(r, x, y) {
                                ov.sub_hover = SUB_SIZE_0 + (i as i32);
                            }
                        }
                        if matches!(ov.cur_tool, AnnotTool::Rect | AnnotTool::Ellipse)
                            && pt_in_rect(ov.fill_rc, x, y)
                        {
                            ov.sub_hover = SUB_FILL;
                        }
                        if !matches!(ov.cur_tool, AnnotTool::Mosaic | AnnotTool::Blur) {
                            for (i, &r) in ov.color_rcs.iter().enumerate() {
                                if pt_in_rect(r, x, y) {
                                    ov.sub_hover = SUB_COLOR_BASE + (i as i32);
                                }
                            }
                        }
                    }
                    let hover_changed =
                        ov.hover_btn != prev_hover_btn || ov.sub_hover != prev_sub_hover;
                    let brush_ring_move =
                        matches!(ov.cur_tool, AnnotTool::Mosaic | AnnotTool::Blur)
                            && (pt_in_rect(ov.sel_rc, prev_pt.x, prev_pt.y)
                                || pt_in_rect(ov.sel_rc, x, y));
                    hover_changed || brush_ring_move
                }
            });
            if need_repaint {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            take_and_commit_inline_text_edit();
            let mut need_text_edit = false;
            let clicked_id = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                let ov = &mut mgr.overlay;

                if ov.has_sel && !ov.trans_mode {
                    for b in &ov.btns {
                        if pt_in_rect(b.rect, x, y) {
                            return Some(b.id);
                        }
                    }
                    if ov.cur_tool != AnnotTool::None && pt_in_rect(ov.sub_bar_rc, x, y) {
                        for (i, &r) in ov.size_rcs.iter().enumerate() {
                            if pt_in_rect(r, x, y) {
                                ov.cur_size_idx = i;
                                return Some(-1);
                            }
                        }
                        if matches!(ov.cur_tool, AnnotTool::Rect | AnnotTool::Ellipse)
                            && pt_in_rect(ov.fill_rc, x, y)
                        {
                            ov.cur_filled = !ov.cur_filled;
                            return Some(-1);
                        }
                        if !matches!(ov.cur_tool, AnnotTool::Mosaic | AnnotTool::Blur) {
                            for (i, &r) in ov.color_rcs.iter().enumerate() {
                                if pt_in_rect(r, x, y) {
                                    ov.cur_color_idx = i;
                                    return Some(-1);
                                }
                            }
                        }
                        return Some(-1);
                    }
                }

                if !ov.has_sel {
                    ov.dragging_sel = true;
                    ov.drag_mode = 1;
                    ov.drag_start_pt = POINT { x, y };
                    ov.sel_rc = norm_rect(x, y, x, y);
                } else {
                    let hm = hit_test_handles(ov.sel_rc, x, y);
                    if hm != 0 {
                        ov.dragging_sel = true;
                        ov.drag_mode = hm;
                        ov.drag_start_pt = POINT { x, y };
                        ov.drag_orig_rc = ov.sel_rc;
                    } else if pt_in_rect(ov.sel_rc, x, y) {
                        if ov.cur_tool == AnnotTool::None {
                            // 选区内部：不可以拖动整个选框，拦截事件，不启动移动拖拽，也不触发重新新建选区
                        } else if ov.cur_tool == AnnotTool::Number {
                            let (r, g, b) = ANNOT_COLORS[ov.cur_color_idx];
                            let n = ov.next_num;
                            ov.next_num += 1;
                            let w = SIZE_WIDTHS[ov.cur_size_idx];
                            ov.annots.push(AnnotItem {
                                tool: AnnotTool::Number,
                                x1: x,
                                y1: y,
                                x2: x,
                                y2: y,
                                pts: Vec::new(),
                                r,
                                g,
                                b,
                                width: w,
                                filled: false,
                                num: n,
                                text: String::new(),
                            });
                            ov.redo_stack.clear();
                        } else if ov.cur_tool == AnnotTool::Text {
                            need_text_edit = true;
                        } else {
                            let (r, g, b) = ANNOT_COLORS[ov.cur_color_idx];
                            let w = SIZE_WIDTHS[ov.cur_size_idx];
                            let tool = ov.cur_tool;
                            ov.drawing_annot = true;
                            ov.draft_annot = Some(AnnotItem {
                                tool,
                                x1: x,
                                y1: y,
                                x2: x,
                                y2: y,
                                pts: vec![(x, y)],
                                r,
                                g,
                                b,
                                width: w,
                                filled: ov.cur_filled,
                                num: 0,
                                text: String::new(),
                            });
                            if matches!(tool, AnnotTool::Mosaic | AnnotTool::Blur) {
                                apply_brush_segment_to_work(ov, tool, w, (x, y), (x, y));
                            }
                        }
                    } else {
                        ov.dragging_sel = true;
                        ov.drag_mode = 1;
                        ov.drag_start_pt = POINT { x, y };
                        ov.sel_rc = norm_rect(x, y, x, y);
                        ov.cur_tool = AnnotTool::None;
                        ov.annots.clear();
                        ov.redo_stack.clear();
                        ov.filter_caches.clear();
                        rebuild_work_bits(ov);
                    }
                }
                None
            });

            if need_text_edit {
                let cls = utf8_to_wide("EDIT");
                let emp = utf8_to_wide("");
                let h_ed = CreateWindowExW(
                    0,
                    cls.as_ptr(),
                    emp.as_ptr(),
                    WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_WANTRETURN | ES_AUTOHSCROLL,
                    x,
                    y,
                    180,
                    28,
                    hwnd,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                SetWindowSubclass(h_ed, text_edit_subclass, 0x5445, 0);
                SetFocus(h_ed);
                SNIP_MGR.with(|m| {
                    let ov = &mut m.borrow_mut().overlay;
                    ov.hwnd_text_edit = h_ed;
                    ov.text_edit_pos = POINT { x, y };
                });
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }

            if let Some(bid) = clicked_id {
                match bid {
                    -1 => {}
                    BTN_RECT | BTN_ELLIPSE | BTN_LINE | BTN_ARROW | BTN_PEN | BTN_MARKER
                    | BTN_NUMBER | BTN_TEXT | BTN_MOSAIC | BTN_BLUR => {
                        let tool = match bid {
                            BTN_RECT => AnnotTool::Rect,
                            BTN_ELLIPSE => AnnotTool::Ellipse,
                            BTN_LINE => AnnotTool::Line,
                            BTN_ARROW => AnnotTool::Arrow,
                            BTN_PEN => AnnotTool::Pen,
                            BTN_MARKER => AnnotTool::Marker,
                            BTN_NUMBER => AnnotTool::Number,
                            BTN_TEXT => AnnotTool::Text,
                            BTN_MOSAIC => AnnotTool::Mosaic,
                            _ => AnnotTool::Blur,
                        };
                        SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            ov.cur_tool = if ov.cur_tool == tool {
                                AnnotTool::None
                            } else {
                                tool
                            };
                            layout_overlay_toolbar(ov);
                        });
                    }
                    BTN_UNDO => {
                        SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            if let Some(a) = ov.annots.pop() {
                                let is_pixel =
                                    matches!(a.tool, AnnotTool::Mosaic | AnnotTool::Blur);
                                ov.redo_stack.push(a);
                                if is_pixel {
                                    rebuild_work_bits(ov);
                                }
                            }
                        });
                    }
                    BTN_REDO => {
                        SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            if let Some(a) = ov.redo_stack.pop() {
                                let is_pixel =
                                    matches!(a.tool, AnnotTool::Mosaic | AnnotTool::Blur);
                                ov.annots.push(a);
                                if is_pixel {
                                    rebuild_work_bits(ov);
                                }
                            }
                        });
                    }
                    BTN_CANCEL => {
                        close_overlay();
                        return 0;
                    }
                    BTN_SAVE | BTN_PIN | BTN_TRANS | BTN_COPY => {
                        finish_selection_action(bid);
                        return 0;
                    }
                    _ => {}
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }

            SetCapture(hwnd);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let auto_trans = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                let ov = &mut mgr.overlay;
                if ov.dragging_sel {
                    let old_mode = ov.drag_mode;
                    ov.dragging_sel = false;
                    let w = ov.sel_rc.right - ov.sel_rc.left;
                    let h = ov.sel_rc.bottom - ov.sel_rc.top;
                    if (w < 6 || h < 6)
                        && ov.drag_mode == 1
                        && ov.hover_win_rc.right > ov.hover_win_rc.left
                    {
                        ov.sel_rc = ov.hover_win_rc;
                        ov.has_sel = true;
                    } else {
                        ov.has_sel = w >= 6 && h >= 6;
                    }
                    if ov.has_sel {
                        if ov.trans_mode {
                            return true;
                        }
                        layout_overlay_toolbar(ov);
                    }
                    if old_mode != 1 {
                        ov.filter_caches.clear();
                        if ov
                            .annots
                            .iter()
                            .any(|a| matches!(a.tool, AnnotTool::Mosaic | AnnotTool::Blur))
                        {
                            rebuild_work_bits(ov);
                        }
                    }
                } else if ov.drawing_annot {
                    ov.drawing_annot = false;
                    if let Some(d) = ov.draft_annot.take() {
                        let is_pixel = matches!(d.tool, AnnotTool::Mosaic | AnnotTool::Blur);
                        let valid = if is_pixel {
                            !d.pts.is_empty()
                        } else {
                            (d.x2 - d.x1).abs() > 2 || (d.y2 - d.y1).abs() > 2 || d.pts.len() > 2
                        };
                        if valid {
                            ov.annots.push(d);
                            ov.redo_stack.clear();
                        } else if is_pixel {
                            rebuild_work_bits(ov);
                        }
                    }
                }
                false
            });
            if auto_trans {
                finish_selection_action(BTN_TRANS);
                return 0;
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDBLCLK => {
            let ok = SNIP_MGR.with(|m| {
                let ov = &m.borrow().overlay;
                ov.has_sel && ov.cur_tool == AnnotTool::None
            });
            if ok {
                finish_selection_action(BTN_COPY);
            }
            0
        }
        WM_RBUTTONDOWN => 0,
        WM_RBUTTONUP => {
            take_and_commit_inline_text_edit();
            let act = SNIP_MGR.with(|m| {
                let ov = &mut m.borrow_mut().overlay;
                if ov.has_sel && ov.cur_tool != AnnotTool::None {
                    ov.cur_tool = AnnotTool::None;
                    layout_overlay_toolbar(ov);
                    1
                } else if ov.has_sel {
                    ov.has_sel = false;
                    ov.cur_tool = AnnotTool::None;
                    ov.annots.clear();
                    ov.redo_stack.clear();
                    ov.filter_caches.clear();
                    rebuild_work_bits(ov);
                    2
                } else {
                    0
                }
            });
            if act != 0 {
                InvalidateRect(hwnd, null(), 0);
            } else {
                close_overlay();
            }
            0
        }
        WM_KEYDOWN => {
            const VK_MENU_KEY: i32 = 0x12;
            const VK_SPACE_KEY: i32 = 0x20;
            const VK_LEFT_KEY: i32 = 0x25;
            const VK_UP_KEY: i32 = 0x26;
            const VK_RIGHT_KEY: i32 = 0x27;
            const VK_DOWN_KEY: i32 = 0x28;
            const VK_F3_KEY: i32 = 0x72;

            let vk = (wp & 0xFF) as i32;
            let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
            let shift = (GetAsyncKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
            let alt = (GetAsyncKeyState(VK_MENU_KEY) as u16 & 0x8000) != 0;
            let cur_mods = (if ctrl { 1 } else { 0 })
                | (if shift { 2 } else { 0 })
                | (if alt { 4 } else { 0 });

            if vk == VK_ESCAPE {
                // 逐层退出：结束文字输入 → 退出当前标注工具 → 关闭遮罩
                let ed = SNIP_MGR.with(|m| {
                    let ov = &mut m.borrow_mut().overlay;
                    let old = ov.hwnd_text_edit;
                    ov.hwnd_text_edit = null_mut();
                    old
                });
                if !ed.is_null() {
                    DestroyWindow(ed);
                    SetFocus(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let had_tool = SNIP_MGR.with(|m| {
                    let ov = &mut m.borrow_mut().overlay;
                    let had = ov.cur_tool != AnnotTool::None;
                    if had {
                        ov.cur_tool = AnnotTool::None;
                        layout_overlay_toolbar(ov);
                    }
                    had
                });
                if had_tool {
                    InvalidateRect(hwnd, null(), 0);
                } else {
                    close_overlay();
                }
                return 0;
            }
            if vk == 'C' as i32 && !ctrl && !alt {
                // 复制放大镜下当前像素十六进制颜色
                let hex_opt = SNIP_MGR.with(|m| {
                    let ov = &m.borrow().overlay;
                    let (mx, my) = (ov.mouse_pt.x, ov.mouse_pt.y);
                    if mx >= 0 && my >= 0 && mx < ov.vw && my < ov.vh {
                        let off = ((my as usize) * (ov.vw as usize) + (mx as usize)) * 4;
                        let (b, g, r) = (
                            ov.orig_bgra[off],
                            ov.orig_bgra[off + 1],
                            ov.orig_bgra[off + 2],
                        );
                        return Some(format!("#{r:02X}{g:02X}{b:02X}"));
                    }
                    None
                });
                if let Some(hex) = hex_opt {
                    if set_clipboard_text(&hex) {
                        notify_mgr_hint(&format!("（已复制颜色：{hex}）"));
                    } else {
                        notify_mgr_hint(COPY_FAILED);
                    }
                }
                close_overlay();
                return 0;
            }

            let (has_active_sel, has_drag_sel, pin_vk, pin_mods) = SNIP_MGR.with(|m| {
                let mgr = m.borrow();
                (
                    active_overlay_sel_rect(&mgr.overlay).is_some(),
                    mgr.overlay.has_sel,
                    mgr.cfg.pin_vk,
                    mgr.cfg.pin_mods,
                )
            });
            if !has_active_sel {
                return 0;
            }

            if (pin_vk != 0 && vk == pin_vk && cur_mods == pin_mods)
                || (vk == VK_F3_KEY && cur_mods == 0)
            {
                finish_selection_action(BTN_PIN);
                return 0;
            }
            if ctrl {
                if vk == 'A' as i32 {
                    // Snipaste 习惯：Ctrl+A = 选中整个屏幕
                    SNIP_MGR.with(|m| {
                        let ov = &mut m.borrow_mut().overlay;
                        ov.sel_rc = RECT {
                            left: 0,
                            top: 0,
                            right: ov.vw,
                            bottom: ov.vh,
                        };
                        ov.has_sel = true;
                        layout_overlay_toolbar(ov);
                    });
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if has_drag_sel {
                    let kt = hotkey_to_annot_tool(vk);
                    if kt != AnnotTool::None {
                        SNIP_MGR.with(|m| toggle_overlay_tool(&mut m.borrow_mut().overlay, kt));
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    if vk == 'Z' as i32 {
                        SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            let item = if shift {
                                ov.redo_stack.pop()
                            } else {
                                ov.annots.pop()
                            };
                            if let Some(a) = item {
                                let is_pixel =
                                    matches!(a.tool, AnnotTool::Mosaic | AnnotTool::Blur);
                                if shift {
                                    ov.annots.push(a);
                                } else {
                                    ov.redo_stack.push(a);
                                }
                                if is_pixel {
                                    rebuild_work_bits(ov);
                                }
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    if vk == 'Y' as i32 {
                        SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            if let Some(a) = ov.redo_stack.pop() {
                                let is_pixel =
                                    matches!(a.tool, AnnotTool::Mosaic | AnnotTool::Blur);
                                ov.annots.push(a);
                                if is_pixel {
                                    rebuild_work_bits(ov);
                                }
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                }
                if vk == 'C' as i32 {
                    finish_selection_action(BTN_COPY);
                    return 0;
                }
                if vk == 'S' as i32 {
                    finish_selection_action(BTN_SAVE);
                    return 0;
                }
            }

            if !ctrl && !alt {
                // 数字键直切标注工具（Snipaste 式：不用按修饰键）
                if has_drag_sel {
                    let kt = hotkey_to_annot_tool(vk);
                    if kt != AnnotTool::None {
                        SNIP_MGR.with(|m| toggle_overlay_tool(&mut m.borrow_mut().overlay, kt));
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                }
                match vk {
                    VK_RETURN | VK_SPACE_KEY => {
                        finish_selection_action(BTN_COPY);
                        return 0;
                    }
                    v if v == 'T' as i32 || v == 0x71 => {
                        // F2 为主键；T 保留一版兼容
                        finish_selection_action(BTN_TRANS);
                        return 0;
                    }
                    VK_LEFT_KEY | VK_RIGHT_KEY | VK_UP_KEY | VK_DOWN_KEY => {
                        // 方向键移动 1px，Shift 加速到 10px，Alt 改成调整选区边界
                        let step = if shift { 10 } else { 1 };
                        let resize = alt;
                        let moved = SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            if !ov.has_sel || ov.cur_tool != AnnotTool::None {
                                return false;
                            }
                            if resize {
                                match vk {
                                    VK_LEFT_KEY if ov.sel_rc.right - step > ov.sel_rc.left + 4 => {
                                        ov.sel_rc.left += step;
                                    }
                                    VK_RIGHT_KEY if ov.sel_rc.left + step < ov.sel_rc.right - 4 => {
                                        ov.sel_rc.right -= step;
                                    }
                                    VK_UP_KEY if ov.sel_rc.bottom - step > ov.sel_rc.top + 4 => {
                                        ov.sel_rc.top += step;
                                    }
                                    VK_DOWN_KEY if ov.sel_rc.top + step < ov.sel_rc.bottom - 4 => {
                                        ov.sel_rc.bottom -= step;
                                    }
                                    _ => return false,
                                }
                            } else {
                                match vk {
                                    VK_LEFT_KEY if ov.sel_rc.left - step >= 0 => {
                                        ov.sel_rc.left -= step;
                                        ov.sel_rc.right -= step;
                                    }
                                    VK_RIGHT_KEY if ov.sel_rc.right + step <= ov.vw => {
                                        ov.sel_rc.left += step;
                                        ov.sel_rc.right += step;
                                    }
                                    VK_UP_KEY if ov.sel_rc.top - step >= 0 => {
                                        ov.sel_rc.top -= step;
                                        ov.sel_rc.bottom -= step;
                                    }
                                    VK_DOWN_KEY if ov.sel_rc.bottom + step <= ov.vh => {
                                        ov.sel_rc.top += step;
                                        ov.sel_rc.bottom += step;
                                    }
                                    _ => return false,
                                }
                            }
                            layout_overlay_toolbar(ov);
                            true
                        });
                        if moved {
                            InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                    0x09 => {
                        let changed = SNIP_MGR.with(|m| {
                            let ov = &mut m.borrow_mut().overlay;
                            step_overlay_hover_level(ov, 0, true)
                        });
                        if changed {
                            InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                    _ => {}
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let notches = wheel_delta(wp) / 120;
            if notches != 0 {
                let changed = SNIP_MGR.with(|m| {
                    let ov = &mut m.borrow_mut().overlay;
                    step_overlay_hover_level(ov, notches as isize, false)
                });
                if changed {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_DPICHANGED => 0,
        WM_GETMINMAXINFO => {
            if lp != 0 {
                let (vw, vh) = SNIP_MGR.with(|m| {
                    m.try_borrow()
                        .map(|mgr| (mgr.overlay.vw, mgr.overlay.vh))
                        .unwrap_or((0, 0))
                });
                if vw > 0 && vh > 0 {
                    let mmi = &mut *(lp as *mut MINMAXINFO);
                    if mmi.ptMaxSize.x < vw {
                        mmi.ptMaxSize.x = vw;
                    }
                    if mmi.ptMaxSize.y < vh {
                        mmi.ptMaxSize.y = vh;
                    }
                    if mmi.ptMaxTrackSize.x < vw {
                        mmi.ptMaxTrackSize.x = vw;
                    }
                    if mmi.ptMaxTrackSize.y < vh {
                        mmi.ptMaxTrackSize.y = vh;
                    }
                }
            }
            0
        }
        WM_CAPTURECHANGED => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
