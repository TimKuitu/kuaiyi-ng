use super::*;

// ---- 屏幕多贴图浮窗 ----

pub fn create_pin_from_clipboard() {
    // 截屏遮罩层开启时，按 F3/贴图热键直接将当前选区（或悬停窗口）贴图，绝不回退剪贴板或上次贴图
    let (overlay_active, has_sel) = SNIP_MGR.with(|m| {
        let ov = &m.borrow().overlay;
        (ov.active, active_overlay_sel_rect(ov).is_some())
    });
    if overlay_active {
        if has_sel {
            finish_selection_action(BTN_PIN);
        } else {
            close_overlay();
        }
        return;
    }

    if let Some((w, h, bgra)) = get_clipboard_bgra() {
        create_pin_window_bgra(w, h, bgra, String::new(), String::new());
        return;
    }
    if let Some(txt) = get_clipboard_text() {
        let trimmed = txt.trim();
        if !trimmed.is_empty() {
            let (w, h, bgra) = render_text_card_bgra(trimmed);
            create_pin_window_bgra(w, h, bgra, String::new(), trimmed.to_string());
            return;
        }
    }
    let last = SNIP_MGR.with(|m| {
        let mgr = m.borrow();
        if mgr.last_cap_w > 0 && mgr.last_cap_h > 0 && !mgr.last_cap_bgra.is_empty() {
            Some((mgr.last_cap_w, mgr.last_cap_h, mgr.last_cap_bgra.clone()))
        } else {
            None
        }
    });
    if let Some((w, h, bgra)) = last {
        create_shared_pin(None, w, h, bgra, String::new(), String::new());
    }
}

pub fn create_pin_window_bgra(w: i32, h: i32, bgra: Vec<u8>, zh_text: String, en_text: String) {
    create_pin_window_bgra_at(None, w, h, bgra, zh_text, en_text);
}

pub fn create_pin_window_bgra_at(
    pos: Option<(i32, i32)>,
    w: i32,
    h: i32,
    bgra: Vec<u8>,
    zh_text: String,
    en_text: String,
) {
    create_shared_pin(pos, w, h, Arc::new(bgra), zh_text, en_text);
}

pub(super) fn create_shared_pin(
    pos: Option<(i32, i32)>,
    w: i32,
    h: i32,
    bgra: Frame,
    zh_text: String,
    en_text: String,
) -> HWND {
    if !valid_frame(w, h, bgra.len()) {
        return null_mut();
    }
    unsafe { ensure_snip_classes() };
    let mut cur = POINT::default();
    unsafe { GetCursorPos(&mut cur) };
    let ref_pt = pos.map(|(px, py)| POINT { x: px, y: py }).unwrap_or(cur);
    let wa = crate::ui::win32_ui::work_area_from_point(ref_pt);
    let init_w = w.min((wa.right - wa.left) - 40).max(40);
    let init_h = h.min((wa.bottom - wa.top) - 40).max(40);
    let zoom = ((init_w as f64) / (w as f64))
        .min((init_h as f64) / (h as f64))
        .clamp(0.15, 1.0);
    let draw_w = ((w as f64) * zoom).round() as i32;
    let draw_h = ((h as f64) * zoom).round() as i32;
    let (x, y) = if let Some((px, py)) = pos {
        (
            px.clamp(wa.left, (wa.right - draw_w).max(wa.left)),
            py.clamp(wa.top, (wa.bottom - draw_h).max(wa.top)),
        )
    } else {
        (
            (cur.x - draw_w / 2).clamp(wa.left, (wa.right - draw_w).max(wa.left)),
            (cur.y - draw_h / 2).clamp(wa.top, (wa.bottom - draw_h).max(wa.top)),
        )
    };

    unsafe {
        let h_inst = GetModuleHandleW(null());
        let cls = utf8_to_wide(PIN_CLASS_NAME);
        let wt = utf8_to_wide("快译NG 贴图");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls.as_ptr(),
            wt.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            draw_w,
            draw_h,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if hwnd.is_null() {
            return null_mut();
        }
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        SNIP_MGR.with(|m| {
            m.borrow_mut().pins.push(PinEntry {
                hwnd,
                img_w: w,
                img_h: h,
                bgra_orig: bgra,
                bgra_zh: Frame::default(),
                show_zh: false,
                translating: false,
                zh_text,
                en_text,
                lines: Vec::new(),
                blocks: Vec::new(),
                sel: TextSel::default(),
                zoom,
                alpha: 255,
                hover_trans: false,
                dragging: false,
                drag_off: POINT::default(),
            });
        });
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(hwnd);
        hwnd
    }
}

