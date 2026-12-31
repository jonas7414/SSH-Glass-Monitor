// One persistent 32-bit DIB per panel or popup. GDI paints labels only on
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
    width: i32,
    pub(super) height: i32,
    pub bg: u32,
}

impl Layer {
    pub unsafe fn wrap<'a>(&self, text: &'a str, width: i32) -> Vec<&'a str> {
        disk::wrap(text, |s| fits(self.dc, s, width))
    }

    pub unsafe fn new(height: i32) -> Option<Self> {
        Self::sized(WIDTH, height)
    }

    unsafe fn sized(width: i32, height: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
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
            width,
            height,
            bg: 0,
        })
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // The DIB is selected only in this layer's DC on the GUI thread.
        unsafe { std::slice::from_raw_parts_mut(self.raw, (self.width * self.height) as usize) }
    }
    pub unsafe fn paint(&mut self, alpha: u8, theme: Theme, labels: impl FnOnce(HDC)) {
        // GDI antialiases against this surface. Using black as a transparency
        // key would lose black text and leave dark fringes in light themes.
        let surface = theme.surface;
        self.pixels().fill(surface);
        labels(self.dc);
        GdiFlush();
        self.bg = chart::over(surface, 0, alpha);
        let bg = self.bg;
        let h = self.height;
        // A thin rim separates the translucent card from similar terminal
        // backgrounds. Only the corners need fractional pixel coverage.
        let edge = chart::over(theme.muted, surface, 44) & 0xffffff;
        let rim = chart::over(edge, 0, alpha);
        for (y, row) in self
            .pixels()
            .as_chunks_mut::<{ WIDTH as usize }>()
            .0
            .iter_mut()
            .enumerate()
        {
            let y = y as i32;
            let dy = y.min(h - y - 1);
            let pad = if dy < 10 { 10 } else { 1 };
            let end = row.len() - pad;
            for px in &mut row[pad..end] {
                *px = if *px & 0xffffff == surface {
                    bg
                } else {
                    *px | 0xff000000
                };
            }
            if dy == 0 {
                row[pad..end].fill(rim);
            }
            row[0] = rim;
            row[WIDTH as usize - 1] = rim;
            if dy >= 10 {
                continue;
            }
            for dx in 0..10 {
                let d = ((9.5 - dx as f32).powi(2) + (9.5 - dy as f32).powi(2)).sqrt();
                let coverage = (10.5 - d).clamp(0., 1.);
                let border = ((d - 8.5) * 44.).clamp(0., 44.) as u8;
                let rgb = chart::over(theme.muted, surface, border) & 0xffffff;
                let corner = chart::over(rgb, 0, (alpha as f32 * coverage) as u8);
                row[dx] = corner;
                row[WIDTH as usize - 1 - dx] = corner;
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
        self.publish(h, pos, charts_only.then_some(dirty))
    }
    unsafe fn publish(&self, h: HWND, pos: (i32, i32), dirty: Option<RECT>) -> bool {
        let origin = POINT { x: 0, y: 0 };
        let dest = POINT { x: pos.0, y: pos.1 };
        let size = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        if let Some(dirty) = dirty {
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

// Resample the premultiplied bitmap only for non-native sizes. The common
// 100% path continues to present the shared panel's DIB directly.
pub struct Scaled {
    layer: Layer,
    xs: Vec<Tap>,
    ys: Vec<Tap>,
    source_height: i32,
}

#[derive(Clone, Copy)]
struct Tap {
    a: usize,
    b: usize,
    weight: u32,
}

fn taps(src: i32, dst: i32) -> Vec<Tap> {
    (0..dst)
        .map(|x| {
            let fixed = (((2 * x + 1) * src * 128) / dst - 128).clamp(0, (src - 1) * 256);
            Tap {
                a: (fixed / 256) as usize,
                b: (fixed / 256 + 1).min(src - 1) as usize,
                weight: (fixed % 256) as u32,
            }
        })
        .collect()
}

#[inline]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    const PAIRS: u32 = 0x00ff00ff;
    let blend =
        |x: u32, y: u32| (((x & PAIRS) * (256 - t) + (y & PAIRS) * t + 0x00800080) >> 8) & PAIRS;
    blend(a, b) | (blend(a >> 8, b >> 8) << 8)
}

impl Scaled {
    pub unsafe fn new(frame: Frame, source_height: i32) -> Option<Self> {
        Some(Self {
            layer: Layer::sized(frame.width, frame.height)?,
            xs: taps(WIDTH, frame.width),
            ys: taps(source_height, frame.height),
            source_height,
        })
    }
    pub fn matches(&self, frame: Frame, source_height: i32) -> bool {
        self.layer.width == frame.width
            && self.layer.height == frame.height
            && self.source_height == source_height
    }
    pub unsafe fn present(
        &mut self,
        src: &Layer,
        h: HWND,
        frame: Frame,
        charts_only: bool,
    ) -> bool {
        let rect = if charts_only {
            RECT {
                left: (frame.scale(chart::LEFT as i32) - 2).max(0),
                top: (frame.scale(chart::TOP as i32) - 2).max(0),
                right: (frame.scale((chart::LEFT + chart::W) as i32) + 2).min(frame.width),
                bottom: (frame.scale(chart::BOTTOM as i32) + 2).min(frame.height),
            }
        } else {
            RECT {
                left: 0,
                top: 0,
                right: frame.width,
                bottom: frame.height,
            }
        };
        let input = std::slice::from_raw_parts(src.raw, (WIDTH * src.height) as usize);
        let out = self.layer.pixels();
        let cols = rect.left as usize..rect.right as usize;
        for y in rect.top as usize..rect.bottom as usize {
            let row = self.ys[y];
            let start = y * frame.width as usize;
            let a = &input[row.a * WIDTH as usize..];
            let b = &input[row.b * WIDTH as usize..];
            for (px, x) in out[start..][cols.clone()]
                .iter_mut()
                .zip(&self.xs[cols.clone()])
            {
                *px = mix(
                    mix(a[x.a], a[x.b], x.weight),
                    mix(b[x.a], b[x.b], x.weight),
                    row.weight,
                );
            }
        }
        self.layer
            .publish(h, frame.pos, charts_only.then_some(rect))
    }
}
