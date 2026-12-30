// Requests travel on the monitor's existing SSH pipe. A single pointer can
// only watch one row at a time, including across detached windows.
use super::*;
use std::sync::{OnceLock, Weak};

pub const OPTIONS: [(&str, &str); 2] = [
    ("showCpuTop", "CPU Top 5 on hover"),
    ("showRamTop", "RAM Top 5 on hover"),
];

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct Options([bool; 2]);

impl Options {
    pub fn for_host(value: &Value) -> Self {
        Self(OPTIONS.map(|(id, _)| value[id] == true))
    }

    pub fn enabled(self, metric: Metric) -> bool {
        self.0[metric as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Metric {
    Cpu,
    Ram,
}

impl Metric {
    pub fn tick(self) -> &'static [u8] {
        match self {
            Self::Cpu => b"pc\n",
            Self::Ram => b"pm\n",
        }
    }

    // Ignore the gap between the two chart rectangles.
    #[cfg(any(windows, test))]
    pub fn hit(self, y: i32) -> bool {
        let center = 42 + 22 * self as i32;
        (center - 10..center + 10).contains(&y)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Entry {
    pub pid: u32,
    pub name: String,
    pub usage: String,
}

pub type Rows = Arc<Vec<Entry>>;

pub fn parse(lines: &[String]) -> Rows {
    let mut rows = vec![];
    for line in lines {
        let Some(raw) = line.strip_prefix("P ") else {
            continue;
        };
        let mut parts = raw.splitn(3, ' ');
        let Some(pid) = parts
            .next()
            .and_then(|p| p.parse::<u32>().ok())
            .filter(|&p| p > 0)
        else {
            continue;
        };
        let Some(pct) = parts
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| (0.0..1e8).contains(v))
        else {
            continue;
        };
        let name = parts.next().unwrap_or("").trim();
        if name.is_empty() || name.len() > 128 || name.contains(char::is_control) {
            continue;
        }
        rows.push(Entry {
            pid,
            name: name.into(),
            usage: if pct > 0. && pct < 0.01 {
                "<0.01%".into()
            } else if pct > 0. && pct < 1. {
                format!("{pct:.2}%")
            } else {
                format!("{pct:.1}%")
            },
        });
        if rows.len() == 5 {
            break;
        }
    }
    Arc::new(rows)
}

// The cache belongs to one SSH worker, never to a window or a profile name.
#[derive(Clone)]
pub struct Report {
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub rows: Rows,
    pub expires: Instant,
}

#[derive(Default)]
pub struct Cache([Option<Report>; 2]);

impl Cache {
    pub fn configure(&mut self, options: Options) {
        for metric in [Metric::Cpu, Metric::Ram] {
            if !options.enabled(metric) {
                self.0[metric as usize] = None;
            }
        }
    }

    pub fn get(&self, metric: Metric, now: Instant) -> Option<Report> {
        self.0[metric as usize]
            .as_ref()
            .filter(|s| now < s.expires)
            .cloned()
    }

    pub fn store(&mut self, metric: Metric, rows: Rows, poll: PollInterval) -> Report {
        let report = Report {
            rows,
            expires: Instant::now() + poll.period().max(Duration::from_secs(3)),
        };
        self.0[metric as usize] = Some(report.clone());
        report
    }
}

pub struct Request {
    pub metric: Metric,
    // Leaving the row drops the sole strong reference, cancelling queued work.
    pub reply: Weak<OnceLock<Report>>,
}

#[cfg(any(windows, test))]
#[derive(Default)]
pub struct Watch {
    pending: Option<(Instant, Arc<OnceLock<Report>>)>,
    latest: Option<Report>,
}

#[cfg(any(windows, test))]
impl Watch {
    pub fn read(
        &mut self,
        metric: Metric,
        now: Instant,
        request: impl FnOnce(Request),
    ) -> Option<Rows> {
        if let Some((sent, reply)) = &self.pending {
            if let Some(result) = reply.get() {
                self.latest = Some(result.clone());
                self.pending = None;
            } else if now.saturating_duration_since(*sent) >= Duration::from_secs(5) {
                self.pending = None;
                self.latest = Some(Report {
                    rows: Rows::default(),
                    expires: now + Duration::from_secs(3),
                });
            }
        }
        if self.pending.is_none() && self.latest.as_ref().is_none_or(|r| now >= r.expires) {
            let reply = Arc::new(OnceLock::new());
            request(Request {
                metric,
                reply: Arc::downgrade(&reply),
            });
            self.pending = Some((now, reply));
        }
        self.latest.as_ref().map(|s| s.rows.clone())
    }

    pub fn example(&mut self, metric: Metric, now: Instant) -> Rows {
        self.latest
            .get_or_insert_with(|| Report {
                rows: parse(
                    &match metric {
                        Metric::Cpu => [
                            "P 1251 43.7 postgres",
                            "P 329 24.2 node",
                            "P 137 10.3 nginx",
                            "P 844 3.5 redis-server",
                            "P 92 1.1 sshd",
                        ],
                        Metric::Ram => [
                            "P 329 16.5 node",
                            "P 1251 11.3 postgres",
                            "P 844 8.1 redis-server",
                            "P 137 1.3 nginx",
                            "P 92 0.2 sshd",
                        ],
                    }
                    .map(str::to_owned),
                ),
                expires: now,
            })
            .rows
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Metric::*;

    #[test]
    fn separate_hit_areas_and_opt_in_flags() {
        for (i, metric) in [Cpu, Ram].into_iter().enumerate() {
            let mut cfg = json!({});
            assert!(!Options::for_host(&cfg).enabled(metric));
            let id = OPTIONS[i].0;
            cfg[id] = json!("true");
            assert!(!Options::for_host(&cfg).enabled(metric));
            cfg[id] = json!(true);
            assert!(Options::for_host(&cfg).enabled(metric));
            assert!(!Options::for_host(&cfg).enabled([Ram, Cpu][i]));
            let center = 42 + 22 * i as i32;
            assert!(metric.hit(center) && metric.hit(center - 10) && metric.hit(center + 9));
            assert!(!metric.hit(center + 10) && !metric.hit(center - 11));
        }
    }

    #[test]
    fn reject_broken_rows_and_bound_the_list() {
        let rows = parse(
            &[
                "P 0 1 idle",
                "P 4 NaN nope",
                "P 4 -1 nope",
                "P 4 1 bad\0name",
                "P 4 8 ",
                "P 321 163.2 worker (pool)",
                "P 1 0.004 init",
                "P 8 0.0 test",
                "P 9 0.23 t",
                "P 15 0 a",
                "P 16 0 b",
            ]
            .map(String::from),
        );
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].pid, 321);
        assert_eq!(rows[0].usage, "163.2%");
        assert_eq!(rows[0].name, "worker (pool)");
        assert_eq!(rows[1].usage, "<0.01%");
        assert_eq!(rows[2].usage, "0.0%");
        assert_eq!(rows[3].usage, "0.23%");
    }

    #[test]
    fn dwell_reuses_results_and_cancels_pending_work() {
        let mut watch = Watch::default();
        let mut cache = Cache::default();
        let now = Instant::now();
        let mut pending = None;
        assert!(watch.read(Cpu, now, |q| pending = Some(q)).is_none());
        let pending = pending.unwrap();
        assert_eq!(pending.metric, Cpu);
        for _ in 0..60 {
            assert!(watch.read(Cpu, now, |_| panic!("duplicate")).is_none());
        }
        let mut preview = Watch::default();
        let rows = preview.example(Cpu, now);
        let report = cache.store(Cpu, rows.clone(), PollInterval::new(1).unwrap());
        assert!(report.expires >= now + Duration::from_secs(3));
        assert!(cache.get(Ram, now).is_none());
        let expired = report.expires;
        assert!(pending.reply.upgrade().unwrap().set(report).is_ok());
        let shown = watch.read(Cpu, now, |_| panic!("duplicate")).unwrap();
        assert!(Arc::ptr_eq(&rows, &shown));
        let mut update = None;
        watch.read(Cpu, expired, |q| update = Some(q));
        drop(watch);
        assert!(update.unwrap().reply.upgrade().is_none());
        assert!(cache.get(Cpu, expired).is_none());
        assert!(cache.get(Cpu, now).is_some());
        cache.configure(Options::default());
        assert!(cache.get(Cpu, now).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn script_only_sends_process_rows_on_explicit_requests() {
        use std::process::{Command, Stdio};
        let mut child = Command::new("sh")
            .args(["-c", include_str!("sample.sh")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"\npc\npm\nbl\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        let out = String::from_utf8(result.stdout).unwrap();
        let frames = out.split_terminator("END\n").collect::<Vec<_>>();
        assert_eq!(frames.len(), 4);
        for i in [0, 3] {
            assert!(frames[i].starts_with("C "));
            assert!(!frames[i].lines().any(|l| l.starts_with("P ")));
        }
        for i in [1, 2] {
            let lines = frames[i].lines().map(str::to_owned).collect::<Vec<_>>();
            assert!((1..=5).contains(&lines.len()));
            assert_eq!(parse(&lines).len(), lines.len());
            let values = lines
                .iter()
                .map(|l| l.split(' ').nth(2).unwrap().parse::<f64>().unwrap())
                .collect::<Vec<_>>();
            assert!(values.windows(2).all(|pair| pair[0] >= pair[1]));
        }
    }
}
