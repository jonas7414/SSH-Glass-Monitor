use serde_json::Value;
use std::{net::IpAddr, sync::Arc};

pub const OPTIONS: [(&str, &str); 3] = [
    ("showUptime", "Uptime and boot time"),
    ("showLoad", "Load average · 1 / 5 / 15 min"),
    ("showUsers", "Logged-in users"),
];
// Keep in sync with the limit in sample.sh.
pub const MAX_LOGINS: usize = 128;

#[derive(Default, Clone)]
pub struct Details {
    pub rows: Vec<(&'static str, String)>,
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    // Only the Windows HUD shows login details.
    pub logins: Option<Arc<Logins>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Logins {
    pub entries: Vec<Login>,
    pub total: usize,
}

#[cfg(any(windows, test))]
impl Logins {
    const PER_PAGE: usize = 3;

    pub fn pages(&self) -> usize {
        self.entries.len().div_ceil(Self::PER_PAGE).max(1)
    }

    pub fn page(&self, seconds: u64) -> usize {
        (seconds / 6) as usize % self.pages()
    }

    pub fn visible(&self, page: usize) -> &[Login] {
        let start = page * Self::PER_PAGE;
        &self.entries[start..self.entries.len().min(start + Self::PER_PAGE)]
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Login {
    pub account: String,
    pub ip: Option<IpAddr>,
    pub time: Option<String>,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Fields {
    uptime: bool,
    load: bool,
    users: bool,
}

impl Fields {
    pub fn for_host(host: &Value) -> Self {
        Self {
            uptime: host["showUptime"] == true,
            load: host["showLoad"] == true,
            users: host["showUsers"] == true,
        }
    }

    // The only bytes sent to the fixed script are these flags and a newline.
    pub fn tick(self) -> &'static [u8] {
        match (self.uptime, self.load, self.users) {
            (false, false, false) => b"\n",
            (true, false, false) => b"b\n",
            (false, true, false) => b"l\n",
            (false, false, true) => b"u\n",
            (true, true, false) => b"bl\n",
            (true, false, true) => b"bu\n",
            (false, true, true) => b"lu\n",
            (true, true, true) => b"blu\n",
        }
    }

    pub fn read(self, lines: &[String]) -> Details {
        let read = |tag: &str| lines.iter().find_map(|line| line.strip_prefix(tag));
        let mut rows = vec![];
        let mut push = |name, value: Option<String>| {
            rows.push((name, value.unwrap_or_else(|| "—".into())));
        };
        if self.uptime {
            push("Uptime", read("T ").and_then(uptime));
            push(
                "Boot",
                read("B ")
                    .filter(|s| {
                        s.len() == 22
                            && s.bytes()
                                .all(|c| c.is_ascii_digit() || b" -+:".contains(&c))
                    })
                    .map(str::to_owned),
            );
        }
        if self.load {
            push("Load avg", read("L ").and_then(load));
        }
        let mut logins = None;
        if self.users {
            let counts = read("U ").and_then(counts);
            push("Users", counts.map(|(users, _)| users.to_string()));
            if let Some((_, total)) = counts {
                let entries = lines
                    .iter()
                    .filter_map(|s| s.strip_prefix("A ").and_then(login))
                    .take(total.min(MAX_LOGINS))
                    .collect();
                logins = Some(Arc::new(Logins { entries, total }));
            }
        }
        Details { rows, logins }
    }

    pub fn example(self) -> Details {
        self.read(
            &[
                "T 1052280",
                "B 2026-01-08 09:30 +0800",
                "L 0.42 0.36 0.28",
                "A alex 2026-01-20 09:10 (192.0.2.24)",
                "A sam 2026-01-20 10:45 (2001:db8::18)",
                "U 2 2",
            ]
            .map(str::to_owned),
        )
    }
}

fn uptime(raw: &str) -> Option<String> {
    let seconds = raw.parse::<f64>().ok()?;
    if !seconds.is_finite() || seconds < 0. {
        return None;
    }
    let s = seconds as u64;
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    Some(if d > 0 {
        format!("{d}d {h:02}h {m:02}m")
    } else if h > 0 {
        format!("{h}h {m:02}m")
    } else {
        format!("{m}m {:02}s", s % 60)
    })
}

fn load(raw: &str) -> Option<String> {
    let mut values = raw.split_ascii_whitespace();
    let mut next = || {
        values
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|x| (0.0..1e7).contains(x))
    };
    Some(format!("{:.2}  {:.2}  {:.2}", next()?, next()?, next()?))
}

fn counts(raw: &str) -> Option<(usize, usize)> {
    let (users, total) = raw.split_once(' ')?;
    let (users, total) = (users.parse().ok()?, total.parse().ok()?);
    (users <= total && (users == 0) == (total == 0)).then_some((users, total))
}

fn login(raw: &str) -> Option<Login> {
    let mut fields = raw.split_ascii_whitespace();
    let account = fields.next()?;
    if account.len() > 128 || account.chars().any(char::is_control) {
        return None;
    }
    // GNU who uses "(address)". BusyBox may use a bare address. Avoid
    // resolving hostnames or confusing a local X display with an IP.
    let rest: Vec<_> = fields.collect();
    let ip = rest
        .last()
        .and_then(|s| s.trim_matches(['(', ')', '[', ']']).parse().ok());
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let clock =
        |s: &str| (s.len() == 5 || s.len() == 8) && s.split(':').all(|v| v.len() == 2 && digits(v));
    let month_day = |month: &str, day: &str| {
        month.len() == 3
            && month.bytes().all(|c| c.is_ascii_alphabetic())
            && day.len() <= 2
            && digits(day)
    };
    let time = match rest.as_slice() {
        [date, hm, ..]
            if date.len() == 10
                && date.split('-').count() == 3
                && date.split('-').all(digits)
                && clock(hm) =>
        {
            Some(format!("{date} {hm}"))
        }
        // Hosts without C.UTF-8 can fall back to the C locale, which omits the year.
        [month, day, hm, ..] if month_day(month, day) && clock(hm) => {
            Some(format!("{month} {day} {hm}"))
        }
        // BusyBox includes idle time before the login month.
        [_, month, day, hms, year, ..]
            if month_day(month, day) && clock(hms) && year.len() == 4 && digits(year) =>
        {
            Some(format!("{month} {day} {hms} {year}"))
        }
        _ => None,
    };
    Some(Login {
        account: account.into(),
        ip,
        time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_combination_requests_only_the_enabled_fields() {
        let default = Fields::for_host(&json!({"showUsers":"yes","showLoad":1}));
        assert_eq!(default, Fields::default());
        for mask in 0..8 {
            let mut host = json!({});
            let mut request = String::new();
            let mut labels = vec![];
            for (index, (id, _)) in OPTIONS.iter().enumerate() {
                if mask & (1 << index) != 0 {
                    host[*id] = json!(true);
                    request.push(['b', 'l', 'u'][index]);
                    match index {
                        0 => labels.extend(["Uptime", "Boot"]),
                        1 => labels.push("Load avg"),
                        _ => labels.push("Users"),
                    }
                }
            }
            request.push('\n');
            let fields = Fields::for_host(&host);
            assert_eq!(fields.tick(), request.as_bytes());
            assert_eq!(
                fields
                    .example()
                    .rows
                    .iter()
                    .map(|r| r.0)
                    .collect::<Vec<_>>(),
                labels
            );
        }
    }

    #[test]
    fn missing_or_invalid_fields_keep_their_space() {
        let all = Fields {
            uptime: true,
            load: true,
            users: true,
        };
        let bad = ["T -3", "B invalid", "L 0.2 NaN 1.1", "U 2 dev"].map(String::from);
        for lines in [&bad[..], &[]] {
            let rows = all.read(lines).rows;
            assert_eq!(rows.len(), 4);
            assert!(rows.iter().all(|(_, text)| text == "—"));
        }
        assert_eq!(uptime("59.8").unwrap(), "0m 59s");
        assert_eq!(uptime("3700.3").unwrap(), "1h 01m");
        assert_eq!(uptime("86400").unwrap(), "1d 00h 00m");
        assert_eq!(load("2.1 4 0.15").unwrap(), "2.10  4.00  0.15");
        assert_eq!(counts("0 0"), Some((0, 0)));
        assert_eq!(counts("4 2"), None);
    }

    #[test]
    fn distinct_count_stays_compact_while_each_login_is_available() {
        let f = Fields::for_host(&json!({"showUsers":true}));
        let data = [
            "A alex 2026-03-05 12:01 (192.0.2.123)",
            "A alex 2026-03-05 12:03 (2001:db8::4)",
            "A nobody 2026-03-05 12:05",
            "A account-with-a-long-unabridged-name 2026-03-05 12:21 (workstation)",
            "U 3 4",
        ]
        .map(String::from);
        let info = f.read(&data);
        assert_eq!(info.rows, [("Users", "3".into())]);
        let list = info.logins.unwrap();
        assert_eq!(list.pages(), 2);
        assert_eq!(list.visible(list.page(5)).len(), 3);
        assert_eq!(
            list.visible(list.page(6))[0].account,
            "account-with-a-long-unabridged-name"
        );
        assert_eq!(list.page(12), 0);
        assert_eq!(list.entries[0].ip.unwrap().to_string(), "192.0.2.123");
        assert_eq!(list.entries[1].ip.unwrap().to_string(), "2001:db8::4");
        assert_eq!(list.entries[1].time.as_deref(), Some("2026-03-05 12:03"));
        assert!(list.entries[2..].iter().all(|e| e.ip.is_none()));
        assert!(Fields::default().read(&data).logins.is_none());
        assert!(f.read(&[]).logins.is_none());
        assert!(
            f.read(&["U 0 0".to_owned()])
                .logins
                .unwrap()
                .visible(0)
                .is_empty()
        );
    }

    #[test]
    fn detail_limit_never_truncates_the_account_count() {
        let total = MAX_LOGINS + 10;
        let mut sample = vec![format!("U {total} {total}")];
        sample.extend((0..total).map(|id| format!("A user{id} 2026-01-01 09:01")));
        let details = Fields::for_host(&json!({"showUsers":true})).read(&sample);
        assert_eq!(details.rows[0].1, total.to_string());
        let logins = details.logins.unwrap();
        assert_eq!(logins.total, total);
        assert_eq!(logins.entries.len(), MAX_LOGINS);
        let pages = (0..logins.pages())
            .flat_map(|page| logins.visible(page))
            .count();
        assert_eq!(pages, MAX_LOGINS);
    }

    #[test]
    fn login_format_variants_and_missing_fields() {
        let gnu = login("alex Jan  5 10:22 (192.0.2.34)").unwrap();
        assert_eq!(gnu.time.as_deref(), Some("Jan 5 10:22"));
        let bb = login("dev 00:01 Jan 8 02:34:05 2026 192.0.2.24").unwrap();
        assert_eq!(bb.time.as_deref(), Some("Jan 8 02:34:05 2026"));
        assert_eq!(bb.ip.unwrap().to_string(), "192.0.2.24");
        let local = login("local ? (:0)").unwrap();
        assert_eq!((local.ip, local.time), (None, None));
        assert!(login("bad\0name").is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_script_avoids_unrequested_logins_and_deduplicates_accounts() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        // Record calls separately because the sampler suppresses who errors.
        let fixture = r#"
            exec 3>&2
            who() {
                echo called >&3
                [ "$tick" = blu ] || return 1
                printf '%s\n' 'alex pts/1 2026-01-01 06:35 (192.0.2.1)' 'alex pts/2 2026-01-02 02:30 (2001:db8::4)' 'sam tty1' 'other pts/3'
            }
        "#;
        let script = format!("{fixture}\n{}", include_str!("sample.sh"));
        let mut child = Command::new("sh")
            .args(["-c", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"\nblu\nu\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        let out = String::from_utf8(result.stdout).unwrap();
        let frames: Vec<_> = out.split_terminator("END\n").collect();
        assert_eq!(frames.len(), 3);
        let extras = |s: &str| {
            s.lines()
                .filter(|l| ["B ", "L ", "U "].iter().any(|t| l.starts_with(t)))
                .count()
        };
        assert_eq!(extras(frames[0]), 0);
        assert_eq!(extras(frames[1]), 3);
        assert!(frames[1].lines().any(|s| s == "U 3 4"));
        assert!(frames[1].contains("A alex 2026-01-01 06:35 (192.0.2.1)"));
        assert!(frames[1].contains("A alex 2026-01-02 02:30 (2001:db8::4)"));
        assert!(!frames[0].contains("A "));
        assert!(!frames[2].contains("A "));
        assert!(!out.contains("pts/1"));
        assert_eq!(extras(frames[2]), 0);
        assert_eq!(
            String::from_utf8(result.stderr)
                .unwrap()
                .matches("called")
                .count(),
            2
        );
    }
}