struct PinDonePayload {
    res: SnipResult,
}

pub(super) fn start_pin_translate(pin_hwnd: HWND) {
    let params = SNIP_MGR.with(|m| {
        let mut mgr = m.borrow_mut();
        let cfg = mgr.cfg.clone();
        if let Some(p) = mgr.pins.iter_mut().find(|x| x.hwnd == pin_hwnd) {
            if !p.bgra_zh.is_empty() {
                p.show_zh = !p.show_zh;
                return Ok(None);
            }
            if p.translating {
                return Err(());
            }
            p.translating = true;
            return Ok(Some((p.img_w, p.img_h, p.bgra_orig.clone(), cfg)));
        }
        Err(())
    });

    unsafe { InvalidateRect(pin_hwnd, null(), 0) };
    let Ok(Some((w, h, bgra, cfg))) = params else {
        return;
    };
    // 贴图上给出明确反馈：否则 OCR 那 1~3 秒里用户会以为"只截了个图"
    show_toast(pin_hwnd, "截图翻译中…", Tone::Info);
    let hwnd_main = cfg.hwnd_main;
    let pin_raw = pin_hwnd as usize;
    if !runtime::submit(Key::Image(pin_raw), move |token| {
        let res = translate_image(&bgra, w, h, &cfg.translator(), &cfg.cache_dir, &token);
        dispatch::post_task(
            token,
            hwnd_main as usize,
            WM_APP_PIN_DONE,
            pin_raw,
            PinDonePayload { res },
        );
    }) {
        SNIP_MGR.with(|m| {
            if let Some(p) = m.borrow_mut().pins.iter_mut().find(|p| p.hwnd == pin_hwnd) {
                p.translating = false;
            }
        });
        show_toast(pin_hwnd, "图片任务已满，请稍后重试", Tone::Error);
    }
}

/// 主线程收到贴图 OCR 完成通知后更新对应贴图窗口
pub fn handle_pin_done_message(wp: WPARAM, lp: LPARAM) {
    let Some(payload) = dispatch::take_task::<PinDonePayload>(WM_APP_PIN_DONE, wp, lp) else {
        return;
    };
    let pin_hwnd = wp as HWND;
    if unsafe { IsWindow(pin_hwnd) == 0 } {
        return;
    }
    let ok = payload.res.ok;
    let err = payload.res.err.clone();
    SNIP_MGR.with(|m| {
        if let Some(p) = m.borrow_mut().pins.iter_mut().find(|x| x.hwnd == pin_hwnd) {
            p.translating = false;
            if ok {
                p.bgra_zh = Arc::new(payload.res.bgra_out);
                p.zh_text = payload.res.zh_text;
                p.en_text = payload.res.en_text;
                p.lines = payload.res.lines;
                p.blocks = payload.res.blocks;
                p.show_zh = true;
            }
        }
    });
    if !ok {
        log_write("截屏OCR", &err);
        let (tone, msg) = classify_snip_error(&err);
        show_toast(pin_hwnd, &msg, tone);
    }
    unsafe { InvalidateRect(pin_hwnd, null(), 0) };
}

#[inline]
fn pin_trans_btn_rc(win_w: i32) -> RECT {
    RECT {
        left: (win_w - 28).max(4),
        top: 6,
        right: (win_w - 6).max(26),
        bottom: 26,
    }
}

