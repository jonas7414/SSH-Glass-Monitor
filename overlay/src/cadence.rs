use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 30);

// Anchor frames to the clock, not to the completion time of the previous paint.
// Don't present a burst of missed frames after a stall or suspend.
pub fn due(next: &mut Instant, now: Instant) -> bool {
    if now < *next {
        return false;
    }
    *next += PERIOD;
    if *next <= now {
        *next = now + PERIOD;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jitter_does_not_accumulate() {
        let start = Instant::now();
        let mut next = start;
        for i in 0..300 {
            let t = start + PERIOD * i + Duration::from_millis((i % 5) as u64);
            assert!(due(&mut next, t));
            assert!(!due(&mut next, t + Duration::from_millis(5)));
        }
        assert!((next - start).abs_diff(Duration::from_secs(10)) < Duration::from_micros(100));
    }
    #[test]
    fn skips_missed_frames() {
        let mut next = Instant::now();
        let t = next + Duration::from_secs(120);
        assert!(due(&mut next, t));
        assert_eq!(next, t + PERIOD);
        assert!(!due(&mut next, t));
    }
}
