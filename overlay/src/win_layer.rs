// One persistent 32-bit DIB per layered window. GDI paints labels only on
// content changes. Chart frames edit the same premultiplied buffer in place.
use super::*;
use std::ptr::null;

pub struct Layer {
    dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    font: HFONT,
    old_font: HGDIOBJ,
    raw: *mut u32,
    height: i32,
    pub bg: u32,
}

impl Layer {
    pub unsafe fn new(height: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old_bitmap = SelectObject(dc, bitmap);
        let font = CreateFontW(-15, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 4, 0, w!("Consolas"));
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        Some(Self {
            dc,
            bitmap,
            old_bitmap,
            font,
            old_font,
            raw: bits.cast(),
            height,
            bg: 0,
        })
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // The DIB is selected only in this layer's DC on the GUI thread.
        unsafe { std::slice::from_raw_parts_mut(self.raw, (WIDTH * self.height) as usize) }
    }
    pub unsafe fn paint(&mut self, alpha: u8, labels: impl FnOnce(HDC)) {
        self.pixels().fill(0);
        labels(self.dc);
        GdiFlush();
        let a = alpha as u32;
        self.bg = (a << 24) | ((10 * a / 255) << 16) | ((22 * a / 255) << 8) | (37 * a / 255);
        let bg = self.bg;
        let h = self.height;
        for (n, px) in self.pixels().iter_mut().enumerate() {
            let x = n as i32 % WIDTH;
            let y = n as i32 / WIDTH;
            let dx = (9 - x).max(x - WIDTH + 10).max(0);
            let dy = (9 - y).max(y - h + 10).max(0);
            if dx * dx + dy * dy > 81 {
                *px = 0;
            } else if *px & 0xffffff == 0 {
                *px = bg;
            } else {
                *px |= 0xff000000;
            }
        }
    }

    pub unsafe fn present(&self, h: HWND, pos: (i32, i32), charts_only: bool) -> bool {
        let dirty = RECT {
            left: chart::LEFT as i32,
            top: chart::TOP as i32,
            right: (chart::LEFT + chart::W) as i32,
            bottom: chart::BOTTOM as i32,
        };
        let origin = POINT { x: 0, y: 0 };
        let dest = POINT { x: pos.0, y: pos.1 };
        let size = SIZE {
            cx: WIDTH,
            cy: self.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        if charts_only {
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcSrc: self.dc,
                pptSrc: &origin,
                psize: &size,
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &dirty,
                pptDst: null(),
                ..zeroed()
            };
            if UpdateLayeredWindowIndirect(h, &info) != 0 {
                return true;
            }
        }
        UpdateLayeredWindow(
            h,
            null_mut(),
            &dest,
            &size,
            self.dc,
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old_font);
            SelectObject(self.dc, self.old_bitmap);
            DeleteObject(self.font);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
