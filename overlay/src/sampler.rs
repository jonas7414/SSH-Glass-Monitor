use super::*;
use std::process::{Child, Command, Stdio};
#[derive(Clone, Copy, PartialEq)]
struct Sampling {
    poll: PollInterval,
    fields: details::Fields,
}

pub struct Worker {
    child: Child,
    config: Value,
    sampling: Sampling,
    changes: mpsc::Sender<Sampling>,
    last: Instant,
    heartbeats: mpsc::Receiver<()>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub(super) fn matches(node: &Value, cfg: &Value) -> bool {
    ["host", "username"].iter().all(|&k| {
        node[k].as_str().is_some_and(|s| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-:".contains(c))
        }) && node[k] == cfg[k]
    }) && node["port"]
        .as_u64()
        .is_some_and(|n| (1..=65535).contains(&n))
        && node["port"] == cfg["port"]
}
pub fn sync(shared: &Shared, workers: &mut HashMap<Key, Worker>, tree: &Value, cfg: &Value) {
    let mut targets = resolve(tree);
    let mut configs = HashMap::new();
    targets.retain(|name, k| {
        let c = &cfg["hosts"][name];
        let Some(node) = tree
            .as_array()
            .and_then(|nodes| nodes.iter().find(|n| n["id"] == k.node))
        else {
            return false;
        };
        if !matches(node, c) {
            return false;
        }
        // Changing the disk, cadence or detail rows must not restart SSH.
        let mut transport = c.clone();
        let fields = transport.as_object_mut().unwrap();
        fields.remove("mount");
        fields.remove("pollSeconds");
        for (id, _) in details::OPTIONS {
            fields.remove(id);
        }
        configs.insert(
            k.clone(),
            (
                transport,
                Sampling {
                    poll: PollInterval::for_host(c),
                    fields: details::Fields::for_host(c),
                },
            ),
        );
        true
    });
    let mut visible = HashSet::new();
    {
        let mut s = shared.lock().unwrap();
        s.alpha = (cfg["opacity"].as_u64().unwrap_or(65).clamp(10, 100) * 255 / 100) as u8;
        s.stats.retain(|k, _| configs.contains_key(k));
        s.titles.set_tree(tree);
        for name in s.titles.visible_profiles() {
            if let Some(key) = targets.get(name) {
                visible.insert(key.clone());
            }
        }
        s.targets = targets;
    }
    // Visibility gates new logins, including retries. Keep an existing sampler
    // across tab switches and splits while the configured connection stays active.
    workers.retain(|key, w| {
        let Some((transport, sampling)) = configs.get(key) else {
            return false;
        };
        if transport != &w.config {
            return false;
        }
        if *sampling != w.sampling {
            if w.changes.send(*sampling).is_err() {
                return false;
            }
            w.sampling = *sampling;
            w.last = Instant::now();
        }
        while w.heartbeats.try_recv().is_ok() {
            w.last = Instant::now()
        }
        w.last.elapsed() < w.sampling.poll.worker_timeout()
    });
    for key in visible {
        if workers.contains_key(&key) {
            continue;
        }
        let (transport, sampling) = configs.remove(&key).unwrap();
        if let Ok(w) = spawn(shared.clone(), key.clone(), transport, sampling) {
            workers.insert(key, w);
        }
    }
}
fn spawn(shared: Shared, key: Key, cfg: Value, sampling: Sampling) -> io::Result<Worker> {
    let mut child = ssh(&cfg)?
        .arg(include_str!("sample.sh").replace("\r\n", "\n"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut stream = io::BufReader::new(child.stdout.take().unwrap());
    let (changes, updates) = mpsc::channel();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut current = sampling;
        let mut first = true;
        let mut lines = Vec::new();
        let mut buf = Vec::new();
        loop {
            // Send one fixed request on the dedicated monitoring connection.
            let sent = Instant::now();
            if input.write_all(current.fields.tick()).is_err() {
                break;
            }
            lines.clear();
            loop {
                buf.clear();
                if !matches!(
                    stream.by_ref().take(4097).read_until(b'\n', &mut buf),
                    Ok(1..=4096)
                ) {
                    return;
                }
                let text = String::from_utf8_lossy(&buf);
                let text = text.trim_end_matches(['\r', '\n']);
                if text == "END" {
                    break;
                }
                // Allow the bounded per-login rows in addition to disk samples.
                if lines.len() >= 256 + details::MAX_LOGINS {
                    return;
                }
                lines.push(text.to_owned());
            }
            {
                let mut s = shared.lock().unwrap();
                if !s.targets.values().any(|k| k == &key)
                    || matches!(tx.try_send(()), Err(mpsc::TrySendError::Disconnected(_)))
                {
                    break;
                }
                s.stats.entry(key.clone()).or_default().update(
                    &lines,
                    current.poll,
                    current.fields,
                );
            }
            // The first reading only establishes a baseline for rates. Get the
            // first usable point promptly, even on a 60-second profile.
            let mut next = if first {
                first = false;
                Instant::now() + Duration::from_secs(1)
            } else {
                sent + current.poll.period()
            };
            loop {
                match updates.recv_timeout(next.saturating_duration_since(Instant::now())) {
                    Ok(new) => {
                        current = new;
                        // Start the new cadence promptly without a burst.
                        next = sent + Duration::from_secs(1);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    });
    Ok(Worker {
        child,
        config: cfg,
        sampling,
        changes,
        last: Instant::now(),
        heartbeats: rx,
    })
}
#[test]
fn splitting_or_closing_the_original_pane_keeps_only_that_connections_history() {
    let shared = Shared::default();
    let mut workers = HashMap::new();
    let cfg = json!({"hosts":{"lab":{"host":"localhost","port":22,"username":"dev"}}});
    let mut node = json!({
        "label":"lab","id":"node-1","connectionId":"conn-1","connectionState":"active",
        "host":"localhost","port":22,"username":"dev","terminalIds":["1"]
    });
    // The monitor is already running in a hidden tab. No login is needed.
    sync(&shared, &mut workers, &json!([node]), &cfg);
    let key = shared.lock().unwrap().targets["lab"].clone();
    let time = Instant::now();
    shared
        .lock()
        .unwrap()
        .stats
        .entry(key.clone())
        .or_default()
        .push_sample(Sample {
            time,
            values: [42.; 4],
            poll: PollInterval::default(),
        });
    for ids in [json!(["1", "2"]), json!(["2", "1"]), json!(["2"])] {
        node["terminalIds"] = ids;
        sync(&shared, &mut workers, &json!([node]), &cfg);
        let state = shared.lock().unwrap();
        assert_eq!(state.targets["lab"], key);
        assert_eq!(state.stats[&key].points[0].time, time);
    }
    node["connectionId"] = json!("conn-2");
    sync(&shared, &mut workers, &json!([node]), &cfg);
    assert!(shared.lock().unwrap().stats.is_empty());
    node["terminalIds"] = json!([]);
    sync(&shared, &mut workers, &json!([node]), &cfg);
    assert!(shared.lock().unwrap().targets.is_empty());
}

#[test]
fn require_endpoint_match() {
    let a = json!({"host":"lab","port":22,"username":"dev"});
    assert!(matches(&a, &a));
    for (k, v) in [
        ("host", json!("other")),
        ("username", json!("admin")),
        ("port", json!(2222)),
    ] {
        let mut other = a.clone();
        other[k] = v;
        assert!(!matches(&a, &other));
    }
    assert!(!matches(&a, &Value::Null));
    let mut bad = a.clone();
    bad["host"] = json!("-option");
    assert!(!matches(&bad, &bad));
}

fn ssh(cfg: &Value) -> io::Result<Command> {
    if !matches(cfg, cfg) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
        let mut c = Command::new(std::path::PathBuf::from(root).join("System32/OpenSSH/ssh.exe"));
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/ssh");
    cmd.args([
        "-F",
        "none",
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oConnectTimeout=6",
        "-oServerAliveInterval=5",
        "-oServerAliveCountMax=2",
        "-oForwardAgent=no",
        "-oClearAllForwardings=yes",
    ]);
    let key = cfg["identityFile"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| identity::configured(cfg));
    if let Some(path) = key.as_deref() {
        cmd.args(["-oIdentitiesOnly=yes", "-i", path]);
    }
    if let Some(path) = cfg["knownHostsFile"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains(['"', '\r', '\n']))
    {
        cmd.arg(format!(
            "-oUserKnownHostsFile=\"{}\"",
            path.replace('\\', "/")
        ));
    }
    cmd.arg("-p")
        .arg(cfg["port"].to_string())
        .arg("-l")
        .arg(cfg["username"].as_str().unwrap())
        .arg(cfg["host"].as_str().unwrap());
    Ok(cmd)
}
pub struct Scan {
    child: Child,
    data: mpsc::Receiver<Vec<String>>,
    start: Instant,
}
impl Drop for Scan {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Scan {
    pub fn begin(cfg: &Value) -> io::Result<Self> {
        let mut child=ssh(cfg)?.arg(r#"LC_ALL=C df -P -k | awk 'NR>1 && ($1 ~ /^\/dev\// || $6=="/"){print substr($0,index($0," "$6)+1)}'"#)
        .stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn()?;
        let output = child.stdout.take().unwrap();
        let (tx, data) = mpsc::channel();
        std::thread::spawn(move || {
            let mut mounts = Vec::new();
            for path in io::BufReader::new(output.take(65536))
                .lines()
                .map_while(Result::ok)
            {
                if path.starts_with('/')
                    && path.len() <= 240
                    && !path.contains(char::is_control)
                    && !mounts.contains(&path)
                {
                    mounts.push(path)
                }
                if mounts.len() == 128 {
                    break;
                }
            }
            let _ = tx.send(mounts);
        });
        Ok(Self {
            child,
            data,
            start: Instant::now(),
        })
    }
    pub fn poll(&mut self) -> Option<Vec<String>> {
        if self.start.elapsed() > Duration::from_secs(12) {
            return Some(vec![]);
        }
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(code)) if code.success() => self.data.try_recv().ok(),
            _ => Some(vec![]),
        }
    }
}
