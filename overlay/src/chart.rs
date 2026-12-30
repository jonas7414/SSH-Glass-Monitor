// Draw only the four fixed chart rectangles, in premultiplied BGRA.
// The clock drives horizontal motion independently of SSH sample arrivals.
use crate::Sample;
use std::{collections::VecDeque, time::Instant};

pub type Samples = VecDeque<Sample>;
pub const W: usize = 108;
const H: usize = 20;
pub const LEFT: usize = 159;
pub const TOP: usize = 32;
const STEP: usize = 22;
pub const BOTTOM: usize = TOP + 3 * STEP + H;
const SPAN: f64 = 103.;
const PIXELS_PER_SEC: f64 = SPAN / 60.;

#[derive(Default)]
pub struct Chart {
    samples: Samples,
    scale: [f64; 4],
    old_scale: [f64; 4],
    palette: Option<Box<[[u32; 256]; 4]>>,
}

impl Chart {
    pub fn set_samples(&mut self, data: Samples) {
        let mut scale = [100., 100., 1., 1.];
        for Sample { values, .. } in &data {
            for i in 2..4 {
                scale[i] = f64::max(scale[i], values[i]);
            }
        }
        self.old_scale = if self.samples.is_empty() {
            scale
        } else {
            self.scale
        };
        self.scale = scale;
        self.samples = data;
    }

    pub fn latest(&self) -> &[f64; 4] {
        &self.samples.back().unwrap().values
    }

    pub fn draw(
        &mut self,
        now: Instant,
        pixels: &mut [u32],
        stride: usize,
        bg: u32,
        colors: [u32; 4],
    ) -> bool {
        // Coverage 0 is the background, 255 the solid line. A theme
        // change can affect either independently of the SSH readings.
        if self.palette.as_ref().is_none_or(|p| {
            p[0][0] != bg
                || p.iter()
                    .zip(colors)
                    .any(|(row, c)| row[255] != 0xff000000 | c)
        }) {
            self.palette =
                Some(Box::new(colors.map(|color| {
                    std::array::from_fn(|a| over(color, bg, a as u8))
                })));
        }
        let palette = self.palette.as_ref().unwrap();
        let mut changed = false;
        let last = self.samples.back().unwrap();
        let elapsed = now.saturating_duration_since(last.time).as_secs_f64();
        // Ease the new tip and network scale briefly. Numeric readings always
        // show the unmodified sample, even during this transition.
        let t = (elapsed / 0.32).min(1.);
        let ease = t * t * (3. - 2. * t);
        for (index, colors) in palette.iter().enumerate() {
            let mut mask = [0u8; W * H];
            let mut prev = None;
            for point in &self.samples {
                let age = now.saturating_duration_since(point.time).as_secs_f64();
                let x = (2. + SPAN - age * PIXELS_PER_SEC) as f32;
                let normalized = |s: f64| (point.values[index] / s).min(1.);
                let from = normalized(self.old_scale[index]);
                let to = normalized(self.scale[index]);
                let mut y = (17. - 15. * (from + (to - from) * ease)) as f32;
                if let Some((older, gap, px, py)) = prev
                    && point.time.duration_since(older) <= gap
                {
                    if point.time == last.time {
                        y = py + (y - py) * ease as f32;
                    }
                    stroke(&mut mask, (px, py), (x, y));
                }
                prev = Some((point.time, point.poll.chart_gap(), x, y));
            }
            if let Some((_, _, x, y)) = prev {
                // Hold the last value for at most one nominal sample period.
                let hold = (last.poll.period().as_secs_f64() * PIXELS_PER_SEC) as f32;
                stroke(&mut mask, (x, y), ((x + hold).min(105.), y));
            }
            for (row, alpha) in mask.as_chunks::<W>().0.iter().enumerate() {
                let start = (TOP + STEP * index + row) * stride + LEFT;
                for (px, &amount) in pixels[start..start + W].iter_mut().zip(alpha) {
                    let next = colors[amount as usize];
                    if *px != next {
                        *px = next;
                        changed = true;
                    }
                }
            }
        }
        changed
    }
}

// Max distance-based coverage gives adjoining segments a single rounded join.
fn stroke(mask: &mut [u8; W * H], (ax, ay): (f32, f32), (bx, by): (f32, f32)) {
    let dx = bx - ax;
    let dy = by - ay;
    let inv = 1. / (dx * dx + dy * dy).max(1e-6);
    let left = (ax - 1.5) as usize;
    let right = ((bx + 1.5) as usize + 1).min(W);
    let top = (ay.min(by) - 1.5) as usize;
    let bottom = ((ay.max(by) + 1.5) as usize + 1).min(H);
    for y in top..bottom {
        for x in left..right {
            let u = x as f32 - ax;
            let v = y as f32 - ay;
            let f = ((u * dx + v * dy) * inv).clamp(0., 1.);
            let distance = ((u - dx * f).powi(2) + (v - dy * f).powi(2)).sqrt();
            let coverage = ((1.35 - distance) * 255.) as u8;
            mask[y * W + x] = mask[y * W + x].max(coverage);
        }
    }
}

