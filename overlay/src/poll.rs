use serde_json::Value;
use std::time::Duration;

/// The setting is expressed in seconds and never interpolated into a shell command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PollInterval(u64);

impl Default for PollInterval {
    fn default() -> Self {
        Self(3)
    }
}

impl PollInterval {
    pub const CHOICES: [u64; 8] = [1, 2, 3, 5, 10, 15, 30, 60];
    // Keep enough history to switch to the slowest setting without losing data.
    pub const MAX_HISTORY: Duration = Self(Self::CHOICES[Self::CHOICES.len() - 1]).chart_window();

    pub fn new(seconds: u64) -> Option<Self> {
        Self::CHOICES.contains(&seconds).then_some(Self(seconds))
    }

    pub fn for_host(config: &Value) -> Self {
        config["pollSeconds"]
            .as_u64()
            .and_then(Self::new)
            .unwrap_or_default()
    }

    pub fn seconds(self) -> u64 {
        self.0
    }

    pub fn period(self) -> Duration {
        Duration::from_secs(self.0)
    }

    pub const fn chart_window(self) -> Duration {
        Duration::from_secs(self.0 * 20)
    }

    #[cfg(any(windows, test))]
    pub fn chart_label(self) -> String {
        let secs = self.chart_window().as_secs();
        match (secs / 60, secs % 60) {
            (0, s) => format!("{s}s"),
            (m, 0) => format!("{m}m"),
            (m, s) => format!("{m}m{s}s"),
        }
    }

    // Allow for network and sampling latency beyond the expected wait.
    // Preserve the original 8/10/15/16 second limits at the default interval.
    #[cfg(any(windows, test))]
    pub fn chart_gap(self) -> Duration {
        self.period() + Duration::from_secs(5)
    }

    #[cfg(any(windows, test))]
    pub fn stale_after(self) -> Duration {
        self.period() + Duration::from_secs(7)
    }

    pub fn counter_gap(self) -> Duration {
        self.period() + Duration::from_secs(12)
    }

    pub fn worker_timeout(self) -> Duration {
        self.period() + Duration::from_secs(13)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_or_invalid_intervals_keep_the_default() {
        assert_eq!(PollInterval::for_host(&json!({})).seconds(), 3);
        for bad in [
            json!(0),
            json!(-1),
            json!(1.5),
            json!(61),
            json!("2"),
            json!(null),
        ] {
            assert_eq!(
                PollInterval::for_host(&json!({"pollSeconds":bad})).seconds(),
                3
            );
        }
    }

    #[test]
    fn chart_windows_cover_twenty_intervals_with_exact_labels() {
        let labels = ["20s", "40s", "1m", "1m40s", "3m20s", "5m", "10m", "20m"];
        assert_eq!(labels.len(), PollInterval::CHOICES.len());
        for (seconds, label) in PollInterval::CHOICES.into_iter().zip(labels) {
            let poll = PollInterval::new(seconds).unwrap();
            assert_eq!(poll.chart_window(), poll.period() * 20);
            assert_eq!(poll.chart_label(), label);
            assert!(poll.chart_window() <= PollInterval::MAX_HISTORY);
        }
        assert_eq!(PollInterval::MAX_HISTORY, Duration::from_secs(1200));
    }

    #[test]
    fn healthy_samples_always_arrive_before_timeouts() {
        for seconds in PollInterval::CHOICES {
            let poll = PollInterval::for_host(&json!({"pollSeconds": seconds}));
            assert_eq!(poll.seconds(), seconds);
            assert!(poll.period() < poll.chart_gap());
            assert!(poll.chart_gap() < poll.stale_after());
            assert!(poll.stale_after() < poll.counter_gap());
            assert!(poll.counter_gap() < poll.worker_timeout());
        }
    }
}
