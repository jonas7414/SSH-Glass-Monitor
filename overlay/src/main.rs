use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    io::{self, BufRead, Read, Write},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
mod builtin;
#[cfg(any(windows, test))]
mod cadence;
#[cfg(any(windows, test))]
mod chart;
mod details;
mod disk;
use disk::Disk;
mod identity;
mod legacy;
#[cfg(any(windows, test))]
mod meter;
#[cfg(any(windows, test))]
mod placement;
mod poll;
mod processes;
mod route;
use poll::PollInterval;
mod sampler;
mod settings;
mod theme;
use theme::Theme;
mod titles;
#[cfg(windows)]
mod win;

const PLUGIN_ID: &str = "io.github.ssh-glass-monitor";
const TREE_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Default, PartialEq, Eq, Hash, Debug)]
struct Key {
    node: String,
    connection: String,
}
// Keep timing with each point so changing the interval does not reinterpret
// earlier gaps in this session's chart.
#[derive(Clone, Copy)]
struct Sample {
    time: Instant,
    values: [f64; 4],
    poll: PollInterval,
}
// Only past graph coordinates need compact storage. Rate calculations, the
// current readout and the original timestamps keep their full precision.
struct Point {
    time: Instant,
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    values: [f32; 4],
    poll: PollInterval,
}
// Parse the reply on the SSH worker before taking the lock used by every
// other connection and by the animation thread.
struct Reading {
    counters: [f64; 5],
    ram: f64,
    disks: BTreeMap<String, Disk>,
    details: details::Details,
}
impl Reading {
    fn parse(lines: &[String], fields: details::Fields) -> Option<Self> {
        // The protocol has four required counter rows. Parse them directly
        // instead of allocating a hash table and a vector for each tag.
        let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.);
        let pair = |s: &str| {
            let (x, y) = s.split_once(' ')?;
            Some((number(x)?, number(y)?))
        };
        let (mut cpu, mut memory, mut network, mut uptime) = (None, None, None, None);
        let mut disks = BTreeMap::new();
        for line in lines {
            let (tag, row) = line.split_once(' ')?;
            match tag {
                "C" => cpu = Some(pair(row)?),
                "M" => memory = Some(pair(row)?),
                "N" => network = Some(pair(row)?),
                "T" => uptime = Some(number(row)?),
                "D" => {
                    if let Some((mount, disk)) = disk::parse(row) {
                        disks.insert(mount.to_owned(), disk);
                    }
                }
                "B" | "L" | "U" | "A" => {}
                _ => return None,
            }
        }
        let (total, idle) = cpu?;
        let (mem, free) = memory?;
        let (rx, tx) = network?;
        let t = uptime?;
        if mem <= 0. || free > mem {
            return None;
        }
        Some(Self {
            counters: [total, idle, rx, tx, t],
            ram: 100. * (1. - free / mem),
            disks,
            details: fields.read(lines),
        })
    }
}
#[derive(Default)]
struct Series {
    prev: Option<[f64; 5]>,
    points: VecDeque<Point>,
    latest_values: [f64; 4],
    details: details::Details,
    disks: BTreeMap<String, Disk>,
    mount: String,
    choice: Option<String>,
}
impl Series {
    #[cfg(any(windows, test))]
    fn disk(&self) -> (&str, Option<Disk>) {
        // A single remaining mount is displayed without replacing the saved preference.
        if self.disks.len() == 1
            && let Some((path, &disk)) = self.disks.first_key_value()
        {
            return (path, Some(disk));
        }
        (&self.mount, self.disks.get(&self.mount).copied())
    }
    #[cfg(any(windows, test))]
    fn choose(&mut self, mount: String) {
        if self.disks.len() > 1 && self.disks.contains_key(&mount) && self.mount != mount {
            self.mount = mount.clone();
            self.choice = Some(mount);
        }
    }
    #[cfg(test)]
    fn update(
        &mut self,
        lines: &[String],
        poll: PollInterval,
        fields: details::Fields,
    ) -> Option<()> {
        self.apply(Reading::parse(lines, fields)?, poll)
    }

