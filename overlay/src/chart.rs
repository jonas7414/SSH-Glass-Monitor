// Draw only the four fixed chart rectangles, in premultiplied BGRA.
// The clock drives horizontal motion independently of SSH sample arrivals.
use crate::Sample;
use std::{collections::VecDeque, time::Instant};

pub type Samples = VecDeque<Sample>;
pub const W: usize = 108;
const _: () = assert!(W.is_multiple_of(4) && W / 4 <= u32::BITS as usize);
const H: usize = 20;
pub const LEFT: usize = 159;
pub const TOP: usize = 32;
const STEP: usize = 22;
pub const BOTTOM: usize = TOP + 3 * STEP + H;
const SPAN: f64 = 103.;
const SUBPIXELS: f64 = 4.;
type Mask = [[u8; W * H]; 4];

struct Raster {
    step: Option<usize>,
    mask: Box<Mask>,
}

impl Default for Raster {
    fn default() -> Self {
        Self {
            step: None,
            mask: Box::new([[0; W * H]; 4]),
        }
    }
}

#[derive(Default)]
pub struct Chart {
    samples: Samples,
    cache: [Raster; 2],
    scale: [f64; 4],
    old_scale: [f64; 4],
    palette: Option<Box<[[u32; 256]; 4]>>,
    // Within a quarter-pixel scroll step only groups with unequal coverage
    // in the two masks can change. Each bit covers four adjacent pixels.
    blend_step: Option<usize>,
    groups: [[u32; H]; 4],
}

impl Chart {
    pub fn invalidate(&mut self) {
        self.blend_step = None;
    }

    pub fn set_samples(&mut self, data: Samples) {
        self.invalidate();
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
        for raster in &mut self.cache {
            raster.step = None;
        }
    }

    pub fn latest(&self) -> &Sample {
        self.samples.back().unwrap()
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
            self.invalidate();
            self.palette =
                Some(Box::new(colors.map(|color| {
                    std::array::from_fn(|a| over(color, bg, a as u8))
                })));
        }
        let last = self.latest();
        let speed = SPAN / last.poll.chart_window().as_secs_f64();
        let elapsed = now.saturating_duration_since(last.time).as_secs_f64();
        let shift = elapsed * speed;
        let t = (elapsed / 0.32).min(1.);
        let ease = t * t * (3. - 2. * t);
        // The first 320 ms change line geometry. Afterwards the same trace
        // simply scrolls. Keep the two coverage maps bracketing this frame
        // and interpolate between them without snapping to whole pixels.
        let step = shift * SUBPIXELS;
        let left = step as usize;
        let moving = t == 1.;
        let (base, mix) = if moving {
            (left % 2, (step.fract() * 256.).round() as u16)
        } else {
            (0, 0)
        };
        for i in 0..=usize::from(moving && mix != 0) {
            let slot = &mut self.cache[(base + i) % 2];
            let wanted = moving.then_some(left + i);
            if wanted.is_some() && slot.step == wanted {
                continue;
            }
            slot.step = wanted;
            let offset = wanted.map_or(shift, |s| s as f64 / SUBPIXELS);
            rasterize(
                &mut slot.mask,
                &self.samples,
                self.old_scale,
                self.scale,
                speed,
                offset,
                ease,
            );
        }
        let step_to_blend = (moving && mix != 0).then_some(left);
        let incremental = step_to_blend.is_some() && self.blend_step == step_to_blend;
        self.blend_step = step_to_blend;
        let palette = self.palette.as_ref().unwrap();
        let mut changed = false;
        for (index, colors) in palette.iter().enumerate() {
            let a = &self.cache[base].mask[index];
            let b = &self.cache[1 - base].mask[index];
            for row in 0..H {
                let start = (TOP + STEP * index + row) * stride + LEFT;
                let line = &mut pixels[start..start + W];
                let src = row * W..(row + 1) * W;
                // Most four-pixel groups are just the card background. Skip
                // their blending, including the second mask during easing.
                let blocks = line.as_chunks_mut::<4>().0;
                let left = a[src.clone()].as_chunks::<4>().0;
                let right = b[src].as_chunks::<4>().0;
                let groups = &mut self.groups[index][row];
                if incremental {
                    let mut remaining = *groups;
                    while remaining != 0 {
                        let j = remaining.trailing_zeros() as usize;
                        remaining &= remaining - 1;
                        changed |= blend(&mut blocks[j], &left[j], &right[j], mix, colors);
                    }
                    continue;
                }
                *groups = 0;
                for (j, ((px, x), y)) in blocks.iter_mut().zip(left).zip(right).enumerate() {
                    if *x == [0; 4] && (mix == 0 || *y == [0; 4]) {
                        if *px != [bg; 4] {
                            *px = [bg; 4];
                            changed = true;
                        }
                        continue;
                    }
                    if x != y {
                        *groups |= 1 << j;
                    }
                    changed |= blend(px, x, y, mix, colors);
                }
            }
        }
        changed
    }
}

