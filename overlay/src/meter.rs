// The disk meter is part of the static layer. It needs no frame timer.
use crate::{Theme, chart::over};

pub const LEFT: usize = 150;
pub const WIDTH: usize = 76;
const RADIUS: usize = 3;

pub fn draw(pixels: &mut [u32], stride: usize, center: usize, theme: Theme, usage: Option<u16>) {
    let pct = usage.unwrap_or(0);
    // df may report more than 100% on filesystems with reserved blocks.
    // Clamp only the fill, leaving the reported number intact.
    let fill = (WIDTH * usize::from(pct.min(100)) + 50) / 100;
    let color = theme.usage_color(pct);
    for y in 0..2 * RADIUS {
        let start = (center - RADIUS + y) * stride + LEFT;
        let dy = y as f32 + 0.5 - RADIUS as f32;
        for (x, pixel) in pixels[start..start + WIDTH].iter_mut().enumerate() {
            let dx = (RADIUS as f32 - 0.5 - x.min(WIDTH - 1 - x) as f32).max(0.);
            let coverage = ((RADIUS as f32 + 0.5 - (dx * dx + dy * dy).sqrt()) * 255.) as u8;
            let (rgb, alpha) = if x < fill {
                (color, coverage)
            } else {
                (theme.muted, coverage / 3)
            };
            *pixel = over(rgb, *pixel, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disk_fill_is_proportional_and_confined_to_the_track() {
        let theme = Theme::default();
        let stride = 282;
        let bg = 0x80403020;
        for (pct, expected) in [
            (0, 0),
            (1, 1),
            (50, 38),
            (70, 53),
            (90, 68),
            (100, 76),
            (103, 76),
        ] {
            let mut pixels = vec![bg; stride * 12];
            draw(&mut pixels, stride, 6, theme, Some(pct));
            let mid = &pixels[6 * stride + LEFT..][..WIDTH];
            // The two rounded end pixels have fractional coverage.
            let count = mid.iter().filter(|px| **px >> 24 > 200).count();
            assert_eq!(count, expected);
            for (i, px) in pixels.iter().enumerate() {
                if !(3..9).contains(&(i / stride)) || !(LEFT..LEFT + WIDTH).contains(&(i % stride))
                {
                    assert_eq!(*px, bg);
                }
            }
        }
        let mut pixels = vec![bg; stride * 12];
        draw(&mut pixels, stride, 6, theme, None);
        assert!(pixels.iter().all(|px| *px >> 24 < 200));
    }
}
