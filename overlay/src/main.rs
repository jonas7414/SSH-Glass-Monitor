use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{self, BufRead, Read, Write},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
mod identity;
mod sampler;
mod settings;
#[cfg(windows)]
mod win;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Key {
    node: String,
    connection: String,
    session: String,
}
#[derive(Default)]
struct Series {
    prev: Option<[f64; 5]>,
    points: VecDeque<(Instant, [f64; 4])>,
    disk: String,
}
impl Series {
    fn update(&mut self, lines: &[String], mount: &str) -> Option<()> {
        let mut a = HashMap::new();
        let mut disk = "—";
        for line in lines {
            let mut parts = line.splitn(3, ' ');
            let tag = parts.next()?;
            if tag == "D" {
                let pct = parts.next()?;
                if parts.next() == Some(mount) {
                    disk = pct;
                }
                continue;
            }
            a.insert(
                tag,
                parts
                    .map(|x| x.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.))
                    .collect::<Option<Vec<_>>>()?,
            );
        }
        let pair = |k| -> Option<(f64, f64)> {
            let p = a.get(k)?;
            Some((*p.first()?, *p.get(1)?))
        };
        let (total, idle) = pair("C")?;
        let (mem, free) = pair("M")?;
        let (rx, tx) = pair("N")?;
        let t = *a.get("T")?.first()?;
        if mem <= 0. || free > mem {
            return None;
        }
        self.disk = format!("{mount}  {disk}");
        let prev = self.prev.replace([total, idle, rx, tx, t])?;
        let dt = t - prev[4];
        let ticks = total - prev[0];
        if dt <= 0. || dt > 15. || ticks <= 0. || idle < prev[1] || rx < prev[2] || tx < prev[3] {
            self.points.clear();
            return None;
        }
        let now = Instant::now();
        self.points.push_back((
            now,
            [
                (100. * (1. - (idle - prev[1]) / ticks)).clamp(0., 100.),
                100. * (1. - free / mem),
                (rx - prev[2]) / dt,
                (tx - prev[3]) / dt,
            ],
        ));
        self.points
            .retain(|(time, _)| time.elapsed().as_secs() <= 60);
        Some(())
    }
}
type Shared = Arc<Mutex<State>>;
#[derive(Default)]
struct State {
    visible: HashSet<String>,
    targets: HashMap<String, Key>,
    stats: HashMap<Key, Series>,
    alpha: u8,
}
fn resolve(tree: &Value) -> HashMap<String, Key> {
    let mut valid = HashMap::new();
    let mut seen = HashSet::new();
    for n in tree.as_array().into_iter().flatten() {
        let Some(title) = n["label"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if !seen.insert(title) {
            valid.remove(title);
            continue;
        }
        if n["connectionState"] != "active" || n["terminalIds"].as_array().map(Vec::len) != Some(1)
        {
            continue;
        }
        if let (Some(node), Some(connection), Some(session)) = (
            n["id"].as_str(),
            n["connectionId"].as_str(),
            n["terminalIds"][0].as_str(),
        ) {
            valid.insert(
                title.to_owned(),
                Key {
                    node: node.into(),
                    connection: connection.into(),
                    session: session.into(),
                },
            );
        }
    }
    valid
}
fn emit(id: Option<&str>, payload: Value) -> io::Result<()> {
    let mut w = io::stdout().lock();
    writeln!(
        w,
        "{}",
        json!({"protocolVersion":1,"requestId":id,"payload":payload})
    )?;
    w.flush()
}
fn run() -> io::Result<()> {
    let shared = Shared::default();
    let (tx, rx) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut b = Vec::new();
            if input
                .by_ref()
                .take(1048577)
                .read_until(b'\n', &mut b)
                .is_err()
                || b.len() > 1048576
                || b.last() != Some(&b'\n')
            {
                break;
            }
            let Ok(v) = serde_json::from_slice::<Value>(&b) else {
                break;
            };
            if tx.send(v).is_err() {
                break;
            }
        }
    });
    let mut active = false;
    let mut ui = settings::Settings::default();
    let mut next = Instant::now();
    let mut seq = 0u64;
    let mut workers = HashMap::new();
    let mut tree_id = String::new();
    loop {
        if active && Instant::now() >= next {
            seq += 1;

            tree_id = format!("tree-{seq}");
            emit(
                None,
                json!({"type":"callHostApi","requestId":tree_id,"namespace":"sessions","method":"getTree","args":{}}),
            )?;
            next = Instant::now() + Duration::from_secs(2);
        }
        let v = match rx.recv_timeout(if active {
            next.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(60)
        }) {
            Ok(v) => v,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => return Ok(()),
        };
        let p = &v["payload"];
        let Some(id) = p["requestId"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if v["protocolVersion"] != 1 || v["requestId"] != id {
            continue;
        }
        if let Some(r) = p.get("result") {
            if !active {
                continue;
            }
            if id == tree_id {
                tree_id.clear();
                let tree = if r["status"] == "ok" {
                    &r["value"]
                } else {
                    &Value::Null
                };
                ui.refresh(tree)?;
                sampler::sync(&shared, &mut workers, tree, &ui.saved);
            } else {
                ui.response(id, r)?;
            }
            continue;
        }
        if p["type"] == "hostCallProgress" {
            continue;
        }
        let k = &p["kind"];
        let cmd = k["type"].as_str().unwrap_or("");
        let reply = match cmd {
            "activate"
                if !active
                    && k["manifest"]["id"] == "io.github.oxide-hud"
                    && ["sessions.read", "ui.write", "plugin.settings.write"]
                        .iter()
                        .all(|cap| {
                            k["permissions"]["capabilities"]
                                .as_array()
                                .is_some_and(|a| a.iter().any(|v| v == cap))
                        }) =>
            {
                active = true;
                ui.start()?;
                #[cfg(windows)]
                win::start(shared.clone());
                next = Instant::now() + Duration::from_millis(500);
                emit(None, json!({"type":"runtimeReady"}))?;
                json!({"activated":true})
            }
            "health" => json!({"ok":active}),
            "sendEvent" if active => {
                ui.event(&k["event"])?;
                json!({"received":k["event"]["name"]})
            }
            "kill" | "deactivate" => json!({"stopped":true}),
            _ => {
                emit(
                    Some(id),
                    json!({"requestId":id,"result":{"status":"error","error":{"code":"request_rejected","message":"Invalid request or missing permissions","recoverable":true}}}),
                )?;
                continue;
            }
        };
        emit(
            Some(id),
            json!({"requestId":id,"result":{"status":"ok","value":reply}}),
        )?;
        if matches!(cmd, "kill" | "deactivate") {
            return Ok(());
        }
    }
}
fn main() -> io::Result<()> {
    run()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn node(id: &str, name: &str) -> Value {
        json!({"id":id,"connectionId":id,"connectionState":"active","label":name,"terminalIds":[id]})
    }
    #[test]
    fn mapping() {
        let a = node("1", "a");
        let b = node("2", "b");
        assert_eq!(resolve(&json!([a, b]))["a"].session, "1");
        assert_eq!(resolve(&json!([b, a]))["b"].session, "2");
        assert!(resolve(&json!([a, node("3", "a")])).is_empty());
        let mut split = a.clone();
        split["terminalIds"] = json!(["1", "2"]);
        let mut lost = b.clone();
        lost["connectionState"] = json!("error");
        assert!(resolve(&json!([lost, split])).is_empty());
    }
    fn read(s: &mut Series, c: &str, n: &str, t: &str, m: &str) {
        s.update(
            &[
                c.into(),
                "M 100 25".into(),
                n.into(),
                t.into(),
                "D 84% /backup pool".into(),
            ],
            m,
        );
    }
    #[test]
    fn sessions_and_rates() {
        let mut a = Series::default();
        let mut b = Series::default();
        for s in [&mut a, &mut b] {
            read(s, "C 100 30", "N 200 100", "T 12", "/");
        }
        read(&mut a, "C 200 100", "N 500 160", "T 15", "/backup pool");
        read(&mut b, "C 200 70", "N 800 100", "T 15", "/");
        assert_eq!(a.disk, "/backup pool  84%");
        assert_eq!(b.disk, "/  —");
        assert_eq!(a.points[0].1[2], 100.);
        assert_eq!(b.points[0].1, [60., 75., 200., 0.]);
        read(&mut a, "C 5 1", "N 1 0", "T 2", "/");
        assert!(a.points.is_empty());
        assert_eq!(b.points.len(), 1);
    }
}
