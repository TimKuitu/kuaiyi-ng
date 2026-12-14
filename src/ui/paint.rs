//! WM_PAINT 生命周期：先释放离屏位图，再结束窗口绘制。
use super::win32_ui::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, SelectObject, HBITMAP, HDC, HGDIOBJ, HWND, PAINTSTRUCT, SRCCOPY,
};
use std::ptr::null_mut;

pub(super) struct Paint {
    hwnd: HWND,
    ps: PAINTSTRUCT,
    dc: HDC,
}

impl Paint {
    /// 调用方必须处于对应窗口的 WM_PAINT 回调中。
    pub(super) unsafe fn begin(hwnd: HWND) -> Self {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        Self { hwnd, ps, dc }
    }

    pub(super) fn buffer(&self, w: i32, h: i32) -> Option<Buffer<'_>> {
        if self.dc.is_null() || w <= 0 || h <= 0 {
            return None;
        }
        // SAFETY: 兼容位图以目标 DC 创建。部分初始化遇错时也由 Buffer 清理。
        unsafe {
            let dc = CreateCompatibleDC(self.dc);
            if dc.is_null() {
                return None;
            }
            let mut buf = Buffer {
                paint: self,
                dc,
                bitmap: null_mut(),
                previous: null_mut(),
                w,
                h,
            };
            buf.bitmap = CreateCompatibleBitmap(self.dc, w, h);
            if buf.bitmap.is_null() {
                return None;
            }
            let old = SelectObject(dc, buf.bitmap);
            if old.is_null() || old as isize == -1 {
                return None;
            }
            buf.previous = old;
            Some(buf)
        }
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        if !self.dc.is_null() {
            unsafe {
                EndPaint(self.hwnd, &self.ps);
            }
        }
    }
}

pub(super) struct Buffer<'a> {
    paint: &'a Paint,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    w: i32,
    h: i32,
}

impl Buffer<'_> {
    pub(super) fn dc(&self) -> HDC {
        self.dc
    }
    pub(super) fn present(&self) {
        // SAFETY: Paint 的借用保证目标 DC 在提交时仍有效。
        unsafe {
            BitBlt(self.paint.dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        }
    }
}

impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
            }
            DeleteDC(self.dc);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}
