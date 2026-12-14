use super::*;

// ---- OCR 结果浮窗 ----

const RES_BTN_NAMES: [&str; 7] = [
    "原图",
    "复制译文",
    "复制原文",
    "复制图片",
    "保存PNG",
    "贴图",
    "重截",
];

pub fn open_result_window(
    w: i32,
    h: i32,
    bgra_zh: Vec<u8>,
    bgra_orig: Vec<u8>,
    zh_text: String,
    en_text: String,
) {
    unsafe { ensure_snip_classes() };
    // 译图为空时表示「刚截出来、还没翻译」：先把原图摆出来
    let has_zh = !bgra_zh.is_empty();
    let old_hwnd = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let oh = mgr.result.hwnd;
        mgr.result = ResultWinState {
            hwnd: null_mut(),
            img_w: w,
            img_h: h,
            bgra_zh: Arc::new(bgra_zh),
            bgra_orig: Arc::new(bgra_orig),
            show_orig: !has_zh,
            zh_text,
            en_text,
            lines: Vec::new(),
            blocks: Vec::new(),
            translating: false,
            sel: TextSel::default(),
            zoom: 1.0,
            hover_btn: -1,
            btn_rcs: [RECT::default(); 7],
            dragging: false,
            drag_off: POINT::default(),
        };
        oh
    });
    if !old_hwnd.is_null() {
        unsafe { DestroyWindow(old_hwnd) };
    }
    crate::ui::snip_toast::hide_all();

    let mut cur = POINT::default();
    unsafe { GetCursorPos(&mut cur) };
    let wa = work_area_from_point(cur);
    // 优先 1:1 显示（和贴图窗观感一致），放不下才等比缩小；最小宽受底部按钮栏约束
    let avail_w = ((wa.right - wa.left) - 80).max(360);
    let avail_h = ((wa.bottom - wa.top) - 120).max(200);
    let zoom = if w > 0 && h > 0 {
        (1.0f64)
            .min(avail_w as f64 / (w as f64 + 16.0))
            .min(avail_h as f64 / (h as f64 + 52.0))
            .clamp(0.2, 1.0)
    } else {
        1.0
    };
    SNIP_MGR.with(|m| m.borrow_mut().result.zoom = zoom);
    let win_w = (((w as f64) * zoom) as i32 + 16).clamp(480, 1400);
    let win_h = (((h as f64) * zoom) as i32 + 52).clamp(180, 960);
    let x = wa.left + ((wa.right - wa.left) - win_w).max(0) / 2;
    let y = wa.top + ((wa.bottom - wa.top) - win_h).max(0) / 2;

    unsafe {
        let h_inst = GetModuleHandleW(null());
        let cls = utf8_to_wide(RESULT_CLASS_NAME);
        let wt = utf8_to_wide("截屏翻译结果 - 快译NG");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            wt.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        crate::ui::win32_ui::apply_dwm_window_style(hwnd, true, true);
        SNIP_MGR.with(|m| {
            let mut mgr = m.borrow_mut();
            mgr.result.hwnd = hwnd;
            layout_result_btns(&mut mgr.result, win_w, win_h);
        });
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(hwnd);
    }
}

fn layout_result_btns(res: &mut ResultWinState, win_w: i32, win_h: i32) {
    let by = win_h - 36;
    let mut x = 10;
    let gap = 6;
    let _ = win_w;
    for (i, rc) in res.btn_rcs.iter_mut().enumerate() {
        let bw = if RES_BTN_NAMES[i].chars().count() <= 2 {
            48
        } else {
            70
        };
        *rc = RECT {
            left: x,
            top: by,
            right: x + bw,
            bottom: by + 26,
        };
        x += bw + gap;
    }
}

