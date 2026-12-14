//! 32 位自顶向下的 BGRA 位图。位图和内存 DC 始终在创建线程上成对使用。
use crate::core::win32::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use std::ptr::{copy_nonoverlapping, null_mut};

pub(super) struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u8,
    len: usize,
}

impl Surface {
    pub(super) fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: len.try_into().ok()?,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: NULL 创建与屏幕兼容的内存 DC；从获取 DC 开始由 Drop 清理。
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut s = Self {
                dc,
                bitmap: null_mut(),
                previous: null_mut(),
                pixels: null_mut(),
                len,
            };
            let mut pixels = null_mut();
            s.bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if s.bitmap.is_null() || pixels.is_null() {
                return None;
            }
            let prev = SelectObject(dc, s.bitmap);
            if prev.is_null() || prev as isize == -1 {
                return None;
            }
            s.previous = prev;
            s.pixels = pixels.cast();
            Some(s)
        }
    }

    pub(super) fn dc(&self) -> HDC {
        self.dc
    }
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn write(&mut self, src: &[u8]) -> Option<()> {
        if src.len() < self.len {
            return None;
        }
        // SAFETY: 仅在新建后写入，像素区由本对象独占，不与调用方切片重叠。
        unsafe {
            copy_nonoverlapping(src.as_ptr(), self.pixels, self.len);
        }
        Some(())
    }

    pub(super) fn read(&self, out: &mut [u8]) -> Option<()> {
        if out.len() < self.len {
            return None;
        }
        // SAFETY: 必须等 GDI 批次完成后才能读回像素。
        unsafe {
            if GdiFlush() == 0 {
                return None;
            }
            copy_nonoverlapping(self.pixels, out.as_mut_ptr(), self.len);
        }
        Some(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: previous 属于 DC，仅复原它。只销毁本对象成功创建的资源。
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bgra_round_trip_and_bounds() {
        assert!(Surface::new(0, 4).is_none());
        assert!(Surface::new(i32::MAX, i32::MAX).is_none());
        let mut s = Surface::new(1, 2).unwrap();
        let pixels = [10, 20, 30, 255, 90, 80, 70, 0];
        assert!(s.write(&pixels[..4]).is_none());
        s.write(&pixels).unwrap();
        let mut out = [0; 8];
        assert!(s.read(&mut out[..4]).is_none());
        s.read(&mut out).unwrap();
        assert_eq!(out, pixels);
        assert!(super::super::upscale_bgra_2x(&pixels, 1, 2).is_some());
    }
}
