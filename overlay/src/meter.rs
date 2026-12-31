// The disk meter is part of the static layer. It needs no frame timer.
use crate::{Theme, chart::over};

pub const LEFT: usize = 150;
pub const WIDTH: usize = 76;
pub const CENTER: usize = 133;
const RADIUS: usize = 3;

// The track is only six pixels tall. Keep the tooltip active across the
// label, mount, track and percentage, without extending into adjacent rows.
pub fn hit(x: i32, dy: i32) -> bool {
    (10..crate::placement::WIDTH - 10).contains(&x) && (-10..10).contains(&dy)
}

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
    fn disk_row_includes_text_and_track_but_stops_at_adjacent_rows() {
        for x in [14, 39, 90, 150, 186, 225, 254, 268] {
            for dy in -10..10 {
                assert!(hit(x, dy));
            }
            assert!(!hit(x, -11) && !hit(x, 10));
        }
        assert!(!hit(9, 0) && !hit(272, 0));
    }

    #[test]
    fn disk_hover_follows_moved_and_scaled_cards() {
        use crate::placement::{Frame, WIDTH};
        for width in [160, 212, 230, WIDTH, 370, 508, 846] {
            let frame = Frame {
                pos: (-743, 76),
                width,
                height: 150 * width / WIDTH,
            };
            for dx in [39, 90, 186, 254] {
                for dy in [-6, 0, 6] {
                    let (x, y) = frame.local(
                        frame.pos.0 + frame.scale(dx),
                        frame.pos.1 + frame.scale(CENTER as i32 + dy),
                    );
                    assert!(hit(x, y - CENTER as i32));
                }
            }
        }
    }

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