pub(super) unsafe fn paint_result_window(hwnd: HWND) {
    let paint = crate::ui::paint::Paint::begin(hwnd);
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }
    let res = SNIP_MGR.with(|m| m.borrow().result.clone());

    let Some(buffer) = paint.buffer(w, h) else {
        return;
    };
    let hdc_buf = buffer.dc();

    let bg = CreateSolidBrush(rgb(24, 27, 34));
    FillRect(hdc_buf, &rc, bg);
    DeleteObject(bg);

    // 译图还没回来（或用户切到原图）时一律画原图，避免空白窗
    let active_bgra = if res.show_orig || res.bgra_zh.is_empty() {
        &res.bgra_orig
    } else {
        &res.bgra_zh
    };
    if res.img_w > 0 && res.img_h > 0 && !active_bgra.is_empty() {
        let dw = ((res.img_w as f64) * res.zoom).round() as i32;
        let dh = ((res.img_h as f64) * res.zoom).round() as i32;
        let dx = ((w - dw) / 2).max(8);
        let dy = ((h - 46 - dh) / 2).max(8);
        draw_frame(
            hdc_buf,
            active_bgra,
            (res.img_w, res.img_h),
            (dx, dy, dw, dh),
        );
    }

    // 选中态：行高亮 + 拖框（坐标都在客户区，直接画）
    if res.sel.mode && !res.lines.is_empty() {
        let mut mpt = POINT::default();
        GetCursorPos(&mut mpt);
        ScreenToClient(hwnd, &mut mpt);
        let (hx, hy) = result_img_pt(&res, w, h, mpt.x, mpt.y);
        let hover = hit_ocr_line(&res.lines, hx, hy);
        if hover >= 0 {
            if let Some(l) = res.lines.get(hover as usize) {
                let lr = result_win_rc(
                    &res,
                    w,
                    h,
                    &RECT {
                        left: l.x.floor() as i32,
                        top: l.y.floor() as i32,
                        right: (l.x + l.w).ceil() as i32,
                        bottom: (l.y + l.h).ceil() as i32,
                    },
                );
                let light = CreateSolidBrush(rgb(46, 74, 122));
                FillRect(hdc_buf, &lr, light);
                DeleteObject(light);
                let pen_h = CreatePen(PS_SOLID, 1, rgb(59, 130, 246));
                let op_h = SelectObject(hdc_buf, pen_h);
                let ob_h = SelectObject(hdc_buf, GetStockObject(NULL_BRUSH));
                crate::ui::win32_ui::Rectangle(hdc_buf, lr.left, lr.top, lr.right, lr.bottom);
                SelectObject(hdc_buf, ob_h);
                SelectObject(hdc_buf, op_h);
                DeleteObject(pen_h);
            }
        }
    }
    if res.sel.mode && (res.sel.dragging || res.sel.has_rect) {
        let sr = if res.sel.dragging {
            RECT {
                left: res.sel.from.x.min(res.sel.to.x),
                top: res.sel.from.y.min(res.sel.to.y),
                right: res.sel.from.x.max(res.sel.to.x),
                bottom: res.sel.from.y.max(res.sel.to.y),
            }
        } else {
            res.sel.rect
        };
        if sr.right > sr.left && sr.bottom > sr.top {
            let pen_s = CreatePen(PS_DASH, 1, rgb(59, 130, 246));
            let op_s = SelectObject(hdc_buf, pen_s);
            let ob_s = SelectObject(hdc_buf, GetStockObject(NULL_BRUSH));
            crate::ui::win32_ui::Rectangle(hdc_buf, sr.left, sr.top, sr.right, sr.bottom);
            SelectObject(hdc_buf, ob_s);
            SelectObject(hdc_buf, op_s);
            DeleteObject(pen_s);
        }
    }

    // 底部按钮栏
    let wf = utf8_to_wide("Microsoft YaHei UI");
    let hf = CreateFontW(
        -12,
        0,
        0,
        0,
        FW_MEDIUM,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        0,
        0,
        CLEARTYPE_QUALITY,
        0,
        wf.as_ptr(),
    );
    let old_f = SelectObject(hdc_buf, hf);
    SetBkMode(hdc_buf, TRANSPARENT);
    SetTextColor(hdc_buf, rgb(240, 244, 250));
    let has_zh = !res.bgra_zh.is_empty();
    for (i, mut brc) in res.btn_rcs.into_iter().enumerate() {
        let hot = res.hover_btn == i as i32;
        // 1=复制译文 2=复制原文：没有译文时置灰且不可点
        let disabled = !has_zh && (i == 1 || i == 2);
        let col = if i == 0 && (res.show_orig || !has_zh) {
            rgb(59, 130, 246)
        } else if disabled {
            rgb(32, 37, 45)
        } else if hot {
            rgb(64, 72, 88)
        } else {
            rgb(42, 48, 58)
        };
        let br = CreateSolidBrush(col);
        FillRect(hdc_buf, &brc, br);
        DeleteObject(br);
        let lbl = if i == 0 && res.show_orig {
            "译图"
        } else {
            RES_BTN_NAMES[i]
        };
        if disabled {
            SetTextColor(hdc_buf, rgb(110, 120, 136));
        } else {
            SetTextColor(hdc_buf, rgb(240, 244, 250));
        }
        let wl = utf8_to_wide(lbl);
        DrawTextW(
            hdc_buf,
            wl.as_ptr(),
            -1,
            &mut brc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    SetTextColor(hdc_buf, rgb(240, 244, 250));

    let z_txt = if res.sel.mode {
        "选字模式：拖选文字复制 · 单击复制图片 · Esc 退出".to_string()
    } else if res.translating {
        "识别中…".to_string()
    } else if !has_zh {
        format!(
            "{}% (F2 翻译 | 空格对比 | Esc关闭)",
            (res.zoom * 100.0).round() as i32
        )
    } else {
        format!(
            "{}% (F2 译文/原图 | 空格对比 | Esc关闭)",
            (res.zoom * 100.0).round() as i32
        )
    };
    let mut zrc = RECT {
        left: res.btn_rcs[6].right + 10,
        top: h - 36,
        right: w - 10,
        bottom: h - 10,
    };
    SetTextColor(hdc_buf, rgb(148, 163, 184));
    let wz = utf8_to_wide(&z_txt);
    DrawTextW(
        hdc_buf,
        wz.as_ptr(),
        -1,
        &mut zrc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    SelectObject(hdc_buf, old_f);
    DeleteObject(hf);

    let (bd_col, bd_w) = if res.sel.mode {
        (rgb(59, 130, 246), 2)
    } else {
        (rgb(64, 72, 88), 1)
    };
    let pen_bd = CreatePen(PS_SOLID, bd_w, bd_col);
    let op = SelectObject(hdc_buf, pen_bd);
    let ob = SelectObject(hdc_buf, GetStockObject(NULL_BRUSH));
    crate::ui::win32_ui::Rectangle(hdc_buf, 0, 0, w, h);
    SelectObject(hdc_buf, ob);
    SelectObject(hdc_buf, op);
    DeleteObject(pen_bd);

    buffer.present();
}

/// 结果窗「当前显示」的图片数据（原图/译图）
pub(super) fn result_active_bgra(res: &ResultWinState) -> Frame {
    if res.show_orig || res.bgra_zh.is_empty() {
        res.bgra_orig.clone()
    } else {
        res.bgra_zh.clone()
    }
}

/// F2：没有译文就发起翻译，有译文就原图↔译图切换
fn result_f2(hwnd: HWND) {
    let job = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let r = &mut mgr.result;
        if r.translating {
            return None;
        }
        if !r.bgra_zh.is_empty() {
            r.show_orig = !r.show_orig;
            return None;
        }
        Some((r.img_w, r.img_h, r.bgra_orig.clone(), mgr.cfg.clone()))
    });
    if let Some((w, h, orig, cfg)) = job {
        start_result_translate(hwnd, w, h, orig, cfg);
    } else {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

/// Enter / Ctrl+C：有译文给译文，否则复制图片
fn result_copy(hwnd: HWND) {
    let (has_zh, show_orig, zh, w, h, bgra) = SNIP_MGR.with(|m| {
        let r = m.borrow().result.clone();
        (
            r.bgra_zh.is_empty(),
            r.show_orig,
            r.zh_text.clone(),
            r.img_w,
            r.img_h,
            result_active_bgra(&r),
        )
    });
    if !has_zh && !show_orig && !zh.is_empty() {
        set_clipboard_text(&zh);
        let suffix = auto_save_copied_text(&zh);
        show_toast(hwnd, &format!("已复制译文{suffix}"), Tone::Info);
        return;
    }
    if set_clipboard_bgra(&bgra, w, h) {
        let suffix = auto_save_copied_image(&bgra, w, h);
        let tag = if show_orig {
            "已复制原图"
        } else {
            "已复制图片"
        };
        show_toast(hwnd, &format!("{tag}{suffix}"), Tone::Info);
    }
}

/// Ctrl+S：另存 PNG
fn result_save_png(hwnd: HWND) {
    let (w, h, bgra, sd) = SNIP_MGR.with(|m| {
        let mgr = m.borrow();
        (
            mgr.result.img_w,
            mgr.result.img_h,
            result_active_bgra(&mgr.result),
            mgr.cfg.save_dir.clone(),
        )
    });
    if let Some(p) = save_file_dialog_png(hwnd, &sd, "KuaiYiNG_Trans.png") {
        if save_bgra_as_png(&p, &bgra, w, h) {
            show_toast(hwnd, "截图已保存", Tone::Info);
        } else {
            show_toast(hwnd, "保存失败", Tone::Error);
        }
    }
}

/// F3：把当前显示贴到屏幕
fn result_pin(hwnd: HWND) {
    let _ = hwnd;
    let (w, h, bgra, zh, en) = SNIP_MGR.with(|m| {
        let mgr = m.borrow();
        (
            mgr.result.img_w,
            mgr.result.img_h,
            result_active_bgra(&mgr.result),
            mgr.result.zh_text.clone(),
            mgr.result.en_text.clone(),
        )
    });
    pin::create_shared_pin(None, w, h, bgra, zh, en);
}

pub(super) unsafe extern "system" fn result_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_result_window(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let sel_drag = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                if mgr.result.sel.dragging {
                    mgr.result.sel.to = POINT { x, y };
                    return true;
                }
                false
            });
            if sel_drag {
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            let dragging = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                if mgr.result.dragging {
                    return Some(mgr.result.drag_off);
                }
                let mut nh = -1i32;
                for (i, r) in mgr.result.btn_rcs.iter().enumerate() {
                    if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                        nh = i as i32;
                        break;
                    }
                }
                if nh != mgr.result.hover_btn {
                    mgr.result.hover_btn = nh;
                    InvalidateRect(hwnd, null(), 0);
                }
                None
            });
            if let Some(off) = dragging {
                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    cur.x - off.x,
                    cur.y - off.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            if (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0 {
                result_toggle_sel(hwnd);
                return 0;
            }
            let in_sel = SNIP_MGR.with(|m| m.borrow().result.sel.mode);
            // 选中态下点底部按钮仍按按钮处理，不抢成划字
            let on_btn = SNIP_MGR.with(|m| {
                m.borrow()
                    .result
                    .btn_rcs
                    .iter()
                    .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            });
            if in_sel && !on_btn {
                let inside_img = SNIP_MGR.with(|m| {
                    let mgr = m.borrow();
                    let mut rc = RECT::default();
                    GetClientRect(hwnd, &mut rc);
                    let (dx, dy) = result_img_origin(&mgr.result, rc.right, rc.bottom);
                    let dw = ((mgr.result.img_w as f64) * mgr.result.zoom).round() as i32;
                    let dh = ((mgr.result.img_h as f64) * mgr.result.zoom).round() as i32;
                    x >= dx && x < dx + dw && y >= dy && y < dy + dh
                });
                if inside_img {
                    SNIP_MGR.with(|m| {
                        let mut mgr = m.borrow_mut();
                        let r = &mut mgr.result;
                        r.sel.dragging = true;
                        r.sel.has_rect = false;
                        r.sel.text.clear();
                        r.sel.from = POINT { x, y };
                        r.sel.to = POINT { x, y };
                    });
                    SetCapture(hwnd);
                } else {
                    // 图外点一下：等同"没划到字"，复制整图
                    SNIP_MGR.with(|m| {
                        let mut mgr = m.borrow_mut();
                        let r = &mut mgr.result;
                        r.sel.dragging = true;
                        r.sel.from = POINT { x, y };
                        r.sel.to = POINT { x, y };
                    });
                    result_finish_selection(hwnd);
                }
                return 0;
            }
            let clicked = SNIP_MGR.with(|m| {
                let mgr = m.borrow();
                for (i, r) in mgr.result.btn_rcs.iter().enumerate() {
                    if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                        return Some(i);
                    }
                }
                None
            });
            if let Some(idx) = clicked {
                let no_zh = SNIP_MGR.with(|m| m.borrow().result.bgra_zh.is_empty());
                if no_zh && (idx == 1 || idx == 2) {
                    return 0;
                }
                match idx {
                    0 => {
                        SNIP_MGR.with(|m| {
                            m.borrow_mut().result.show_orig = !m.borrow().result.show_orig
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    1 => {
                        let t = SNIP_MGR.with(|m| m.borrow().result.zh_text.clone());
                        set_clipboard_text(&t);
                        if !t.is_empty() {
                            let suffix = auto_save_copied_text(&t);
                            notify_mgr_hint(&format!("（已复制译文{suffix}）"));
                        }
                    }
                    2 => {
                        let t = SNIP_MGR.with(|m| m.borrow().result.en_text.clone());
                        set_clipboard_text(&t);
                        if !t.is_empty() {
                            let suffix = auto_save_copied_text(&t);
                            notify_mgr_hint(&format!("（已复制原文{suffix}）"));
                        }
                    }
                    3 => {
                        let (w, h, bg) = SNIP_MGR.with(|m| {
                            let r = &m.borrow().result;
                            let b = if r.show_orig {
                                r.bgra_orig.clone()
                            } else {
                                r.bgra_zh.clone()
                            };
                            (r.img_w, r.img_h, b)
                        });
                        if set_clipboard_bgra(&bg, w, h) {
                            let suffix = auto_save_copied_image(&bg, w, h);
                            notify_mgr_hint(&format!("（已复制图片{suffix}）"));
                        }
                    }
                    4 => {
                        let (w, h, bg, sd) = SNIP_MGR.with(|m| {
                            let mgr = m.borrow();
                            let b = if mgr.result.show_orig {
                                mgr.result.bgra_orig.clone()
                            } else {
                                mgr.result.bgra_zh.clone()
                            };
                            (
                                mgr.result.img_w,
                                mgr.result.img_h,
                                b,
                                mgr.cfg.save_dir.clone(),
                            )
                        });
                        if let Some(p) = save_file_dialog_png(hwnd, &sd, "KuaiYiNG_Trans.png") {
                            if save_bgra_as_png(&p, &bg, w, h) {
                                notify_mgr_hint("（截图已保存）");
                            } else {
                                notify_mgr_hint("（截图保存失败）");
                            }
                        }
                    }
                    5 => {
                        let (w, h, bo, zh, en) = SNIP_MGR.with(|m| {
                            let r = &m.borrow().result;
                            (
                                r.img_w,
                                r.img_h,
                                r.bgra_zh.clone(),
                                r.zh_text.clone(),
                                r.en_text.clone(),
                            )
                        });
                        pin::create_shared_pin(None, w, h, bo, zh, en);
                    }
                    6 if capture_allowed() => {
                        DestroyWindow(hwnd);
                        start_snip_translate();
                    }
                    _ => {}
                }
                return 0;
            }
            let mut wr = RECT::default();
            GetWindowRect(hwnd, &mut wr);
            let mut cur = POINT::default();
            GetCursorPos(&mut cur);
            SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                mgr.result.dragging = true;
                mgr.result.drag_off = POINT {
                    x: cur.x - wr.left,
                    y: cur.y - wr.top,
                };
            });
            SetCapture(hwnd);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let in_sel_drag = SNIP_MGR.with(|m| m.borrow().result.sel.dragging);
            if in_sel_drag {
                result_finish_selection(hwnd);
                return 0;
            }
            SNIP_MGR.with(|m| m.borrow_mut().result.dragging = false);
            0
        }
        WM_LBUTTONDBLCLK => {
            let in_sel = SNIP_MGR.with(|m| m.borrow().result.sel.mode);
            if in_sel {
                let (x, y) = lparam_xy(lp);
                SNIP_MGR.with(|m| {
                    let mut mgr = m.borrow_mut();
                    let r = &mut mgr.result;
                    r.sel.dragging = true;
                    r.sel.from = POINT { x, y };
                    r.sel.to = POINT { x, y };
                });
                result_finish_selection(hwnd);
                return 0;
            }
            // 普通态双击 = 关闭（Snipaste 习惯），但点在按钮上不算
            let (x, y) = lparam_xy(lp);
            let on_btn = SNIP_MGR.with(|m| {
                m.borrow()
                    .result
                    .btn_rcs
                    .iter()
                    .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            });
            if !on_btn {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let notches = wheel_delta(wp) / 120;
            if notches != 0 {
                let (nw, nh) = SNIP_MGR.with(|m| {
                    let mut mgr = m.borrow_mut();
                    let factor = if notches > 0 { 1.1 } else { 0.9 };
                    mgr.result.zoom = (mgr.result.zoom * factor).clamp(0.25, 4.0);
                    let w = (((mgr.result.img_w as f64) * mgr.result.zoom).round() as i32 + 16)
                        .clamp(480, 1400);
                    let h = (((mgr.result.img_h as f64) * mgr.result.zoom).round() as i32 + 52)
                        .clamp(180, 960);
                    layout_result_btns(&mut mgr.result, w, h);
                    (w, h)
                });
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    nw,
                    nh,
                    SWP_NOMOVE | SWP_NOACTIVATE,
                );
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            const VK_F2_KEY: i32 = 0x71;
            const VK_F3_KEY: i32 = 0x72;
            let vk = (wp & 0xFF) as i32;
            let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
            let no_zh = SNIP_MGR.with(|m| m.borrow().result.bgra_zh.is_empty());
            match vk {
                VK_ESCAPE => {
                    let in_sel = SNIP_MGR.with(|m| m.borrow().result.sel.mode);
                    if in_sel {
                        SNIP_MGR.with(|m| {
                            let mut mgr = m.borrow_mut();
                            let r = &mut mgr.result;
                            r.sel.mode = false;
                            r.sel.has_rect = false;
                            r.sel.text.clear();
                        });
                        InvalidateRect(hwnd, null(), 0);
                    } else {
                        DestroyWindow(hwnd);
                    }
                }
                VK_F2_KEY => {
                    if !result_translate_selection(hwnd) {
                        result_f2(hwnd);
                    }
                }
                VK_F3_KEY => result_pin(hwnd),
                0x43 if ctrl => result_copy(hwnd),
                0x53 if ctrl => result_save_png(hwnd),
                VK_RETURN => result_copy(hwnd),
                0x20 if !no_zh => {
                    SNIP_MGR.with(|m| {
                        let mut mgr = m.borrow_mut();
                        mgr.result.show_orig = !mgr.result.show_orig;
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                _ => {}
            }
            0
        }
        WM_SETCURSOR => {
            let in_sel = SNIP_MGR.with(|m| m.borrow().result.sel.mode);
            if in_sel {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE | WM_DESTROY => {
            runtime::cancel_window(hwnd as usize);
            crate::ui::snip_toast::hide_all();
            SNIP_MGR.with(|m| m.borrow_mut().result.hwnd = null_mut());
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