    fn apply(&mut self, reading: Reading, poll: PollInterval) -> Option<()> {
        let [total, idle, rx, tx, t] = reading.counters;
        self.disks = reading.disks;
        let prev = self.prev.replace(reading.counters)?;
        let dt = t - prev[4];
        let ticks = total - prev[0];
        let expected = self.points.back().map_or(poll, |point| point.poll);
        if dt <= 0.
            || dt > expected.counter_gap().as_secs_f64()
            || ticks <= 0.
            || idle < prev[1]
            || rx < prev[2]
            || tx < prev[3]
        {
            self.points.clear();
            return None;
        }
        // Preserve the shared list when only the counters changed. All open
        // cards can then compare the same Arc while the pointer stays still.
        let details = reading.details;
        self.details.rows = details.rows;
        if self.details.logins != details.logins {
            self.details.logins = details.logins;
        }
        self.push_sample(Sample {
            time: Instant::now(),
            poll,
            values: [
                (100. * (1. - (idle - prev[1]) / ticks)).clamp(0., 100.),
                reading.ram,
                (rx - prev[2]) / dt,
                (tx - prev[3]) / dt,
            ],
        });
        Some(())
    }

    fn push_sample(&mut self, sample: Sample) {
        // Trim before inserting so a full buffer never doubles for one tick.
        const BLOCK: usize = 32;
        // Retain one point at or before the left edge for a continuous line.
        while self
            .points
            .get(1)
            .is_some_and(|p| sample.time.duration_since(p.time) >= PollInterval::MAX_HISTORY)
        {
            self.points.pop_front();
        }
        let len = self.points.len();
        if len == self.points.capacity() {
            self.points
                .reserve_exact(if len < BLOCK { 4.max(len) } else { BLOCK });
        } else if self.points.capacity() > (len + BLOCK) * 2 {
            // A switch from fast to slow polling can leave a large allocation.
            self.points.shrink_to(len + BLOCK);
        }
        self.latest_values = sample.values;
        self.points.push_back(Point {
            time: sample.time,
            poll: sample.poll,
            values: sample.values.map(|v| v as f32),
        });
    }

