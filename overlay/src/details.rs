use serde_json::Value;

pub const OPTIONS: [(&str, &str); 3] = [
    ("showUptime", "Uptime and boot time"),
    ("showLoad", "Load average · 1 / 5 / 15 min"),
    ("showUsers", "Logged-in users"),
];
pub type Rows = Vec<(&'static str, String)>;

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

    pub fn rows(self, lines: &[String]) -> Rows {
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
        if self.users {
            push("Users", read("U ").and_then(users));
        }
        rows
    }

    pub fn example(self) -> Rows {
        self.rows(
            &[
                "T 1052280",
                "B 2026-01-08 09:30 +0800",
                "L 0.42 0.36 0.28",
                "U 2 alex sam",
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

fn users(raw: &str) -> Option<String> {
    let mut parts = raw.split_ascii_whitespace();
    let count = parts.next()?.parse::<u32>().ok()?;
    let mut value = count.to_string();
    for i in 0..count.min(2) {
        let name = parts.next()?;
        if name.chars().any(char::is_control) {
            return None;
        }
        value.push_str(if i == 0 { " · " } else { ", " });
        value.push_str(name);
    }
    if count > 2 {
        value.push_str(&format!(" +{}", count - 2));
    }
    Some(value)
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
                fields.example().iter().map(|r| r.0).collect::<Vec<_>>(),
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
            let rows = all.rows(lines);
            assert_eq!(rows.len(), 4);
            assert!(rows.iter().all(|(_, text)| text == "—"));
        }
        assert_eq!(uptime("59.8").unwrap(), "0m 59s");
        assert_eq!(uptime("3700.3").unwrap(), "1h 01m");
        assert_eq!(uptime("86400").unwrap(), "1d 00h 00m");
        assert_eq!(load("2.1 4 0.15").unwrap(), "2.10  4.00  0.15");
        assert_eq!(users("0").unwrap(), "0");
        assert_eq!(users("4 alex sam").unwrap(), "4 · alex, sam +2");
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
                printf '%s\n' 'alex pts/1 (192.0.2.1)' 'alex pts/2' 'sam tty1' 'other pts/3'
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
        assert!(frames[1].lines().any(|s| s == "U 3 alex sam"));
        assert!(!out.contains("192.0.2.1"));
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