unsafe fn paint_pin_window(hwnd: HWND) {
    let paint = crate::ui::paint::Paint::begin(hwnd);
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let pin_opt = SNIP_MGR.with(|m| m.borrow().pins.iter().find(|p| p.hwnd == hwnd).cloned());
    let Some(pin) = pin_opt else {
        return;
    };

    let Some(buffer) = paint.buffer(w, h) else {
        return;
    };
    let hdc_buf = buffer.dc();

    let bgra = if pin.show_zh && !pin.bgra_zh.is_empty() {
        &pin.bgra_zh
    } else {
        &pin.bgra_orig
    };
    if !draw_frame(hdc_buf, bgra, (pin.img_w, pin.img_h), (0, 0, w, h)) {
        return;
    }

    // 选中态下把行框/选区高亮画在图上（图像坐标 → 窗口坐标）
    if pin.sel.mode && !pin.lines.is_empty() {
        let mut mpt = POINT::default();
        GetCursorPos(&mut mpt);
        ScreenToClient(hwnd, &mut mpt);
        let (hx, hy) = pin_img_pt(&pin, mpt.x, mpt.y);
        let hover = hit_ocr_line(&pin.lines, hx, hy);
        if hover >= 0 {
            if let Some(l) = pin.lines.get(hover as usize) {
                let lr = pin_win_rc(
                    &pin,
                    &RECT {
                        left: l.x.floor() as i32,
                        top: l.y.floor() as i32,
                        right: (l.x + l.w).ceil() as i32,
                        bottom: (l.y + l.h).ceil() as i32,
                    },
                );
                let hr = lr;
                // GDI 没有 alpha：用调过的深蓝近似「25% 蓝叠加」
                let light = CreateSolidBrush(rgb(46, 74, 122));
                FillRect(hdc_buf, &hr, light);
                DeleteObject(light);
                let pen_h = CreatePen(PS_SOLID, 1, rgb(59, 130, 246));
                let op_h = SelectObject(hdc_buf, pen_h);
                let ob_h = SelectObject(hdc_buf, GetStockObject(NULL_BRUSH));
                crate::ui::win32_ui::Rectangle(hdc_buf, hr.left, hr.top, hr.right, hr.bottom);
                SelectObject(hdc_buf, ob_h);
                SelectObject(hdc_buf, op_h);
                DeleteObject(pen_h);
            }
        }
    }
    if pin.sel.mode && (pin.sel.dragging || pin.sel.has_rect) {
        let sr = if pin.sel.dragging {
            RECT {
                left: pin.sel.from.x.min(pin.sel.to.x),
                top: pin.sel.from.y.min(pin.sel.to.y),
                right: pin.sel.from.x.max(pin.sel.to.x),
                bottom: pin.sel.from.y.max(pin.sel.to.y),
            }
        } else {
            pin.sel.rect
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

    // 边框：选中态蓝色 2px，平时淡灰 1px
    let (bd_col, bd_w) = if pin.sel.mode {
        (rgb(59, 130, 246), 2)
    } else {
        (rgb(86, 98, 120), 1)
    };
    let pen = CreatePen(PS_SOLID, bd_w, bd_col);
    let op = SelectObject(hdc_buf, pen);
    let ob = SelectObject(hdc_buf, GetStockObject(NULL_BRUSH));
    crate::ui::win32_ui::Rectangle(hdc_buf, 0, 0, w, h);
    SelectObject(hdc_buf, ob);
    SelectObject(hdc_buf, op);
    DeleteObject(pen);

    // 悬停右上角翻译角标 ("译" / "原" / "...")
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    ScreenToClient(hwnd, &mut pt);
    if !pin.sel.mode && pt.x >= 0 && pt.x < w && pt.y >= 0 && pt.y < h {
        let mut brc = pin_trans_btn_rc(w);
        let col = if pin.translating {
            rgb(100, 116, 139)
        } else if pin.show_zh || pin.hover_trans {
            rgb(59, 130, 246)
        } else {
            rgb(30, 34, 44)
        };
        let br = CreateSolidBrush(col);
        FillRect(hdc_buf, &brc, br);
        DeleteObject(br);
        let wf = utf8_to_wide("Microsoft YaHei UI");
        let hf = CreateFontW(
            -11,
            0,
            0,
            0,
            FW_BOLD,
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
        SetTextColor(hdc_buf, rgb(255, 255, 255));
        let lbl = if pin.translating {
            "…"
        } else if pin.show_zh {
            "原"
        } else {
            "译"
        };
        let wl = utf8_to_wide(lbl);
        DrawTextW(
            hdc_buf,
            wl.as_ptr(),
            -1,
            &mut brc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc_buf, old_f);
        DeleteObject(hf);
    }

    buffer.present();
}

pub(super) unsafe extern "system" fn pin_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_pin_window(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            // 选中态：拖框划字，不移动窗口
            let sel_drag = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                let Some(p) = mgr.pins.iter_mut().find(|i| i.hwnd == hwnd) else {
                    return false;
                };
                if p.sel.dragging {
                    p.sel.to = POINT { x, y };
                    return true;
                }
                false
            });
            if sel_drag {
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc);
            let brc = pin_trans_btn_rc(rc.right - rc.left);
            let drag_off = SNIP_MGR.with(|m| {
                let mut mgr = m.borrow_mut();
                if let Some(p) = mgr.pins.iter_mut().find(|i| i.hwnd == hwnd) {
                    if p.dragging {
                        return Some(p.drag_off);
                    }
                    let ht = x >= brc.left && x < brc.right && y >= brc.top && y < brc.bottom;
                    if ht != p.hover_trans {
                        p.hover_trans = ht;
                    }
                }
                None
            });
            if let Some(off) = drag_off {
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
                crate::ui::snip_toast::follow(hwnd);
            } else {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            // Ctrl+左键：进/出选中态（不关贴图）
            if (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0 {
                pin_toggle_sel(hwnd);
                return 0;
            }
            let in_sel = SNIP_MGR.with(|m| {
                m.borrow()
                    .pins
                    .iter()
                    .find(|i| i.hwnd == hwnd)
                    .map(|p| p.sel.mode)
                    .unwrap_or(false)
            });
            if in_sel {
                // 左键拖 = 划字；松手时若没拖动则视为单击 → 复制整图
                SNIP_MGR.with(|m| {
                    if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd) {
                        p.sel.dragging = true;
                        p.sel.has_rect = false;
                        p.sel.text.clear();
                        p.sel.from = POINT { x, y };
                        p.sel.to = POINT { x, y };
                    }
                });
                SetCapture(hwnd);
                return 0;
            }
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc);
            let brc = pin_trans_btn_rc(rc.right - rc.left);
            if x >= brc.left && x < brc.right && y >= brc.top && y < brc.bottom {
                start_pin_translate(hwnd);
                return 0;
            }
            let mut wr = RECT::default();
            GetWindowRect(hwnd, &mut wr);
            let mut cur = POINT::default();
            GetCursorPos(&mut cur);
            SNIP_MGR.with(|m| {
                if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd) {
                    p.dragging = true;
                    p.drag_off = POINT {
                        x: cur.x - wr.left,
                        y: cur.y - wr.top,
                    };
                }
            });
            SetCapture(hwnd);
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let in_sel_drag = SNIP_MGR.with(|m| {
                m.borrow()
                    .pins
                    .iter()
                    .find(|i| i.hwnd == hwnd)
                    .map(|p| p.sel.dragging)
                    .unwrap_or(false)
            });
            if in_sel_drag {
                pin_finish_selection(hwnd);
                return 0;
            }
            SNIP_MGR.with(|m| {
                if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd) {
                    p.dragging = false;
                }
            });
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_xy(lp);
            let in_sel = SNIP_MGR.with(|m| {
                m.borrow()
                    .pins
                    .iter()
                    .find(|i| i.hwnd == hwnd)
                    .map(|p| p.sel.mode)
                    .unwrap_or(false)
            });
            if in_sel {
                // 选中态双击 = 复制整张图，贴图保留
                SNIP_MGR.with(|m| {
                    if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd) {
                        p.sel.dragging = true;
                        p.sel.from = POINT { x, y };
                        p.sel.to = POINT { x, y };
                    }
                });
                pin_finish_selection(hwnd);
                return 0;
            }
            DestroyWindow(hwnd);
            0
        }
        WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                let (has_zh, show_zh) = SNIP_MGR.with(|m| {
                    m.borrow()
                        .pins
                        .iter()
                        .find(|p| p.hwnd == hwnd)
                        .map(|p| (!p.bgra_zh.is_empty(), p.show_zh))
                        .unwrap_or((false, false))
                });
                let add = |id: usize, txt: &str, flags: UINT| {
                    let wt = utf8_to_wide(txt);
                    AppendMenuW(menu, flags, id, wt.as_ptr());
                };
                add(
                    1,
                    if show_zh {
                        "切换原图"
                    } else {
                        "原位翻译图片 (F2)"
                    },
                    MF_STRING | if show_zh { MF_CHECKED } else { 0 },
                );
                if has_zh {
                    add(2, "复制 OCR 译文", MF_STRING);
                }
                add(3, "复制图片", MF_STRING);
                add(4, "另存为 PNG", MF_STRING);
                add(5, "还原 100% 大小", MF_STRING);
                let sel_on = SNIP_MGR.with(|m| {
                    m.borrow()
                        .pins
                        .iter()
                        .find(|p| p.hwnd == hwnd)
                        .map(|p| p.sel.mode)
                        .unwrap_or(false)
                });
                add(
                    8,
                    if sel_on {
                        "退出选字模式"
                    } else {
                        "选字模式 (Ctrl+左键)"
                    },
                    MF_STRING | if sel_on { MF_CHECKED } else { 0 },
                );
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                add(6, "关闭此贴图 (Esc)", MF_STRING);
                add(7, "关闭所有贴图", MF_STRING);

                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                    cur.x,
                    cur.y,
                    0,
                    hwnd,
                    null(),
                );
                DestroyMenu(menu);
                match cmd {
                    1 => start_pin_translate(hwnd),
                    2 => {
                        let zh = SNIP_MGR.with(|m| {
                            m.borrow()
                                .pins
                                .iter()
                                .find(|p| p.hwnd == hwnd)
                                .map(|p| p.zh_text.clone())
                                .unwrap_or_default()
                        });
                        set_clipboard_text(&zh);
                        if !zh.is_empty() {
                            let suffix = auto_save_copied_text(&zh);
                            notify_mgr_hint(&format!("（已复制译文{suffix}）"));
                        }
                    }
                    3 => {
                        let data = SNIP_MGR.with(|m| {
                            m.borrow().pins.iter().find(|p| p.hwnd == hwnd).map(|p| {
                                let b = if p.show_zh && !p.bgra_zh.is_empty() {
                                    p.bgra_zh.clone()
                                } else {
                                    p.bgra_orig.clone()
                                };
                                (p.img_w, p.img_h, b)
                            })
                        });
                        if let Some((w, h, b)) = data {
                            if set_clipboard_bgra(&b, w, h) {
                                let suffix = auto_save_copied_image(&b, w, h);
                                notify_mgr_hint(&format!("（已复制贴图{suffix}）"));
                            }
                        }
                    }
                    4 => {
                        let (data, sd) = SNIP_MGR.with(|m| {
                            let mgr = m.borrow();
                            let d = mgr.pins.iter().find(|p| p.hwnd == hwnd).map(|p| {
                                let b = if p.show_zh && !p.bgra_zh.is_empty() {
                                    p.bgra_zh.clone()
                                } else {
                                    p.bgra_orig.clone()
                                };
                                (p.img_w, p.img_h, b)
                            });
                            (d, mgr.cfg.save_dir.clone())
                        });
                        if let Some((w, h, b)) = data {
                            if let Some(p) = save_file_dialog_png(hwnd, &sd, "KuaiYiNG_Pin.png") {
                                if save_bgra_as_png(&p, &b, w, h) {
                                    notify_mgr_hint("（贴图已保存）");
                                } else {
                                    notify_mgr_hint("（贴图保存失败）");
                                }
                            }
                        }
                    }
                    5 => {
                        let sz = SNIP_MGR.with(|m| {
                            if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd)
                            {
                                p.zoom = 1.0;
                                Some((p.img_w, p.img_h))
                            } else {
                                None
                            }
                        });
                        if let Some((w, h)) = sz {
                            SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                w,
                                h,
                                SWP_NOMOVE | SWP_NOACTIVATE,
                            );
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    6 => {
                        DestroyWindow(hwnd);
                    }
                    7 => close_all_pins(),
                    8 => pin_toggle_sel(hwnd),
                    _ => {}
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let notches = wheel_delta(wp) / 120;
            if notches == 0 {
                return 0;
            }
            let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
            if ctrl {
                let na = SNIP_MGR.with(|m| {
                    m.borrow_mut()
                        .pins
                        .iter_mut()
                        .find(|i| i.hwnd == hwnd)
                        .map(|p| {
                            let v = (p.alpha as i32 + notches * 20).clamp(70, 255) as u8;
                            p.alpha = v;
                            v
                        })
                });
                if let Some(a) = na {
                    SetLayeredWindowAttributes(hwnd, 0, a, LWA_ALPHA);
                }
            } else {
                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                let mut wr = RECT::default();
                GetWindowRect(hwnd, &mut wr);
                let next_rect = SNIP_MGR.with(|m| {
                    m.borrow_mut()
                        .pins
                        .iter_mut()
                        .find(|i| i.hwnd == hwnd)
                        .map(|p| {
                            let old_w = (wr.right - wr.left).max(1) as f64;
                            let old_h = (wr.bottom - wr.top).max(1) as f64;
                            let rx = ((cur.x - wr.left) as f64) / old_w;
                            let ry = ((cur.y - wr.top) as f64) / old_h;
                            let factor = if notches > 0 { 1.1 } else { 0.9 };
                            p.zoom = (p.zoom * factor).clamp(0.2, 4.0);
                            let nw = ((p.img_w as f64) * p.zoom).round().max(32.0) as i32;
                            let nh = ((p.img_h as f64) * p.zoom).round().max(32.0) as i32;
                            let nx = cur.x - ((nw as f64) * rx).round() as i32;
                            let ny = cur.y - ((nh as f64) * ry).round() as i32;
                            (nx, ny, nw, nh)
                        })
                });
                if let Some((nx, ny, nw, nh)) = next_rect {
                    SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, nw, nh, SWP_NOACTIVATE);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_KEYDOWN => {
            const VK_F2_KEY: i32 = 0x71;
            let vk = (wp & 0xFF) as i32;
            let (in_sel, has_rect) = SNIP_MGR.with(|m| {
                m.borrow()
                    .pins
                    .iter()
                    .find(|i| i.hwnd == hwnd)
                    .map(|p| (p.sel.mode, p.sel.has_rect))
                    .unwrap_or((false, false))
            });
            if vk == VK_ESCAPE {
                if in_sel {
                    // 先退选字模式，贴图仍在
                    SNIP_MGR.with(|m| {
                        if let Some(p) = m.borrow_mut().pins.iter_mut().find(|i| i.hwnd == hwnd) {
                            p.sel.mode = false;
                            p.sel.has_rect = false;
                            p.sel.text.clear();
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                } else {
                    DestroyWindow(hwnd);
                }
            } else if vk == VK_F2_KEY {
                if in_sel && has_rect {
                    pin_translate_selection(hwnd);
                } else {
                    start_pin_translate(hwnd);
                }
            } else if vk == 'T' as i32 || vk == 0x20 {
                start_pin_translate(hwnd);
            }
            0
        }
        WM_SETCURSOR => {
            let in_sel = SNIP_MGR.with(|m| {
                m.borrow()
                    .pins
                    .iter()
                    .find(|i| i.hwnd == hwnd)
                    .map(|p| p.sel.mode)
                    .unwrap_or(false)
            });
            if in_sel {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE | WM_DESTROY => {
            runtime::cancel_window(hwnd as usize);
            crate::ui::snip_toast::hide_all();
            SNIP_MGR.with(|m| m.borrow_mut().pins.retain(|p| p.hwnd != hwnd));
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