#[inline]
fn blend(px: &mut [u32; 4], x: &[u8; 4], y: &[u8; 4], mix: u16, colors: &[u32; 256]) -> bool {
    let mut changed = false;
    for i in 0..4 {
        let amount = (u16::from(x[i]) * (256 - mix) + u16::from(y[i]) * mix + 128) >> 8;
        let next = colors[amount as usize];
        changed |= px[i] != next;
        px[i] = next;
    }
    changed
}

fn rasterize(
    mask: &mut Mask,
    data: &Samples,
    old: [f64; 4],
    scale: [f64; 4],
    speed: f64,
    shift: f64,
    ease: f64,
) {
    mask.fill([0; W * H]);
    let last = data.back().unwrap();
    let mut previous: Option<(&Sample, f32, [f32; 4])> = None;
    for point in data {
        let age = last.time.duration_since(point.time).as_secs_f64();
        let x = (2. + SPAN - shift - age * speed) as f32;
        let mut ys = std::array::from_fn(|i| {
            let to = (point.values[i] / scale[i]).min(1.);
            let from = (point.values[i] / old[i]).min(1.);
            (17. - 15. * (from + (to - from) * ease)) as f32
        });
        if let Some((prior, px, py)) = previous
            && point.time.duration_since(prior.time) <= prior.poll.chart_gap()
        {
            for i in 0..4 {
                if point.time == last.time {
                    ys[i] = py[i] + (ys[i] - py[i]) * ease as f32;
                }
                stroke(&mut mask[i], (px, py[i]), (x, ys[i]));
            }
        }
        previous = Some((point, x, ys));
    }
    if let Some((_, x, ys)) = previous {
        let hold = (last.poll.period().as_secs_f64() * speed) as f32;
        for (row, y) in mask.iter_mut().zip(ys) {
            stroke(row, (x, y), ((x + hold).min(105.), y));
        }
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
    use crate::{PollInterval, Series};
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
    fn the_same_trend_fills_the_chart_at_every_poll_interval() {
        let start = Instant::now();
        let mut reference = None;
        for seconds in PollInterval::CHOICES {
            let poll = PollInterval::new(seconds).unwrap();
            let mut series = Series::default();
            for i in 0..=25 {
                series.push_sample(Sample {
                    time: start + poll.period() * i,
                    values: [if i % 2 == 0 { 20. } else { 80. }; 4],
                    poll,
                });
            }
            let samples = series.chart_samples();
            assert_eq!(samples.len(), 21);
            assert_eq!(samples[0].time, start + poll.period() * 5);
            let mut chart = Chart::default();
            chart.set_samples(samples);
            let now = chart.latest().time + poll.period() / 2;
            let mut buffer = vec![0; 282 * 150];
            chart.draw(now, &mut buffer, 282, 0, COLORS);
            // Halfway to the next reading, the peak 10 intervals back is at x=51.
            assert_ne!(buffer[(TOP + 5) * 282 + LEFT + 51], 0);
            if let Some(expected) = &reference {
                assert!(expected == &buffer, "unexpected chart at {seconds}s");
            } else {
                reference = Some(buffer);
            }
        }
    }

    #[test]
    fn changing_poll_reuses_bounded_history_and_keeps_the_crossing_segment() {
        let mut series = Series::default();
        let start = Instant::now();
        let sample = |secs, interval| Sample {
            time: start + Duration::from_secs(secs),
            values: [secs as f64; 4],
            poll: PollInterval::new(interval).unwrap(),
        };
        for i in 0..=1300 {
            series.push_sample(sample(i, 1));
        }
        assert_eq!(series.points.len(), 1201);
        assert_eq!(series.chart_samples().len(), 21);
        series.push_sample(sample(1301, 60));
        let wide = series.chart_samples();
        assert_eq!(wide.len(), 1201);
        assert_eq!(wide[0].time, sample(101, 1).time);
        assert_eq!(wide[0].poll.seconds(), 1);
        series.push_sample(sample(1361, 60));
        series.push_sample(sample(1364, 3));
        let narrow = series.chart_samples();
        assert_eq!(narrow.len(), 3);
        assert_eq!(narrow[0].time, sample(1301, 60).time);
        assert_eq!(narrow[0].poll.seconds(), 60);
        assert_eq!(narrow[2].poll.seconds(), 3);
    }

    #[test]
    fn long_running_sessions_reclaim_history_after_the_poll_interval_increases() {
        let mut series = Series::default();
        let start = Instant::now();
        let precise = [12.345678901, 65.1, 123456789.1, 1. / 3.];
        let sample = |sec, poll| Sample {
            time: start + Duration::from_secs(sec),
            values: precise,
            poll: PollInterval::new(poll).unwrap(),
        };
        for sec in 0..=3600 {
            series.push_sample(sample(sec, 1));
        }
        assert_eq!(series.points.len(), 1201);
        assert!(series.points.capacity() <= 1240);
        for i in 1..=21 {
            series.push_sample(sample(3600 + i * 60, 60));
        }
        let data = series.chart_samples();
        assert_eq!(data.len(), 21);
        assert_eq!(data[0].time, start + Duration::from_secs(3660));
        assert_eq!(data[20].values, precise);
        assert!(series.points.capacity() < 128);
    }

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
        assert_eq!(chart.latest().values, [85.; 4]);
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
    fn cached_scroll_matches_a_fresh_chart_across_skips_and_replacements() {
        let start = Instant::now();
        let mut chart = Chart::default();
        let mut actual = vec![0; 282 * 150];
        for value in [10., 90.] {
            let data: Samples = (0..=20)
                .map(|n| {
                    point(
                        start + Duration::from_secs(3 * n),
                        if n % 2 == 0 { value } else { 45. },
                    )
                })
                .collect();
            chart.set_samples(data.clone());
            for ms in [320, 333, 480, 1050, 2100, 2222, 4600] {
                let time = chart.latest().time + Duration::from_millis(ms);
                let mut fresh = Chart::default();
                let mut expected = vec![0; 282 * 150];
                fresh.set_samples(data.clone());
                fresh.draw(time, &mut expected, 282, 0x90606060, COLORS);
                chart.draw(time, &mut actual, 282, 0x90606060, COLORS);
                assert!(actual == expected);
                assert!(!chart.draw(time, &mut actual, 282, 0x90606060, COLORS));
                // A disk or header refresh can clear the backing surface mid-step.
                actual.fill(0);
                chart.invalidate();
                chart.draw(time, &mut actual, 282, 0x90606060, COLORS);
                assert!(actual == expected);
            }
        }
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
            assert_eq!(chart.latest().values[0], 100.);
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