    #[cfg(any(windows, test))]
    fn chart_samples(&self) -> chart::Samples {
        let Some(last) = self.points.back() else {
            return chart::Samples::new();
        };
        let window = last.poll.chart_window();
        let first = self
            .points
            .partition_point(|p| last.time.duration_since(p.time) >= window);
        // Only copy the visible history and its crossing segment into the HUD.
        let mut samples: chart::Samples = self
            .points
            .range(first.saturating_sub(1)..)
            .map(|p| Sample {
                time: p.time,
                poll: p.poll,
                values: p.values.map(f64::from),
            })
            .collect();
        samples.back_mut().unwrap().values = self.latest_values;
        samples
    }
}
type Shared = Arc<Mutex<State>>;
#[derive(Default)]
struct State {
    #[cfg(windows)]
    preview: Option<settings::Preview>,
    #[cfg(any(windows, test))]
    placements: Option<placement::Book>,
    titles: titles::Titles,
    targets: HashMap<String, Key>,
    stats: HashMap<Key, Series>,
    #[cfg(windows)]
    lookups: HashMap<Key, sampler::Access>,
    alpha: u8,
    theme: Theme,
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
        // CPU, RAM, network and disk belong to the connection. A split creates
        // another terminal on this node, and either pane can be closed first.
        if n["connectionState"] != "active" || titles::terminal_count(n) == 0 {
            continue;
        }
        if let (Some(node), Some(connection)) = (
            n["id"].as_str().filter(|s| !s.is_empty()),
            n["connectionId"].as_str().filter(|s| !s.is_empty()),
        ) {
            valid.insert(
                title.to_owned(),
                Key {
                    node: node.into(),
                    connection: connection.into(),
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
enum Input {
    Message(Value),
    Closed,
    #[cfg(windows)]
    PlacementChanged,
}

// Before 2.2.5 a process plugin can only make host calls while answering a
// host request. Negotiate before acknowledging activation so these hosts see
// the subscriptions and initial snapshot request, even with settings closed.
fn start_session_feed(
    ui: &mut settings::Settings,
    rx: &mpsc::Receiver<Input>,
    activation_id: &str,
) -> io::Result<Option<legacy::Feed>> {
    let id = "glass-host-version";
    settings::request(id, "app", "getVersion", json!({}))?;
    // A manually extracted ZIP can bypass the host's engine range check.
    // Never activate a sampler without a supported host version.
    let reply = rx.recv_timeout(Duration::from_millis(1500));
    if let Ok(Input::Message(reply)) = reply
        && reply["protocolVersion"] == 1
        && reply["requestId"] == id
        && reply["payload"]["requestId"] == id
        && reply["payload"]["result"]["status"] == "ok"
        && reply["payload"]["result"]["value"]
            .as_str()
            .is_some_and(settings::supported_host)
    {
        ui.response(id, &reply["payload"]["result"])?;
    } else {
        let error = "SSH Glass needs a supported OxideTerm version. Check the host version and reload the plugin.";
        emit(
            Some(activation_id),
            json!({"requestId":activation_id,"result":{"status":"error",
            "error":{"code":"unsupported_host","message":error,"recoverable":false}}}),
        )?;
        return Err(io::Error::new(io::ErrorKind::Unsupported, error));
    }
    ui.start()?;
    if ui.needs_session_events() {
        let mut feed = legacy::Feed::default();
        feed.refresh(None)?;
        Ok(Some(feed))
    } else {
        Ok(None)
    }
}

fn update_monitors(
    ui: &mut settings::Settings,
    shared: &Shared,
    workers: &mut sampler::Workers,
    tree: &Value,
) -> io::Result<()> {
    sampler::sync(shared, workers, tree, &ui.saved);
    ui.observe(shared, workers);
    ui.refresh(tree)?;
    ui.sync_controls(shared)
}

// Polling hosts may answer more slowly than our two-second cadence. Accept a
// delayed snapshot only if it is newer than the one in use. Age from send
// time so a late reply cannot renew an obsolete session for another lease.
#[derive(Default)]
struct TreePoll {
    seq: u64,
    outstanding: VecDeque<(String, Instant)>,
    applied: Option<Instant>,
}

impl TreePoll {
    const TTL: Duration = TREE_INTERVAL.saturating_mul(4);

    fn expired(&mut self, now: Instant) -> bool {
        while self
            .outstanding
            .front()
            .is_some_and(|(_, sent)| now.duration_since(*sent) >= Self::TTL)
        {
            self.outstanding.pop_front();
        }
        if self
            .applied
            .is_some_and(|sent| now.duration_since(sent) >= Self::TTL)
        {
            self.applied = None;
            return true;
        }
        false
    }

    fn issue(&mut self, now: Instant) -> &str {
        self.seq += 1;
        self.outstanding
            .push_back((format!("tree-{}", self.seq), now));
        &self.outstanding.back().unwrap().0
    }

    fn accept(&mut self, id: &str, now: Instant) -> bool {
        let Some(index) = self
            .outstanding
            .iter()
            .position(|(pending, _)| pending == id)
        else {
            return false;
        };
        let sent = self.outstanding[index].1;
        self.outstanding.drain(..=index);
        if now.duration_since(sent) >= Self::TTL {
            return false;
        }
        self.applied = Some(sent);
        true
    }
}

fn run() -> io::Result<()> {
    let shared = Shared::default();
    let (tx, rx) = mpsc::sync_channel(4);
    #[cfg(windows)]
    let wake = tx.clone();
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
            if tx.send(Input::Message(v)).is_err() {
                break;
            }
        }
        let _ = tx.send(Input::Closed);
    });
    let mut active = false;
    let mut ui = settings::Settings::default();
    let mut next = Instant::now();
    let mut poll = TreePoll::default();
    let mut workers = sampler::Workers::default();
    let mut theme_seq = 0u64;
    let mut theme_id = String::new();
    let mut legacy: Option<legacy::Feed> = None;
    loop {
        if active && Instant::now() >= next {
            ui.check_timeout(Instant::now())?;
            if let Some(feed) = legacy.as_mut() {
                // Visibility and SSH readiness can change without a tree event.
                // Do not queue repeated host requests on an idle legacy pipe.
                if feed.tick(&shared, Instant::now()) {
                    update_monitors(&mut ui, &shared, &mut workers, &feed.tree)?;
                } else {
                    sampler::sync(&shared, &mut workers, &feed.tree, &ui.saved);
                    ui.observe(&shared, &workers);
                    ui.sync_controls(&shared)?;
                }
            } else {
                let now = Instant::now();
                if poll.expired(now) {
                    update_monitors(&mut ui, &shared, &mut workers, &Value::Null)?;
                }
                settings::request(poll.issue(now), "sessions", "getTree", json!({}))?;
            }
            next = Instant::now() + TREE_INTERVAL;
        }
        let timeout = if active {
            next.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(60)
        };
        let v = match rx.recv_timeout(timeout) {
            Ok(Input::Message(v)) => v,
            Ok(Input::Closed) => return Ok(()),
            #[cfg(windows)]
            Ok(Input::PlacementChanged) => {
                ui.sync_controls(&shared)?;
                continue;
            }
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
            if id == theme_id {
                theme_id.clear();
                if r["status"] == "ok"
                    && let Some(theme) = Theme::from_tokens(&r["value"])
                {
                    shared.lock().unwrap().theme = theme;
                }
            } else if let Some(feed) = legacy.as_mut()
                && feed.accept(id, r, Instant::now())
            {
                update_monitors(&mut ui, &shared, &mut workers, &feed.tree)?;
                feed.remember_windows(&shared);
            } else if poll.accept(id, Instant::now()) {
                let tree = if r["status"] == "ok" {
                    &r["value"]
                } else {
                    &Value::Null
                };
                update_monitors(&mut ui, &shared, &mut workers, tree)?;
            } else {
                ui.response(id, r)?;
            }
            #[cfg(windows)]
            ui.sync_preview(&shared);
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
                    && k["manifest"]["id"] == PLUGIN_ID
                    && [
                        "sessions.read",
                        "ui.write",
                        "plugin.settings.write",
                        "events.emit",
                    ]
                    .iter()
                    .all(|cap| {
                        k["permissions"]["capabilities"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v == cap))
                    }) =>
            {
                active = true;
                legacy = start_session_feed(&mut ui, &rx, id)?;
                theme_id = settings::request_theme(theme_seq)?;
                #[cfg(windows)]
                win::start(shared.clone(), wake.clone());
                next = Instant::now() + Duration::from_millis(500);
                emit(None, json!({"type":"runtimeReady"}))?;
                json!({"activated":true})
            }
            "health" => json!({"ok":active}),
            "sendEvent" if active => {
                let opening = legacy
                    .as_mut()
                    .is_some_and(|feed| feed.opening(&k["event"], Instant::now()));
                if let Some(feed) = legacy.as_mut()
                    && feed.refresh(Some(&k["event"]))?
                {
                    update_monitors(&mut ui, &shared, &mut workers, &feed.tree)?;
                    feed.remember_windows(&shared);
                }
                if k["event"]["name"] == "app.themeChanged" {
                    // A rapid second switch invalidates any older in-flight response.
                    theme_seq += 1;
                    theme_id = settings::request_theme(theme_seq)?;
                } else {
                    ui.handle_event(&k["event"], &shared, &mut workers)?;
                    if let Some(key) = ui.retry.take() {
                        workers.retry(&key);
                    }
                    #[cfg(windows)]
                    ui.sync_preview(&shared);
                }
                if opening {
                    // Host input/output is serialized on legacy versions. Only
                    // settle once the sampler has processed any disconnects.
                    std::thread::sleep(Duration::from_millis(200));
                }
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
// OxideTerm starts us inside the package. A Windows current directory can
// hold a directory handle even after the parent application starts removal.
// Use a stable OS directory before starting threads. Never write files here.
#[cfg(windows)]
fn system_dir() -> io::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut path = [0u16; 32768];
    // SAFETY: the buffer is writable for the specified number of UTF-16 units.
    let len = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    if len >= path.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "System directory path truncated",
        ));
    }
    Ok(std::ffi::OsString::from_wide(&path[..len]).into())
}