pub fn over(rgb: u32, bg: u32, alpha: u8) -> u32 {
    let a = alpha as u32;
    let fg = 0xff000000 | rgb;
    let channel = |shift: u32| {
        let value = ((fg >> shift) & 255) * a + ((bg >> shift) & 255) * (255 - a);
        ((value + 127) / 255) << shift
    };
    channel(24) | channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn point(time: Instant, value: f64) -> Sample {
        Sample {
            time,
            values: [value; 4],
            poll: crate::PollInterval::default(),
        }
    }
    const COLORS: [u32; 4] = [0x62bfff, 0xd09eff, 0x65e7bc, 0xffca67];
    #[test]
    fn scrolls_between_samples_without_moving_labels() {
        let now = Instant::now();
        let mut chart = Chart::default();
        chart.set_samples([point(now, 10.), point(now + Duration::from_secs(3), 85.)].into());
        let mut buffer = vec![0; 282 * 150];
        let t = now + Duration::from_secs(4);
        assert!(chart.draw(t, &mut buffer, 282, 0, COLORS));
        assert!(!chart.draw(t, &mut buffer, 282, 0, COLORS));
        let first = buffer.clone();
        assert!(chart.draw(
            t + Duration::from_secs_f64(1. / 30.),
            &mut buffer,
            282,
            0,
            COLORS
        ));
        assert_eq!(*chart.latest(), [85.; 4]);
        let mut changed = 0;
        for (i, (a, b)) in first.iter().zip(buffer).enumerate() {
            if *a != b {
                assert!((LEFT..LEFT + W).contains(&(i % 282)));
                assert!((TOP..BOTTOM).contains(&(i / 282)));
                changed += 1;
            }
        }
        assert!(changed > 0);
    }

    #[test]
    fn cached_colors_follow_opacity_changes() {
        let now = Instant::now();
        let mut chart = Chart::default();
        chart.set_samples([point(now, 50.)].into());
        let mut buffer = vec![0; 282 * 150];
        for bg in [0x80050b12, 0xff0a1625, 0x80050b12] {
            assert!(chart.draw(now, &mut buffer, 282, bg, COLORS));
            assert!(!chart.draw(now, &mut buffer, 282, bg, COLORS));
            for (line, color) in COLORS.into_iter().enumerate() {
                for a in 0..=255 {
                    assert_eq!(
                        chart.palette.as_ref().unwrap()[line][a],
                        over(color, bg, a as u8)
                    );
                }
            }
        }
        assert!(chart.draw(now, &mut buffer, 282, 0x80050b12, [0xabcdef; 4]));
        assert_eq!(chart.palette.as_ref().unwrap()[0][255], 0xffabcdef);
    }
    #[test]
    fn new_tip_eases_without_changing_the_reading() {
        let mut chart = Chart::default();
        let start = Instant::now();
        let end = start + Duration::from_secs(3);
        chart.set_samples([point(start, 0.), point(end, 100.)].into());
        let mut buffer = vec![0; 282 * 150];
        for (ms, y) in [(0, 17), (160, 10), (320, 2)] {
            chart.draw(end + Duration::from_millis(ms), &mut buffer, 282, 0, COLORS);
            assert!(buffer[(TOP + y) * 282 + LEFT + 105] != 0);
            assert_eq!(chart.latest()[0], 100.);
        }
    }

    #[test]
    fn a_slow_host_keeps_its_line_and_previous_intervals_after_a_change() {
        let mut chart = Chart::default();
        let start = Instant::now();
        let mut slow = point(start, 50.);
        slow.poll = crate::PollInterval::new(60).unwrap();
        let mut buffer = vec![0; 282 * 150];
        chart.set_samples([slow].into());
        chart.draw(start + Duration::from_secs(45), &mut buffer, 282, 0, COLORS);
        let pixel = |x| (TOP + 10) * 282 + LEFT + x;
        assert_ne!(buffer[pixel(105)], 0); // hold the latest reading
        let fast = point(start + Duration::from_secs(50), 50.);
        chart.set_samples([slow, fast].into());
        chart.draw(
            fast.time + Duration::from_secs(5),
            &mut buffer,
            282,
            0,
            COLORS,
        );
        assert_ne!(buffer[pixel(55)], 0); // preserve the earlier slow segment
        assert_eq!(buffer[pixel(105)], 0); // new hold is three seconds
    }

    #[test]
    fn leaves_gaps_and_blends_subpixel_strokes() {
        let mut chart = Chart::default();
        let start = Instant::now();
        let end = start + Duration::from_secs(10);
        chart.set_samples([point(start, 50.), point(end, 50.)].into());
        let mut buffer = vec![0; 282 * 150];
        chart.draw(end, &mut buffer, 282, 0, COLORS);
        assert_eq!(buffer[(TOP + 10) * 282 + LEFT + 96], 0);
        assert!(buffer.iter().any(|px| (1..255).contains(&(px >> 24))));
        assert_eq!(over(0xffffff, 0x80000000, 0), 0x80000000);
        assert_eq!(over(0xffffff, 0x80000000, 255), 0xffffffff);
    }
}
