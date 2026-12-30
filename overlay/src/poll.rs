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