fn main() -> io::Result<()> {
    #[cfg(windows)]
    std::env::set_current_dir(system_dir()?)?;
    run()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_trees_are_ordered_and_expire_even_when_the_host_stops_replying() {
        let mut poll = TreePoll::default();
        let t = Instant::now();
        let first = poll.issue(t).to_owned();
        let second = poll.issue(t + TREE_INTERVAL).to_owned();
        assert!(poll.accept(&first, t + TREE_INTERVAL));
        assert!(!poll.accept(&first, t + TREE_INTERVAL));
        let third = poll.issue(t + 2 * TREE_INTERVAL).to_owned();
        assert!(poll.accept(&third, t + 2 * TREE_INTERVAL));
        assert!(!poll.accept(&second, t + 2 * TREE_INTERVAL));
        assert!(!poll.expired(t + TreePoll::TTL));
        assert!(poll.expired(t + TreePoll::TTL + 2 * TREE_INTERVAL));
        assert!(!poll.expired(t + TreePoll::TTL + 3 * TREE_INTERVAL));
        for i in 10..100 {
            let now = t + TREE_INTERVAL * i;
            poll.expired(now);
            poll.issue(now);
            assert!(poll.outstanding.len() <= 4);
        }
        assert!(!poll.accept("tree-93", t + TREE_INTERVAL * 103));
        let latest = poll.issue(t + TREE_INTERVAL * 104).to_owned();
        assert!(poll.accept(&latest, t + TREE_INTERVAL * 104));
    }

    #[test]
    fn runtime_identity_matches_packaged_manifest() {
        let manifest: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        assert_eq!(manifest["id"], PLUGIN_ID);
    }

    fn node(id: &str, name: &str) -> Value {
        json!({"id":id,"connectionId":id,"connectionState":"active","label":name,"terminalIds":[id]})
    }
    #[test]
    fn mapping() {
        let a = node("1", "a");
        let b = node("2", "b");
        assert_eq!(resolve(&json!([a, b]))["a"].node, "1");
        assert_eq!(resolve(&json!([b, a]))["b"].node, "2");
        assert!(resolve(&json!([a, node("3", "a")])).is_empty());
        let mut split = a.clone();
        split["terminalIds"] = json!(["1", "2"]);
        let mut lost = b.clone();
        lost["connectionState"] = json!("error");
        assert_eq!(resolve(&json!([lost, split])), resolve(&json!([a])));
        split["terminalIds"] = json!(["2"]);
        assert_eq!(resolve(&json!([split])), resolve(&json!([a])));
        split["connectionId"] = json!("reconnected");
        assert_ne!(resolve(&json!([split])), resolve(&json!([a])));
        for ids in [
            json!([]),
            json!([""]),
            json!(["1", null]),
            json!(["1", "1"]),
        ] {
            split["terminalIds"] = ids;
            assert!(resolve(&json!([split])).is_empty());
        }
    }
    fn read(s: &mut Series, c: &str, n: &str, t: &str, m: &str) {
        s.mount = m.into();
        s.update(
            &[
                c.into(),
                "M 100 25".into(),
                n.into(),
                t.into(),
                "D 84% /backup pool".into(),
                "D 45% /".into(),
            ],
            PollInterval::default(),
            details::Fields::default(),
        );
    }
    #[test]
    fn optional_readings_do_not_interrupt_charts() {
        let mut s = Series::default();
        read(&mut s, "C 100 30", "N 200 100", "T 12", "/");
        read(&mut s, "C 200 70", "N 800 100", "T 15", "/");
        let first = s.points[0].time;
        let fields = details::Fields::for_host(&json!({
            "showUptime":true, "showLoad":true, "showUsers":true
        }));
        s.update(
            &[
                "C 300 120",
                "M 100 25",
                "N 1100 400",
                "T 18",
                "B 2026-03-01 17:15 -0500",
                "L 0.12 0.05 0.25",
                "A tom 2026-03-01 17:15 (192.0.2.3)",
                "A lee 2026-03-01 17:16 (2001:db8::2)",
                "U 2 2",
                "D 60% /",
            ]
            .map(String::from),
            PollInterval::default(),
            fields,
        )
        .unwrap();
        assert_eq!(s.details.rows[1].1, "2026-03-01 17:15 -0500");
        assert_eq!(s.details.rows[3].1, "2");
        assert_eq!(s.details.logins.as_ref().unwrap().entries.len(), 2);
        assert_eq!(s.points[1].values, [50., 75., 100., 100.]);
        read(&mut s, "C 400 150", "N 1400 500", "T 21", "/");
        assert!(s.details.rows.is_empty());
        assert!(s.details.logins.is_none());
        assert_eq!(s.points.len(), 3);
        assert_eq!(s.points[0].time, first);
    }

    #[test]
    fn live_mounts_do_not_reset_samples_or_overwrite_missing_disk() {
        let mut s = Series::default();
        read(&mut s, "C 100 30", "N 200 100", "T 12", "/");
        read(&mut s, "C 200 70", "N 800 100", "T 15", "/");
        s.choose("/missing".into());
        assert!(s.choice.is_none());
        s.choose("/backup pool".into());
        assert_eq!(s.disk(), ("/backup pool", Some(Disk::percent(84))));
        assert_eq!(s.points.len(), 1);
        s.update(
            &[
                "C 300 120",
                "M 100 25",
                "N 900 200",
                "T 18",
                "D 60% /",
                "D 61% /",
                "D invalid /fake",
            ]
            .map(String::from),
            PollInterval::default(),
            details::Fields::default(),
        );
        assert_eq!(s.disks.len(), 1);
        assert_eq!(s.disk(), ("/", Some(Disk::percent(61))));
        assert_eq!(s.mount, "/backup pool");
        assert_eq!(s.points.len(), 2);
        s.choose("/".into());
        assert_eq!(s.mount, "/backup pool");
    }

    #[test]
    fn capacity_follows_the_active_mount_and_replaces_old_counts() {
        let mut series = Series {
            mount: "/backup pool".into(),
            ..Series::default()
        };
        let mut frame = [
            "C 100 30",
            "M 100 25",
            "N 200 100",
            "T 12",
            "D 50% 1024 512 512 /",
            "D 79% 10000 7500 2000 /backup pool",
        ]
        .map(String::from);
        series.update(&frame, PollInterval::default(), details::Fields::default());
        let capacity = |s: &Series| s.disk().1.unwrap().capacity;
        assert_eq!(capacity(&series).unwrap().available, 2000);
        frame[0] = "C 200 60".into();
        frame[3] = "T 15".into();
        frame[5] = "D 79% 10000 7501 1999 /backup pool".into();
        series.update(&frame, PollInterval::default(), details::Fields::default());
        assert_eq!(capacity(&series).unwrap().available, 1999);
        series.choose("/".into());
        assert_eq!(capacity(&series).unwrap().total, 1024);
        frame[4] = "D 50% - - - /".into();
        series.update(&frame, PollInterval::default(), details::Fields::default());
        assert_eq!(capacity(&series), None);
    }

    #[test]
    fn missing_disk_is_distinct_from_zero_and_uses_the_saved_mount_on_return() {
        let mut series = Series {
            mount: "/backup pool".into(),
            ..Series::default()
        };
        let mut data = [
            "C 100 30",
            "M 100 25",
            "N 200 100",
            "T 12",
            "D 12% /",
            "D 95% /data",
            "D bad% /backup pool",
        ]
        .map(String::from);
        series.update(&data, PollInterval::default(), details::Fields::default());
        assert_eq!(series.disk(), ("/backup pool", None));
        data[6] = "D 0% /backup pool".into();
        series.update(&data, PollInterval::default(), details::Fields::default());
        assert_eq!(series.disk(), ("/backup pool", Some(Disk::percent(0))));
    }

    #[test]
    fn long_polls_and_live_changes_use_actual_elapsed_time() {
        let mut series = Series::default();
        let mut sample = |sec: i32, poll: u64| {
            let frame = [
                format!("C {} {}", sec * 100, sec * 40),
                "M 100 25".into(),
                format!("N {} {}", sec * 120, sec * 60),
                format!("T {sec}"),
            ];
            series.update(
                &frame,
                PollInterval::new(poll).unwrap(),
                details::Fields::default(),
            )?;
            Some(series.points.back()?.values)
        };
        assert_eq!(sample(0, 60), None);
        let expected = Some([60., 75., 120., 60.]);
        assert_eq!(sample(1, 60), expected);
        assert_eq!(sample(62, 60), expected);
        // Shortening a long wait keeps its valid partial interval.
        assert_eq!(sample(96, 1), expected);
        assert_eq!(sample(97, 1), expected);
        assert_eq!(sample(120, 1), None);
        assert!(series.points.is_empty());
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
        assert_eq!(a.disk(), ("/backup pool", Some(Disk::percent(84))));
        assert_eq!(b.disk(), ("/", Some(Disk::percent(45))));
        assert_eq!(a.points[0].values[2], 100.);
        assert_eq!(b.points[0].values, [60., 75., 200., 0.]);
        read(&mut a, "C 5 1", "N 1 0", "T 2", "/");
        assert!(a.points.is_empty());
        assert_eq!(b.points.len(), 1);
    }
}
