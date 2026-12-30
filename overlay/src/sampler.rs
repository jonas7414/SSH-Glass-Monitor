use super::*;
use std::process::{Child, Command, Stdio};
pub struct Worker {
    child: Child,
    config: Value,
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
        // A mount change only selects a row from the current sample.
        let mut transport = c.clone();
        transport.as_object_mut().unwrap().remove("mount");
        configs.insert(k.clone(), transport);
        true
    });
    let mut visible = HashSet::new();
    {
        let mut s = shared.lock().unwrap();
        s.alpha = (cfg["opacity"].as_u64().unwrap_or(65).clamp(10, 100) * 255 / 100) as u8;
        s.stats.retain(|k, _| configs.contains_key(k));
        for (name, key) in &targets {
            if s.visible.contains(name) {
                visible.insert(key.clone());
            }
        }
        s.targets = targets;
    }
    // Visibility gates new logins, including retries. Keep an existing sampler
    // across tab switches only while this exact configured session stays active.
    workers.retain(|key, w| {
        if configs.get(key) != Some(&w.config) {
            return false;
        }
        while w.heartbeats.try_recv().is_ok() {
            w.last = Instant::now()
        }
        w.last.elapsed() < Duration::from_secs(16)
    });
    for key in visible {
        if workers.contains_key(&key) {
            continue;
        }
        if let Ok(w) = spawn(shared.clone(), key.clone(), configs.remove(&key).unwrap()) {
            workers.insert(key, w);
        }
    }
}
fn spawn(shared: Shared, key: Key, cfg: Value) -> io::Result<Worker> {
    let mut child = ssh(&cfg)?
        .arg(include_str!("sample.sh").replace("\r\n", "\n"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stream = io::BufReader::new(child.stdout.take().unwrap());

    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut lines = Vec::new();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if !matches!(
                stream.by_ref().take(4097).read_until(b'\n', &mut buf),
                Ok(1..=4096)
            ) {
                break;
            }
            let text = String::from_utf8_lossy(&buf);
            let text = text.trim_end_matches(['\r', '\n']);
            if text != "END" {
                if lines.len() >= 256 {
                    break;
                }
                lines.push(text.to_owned());
                continue;
            }
            let mut s = shared.lock().unwrap();
            if !s.targets.values().any(|k| k == &key) {
                break;
            }
            // Ignore late output from a worker replaced during a config change.
            if let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(()) {
                break;
            }
            let series = s.stats.entry(key.clone()).or_default();
            series.update(&lines);
            lines.clear();
        }
    });
    Ok(Worker {
        child,
        config: cfg,
        last: Instant::now(),
        heartbeats: rx,
    })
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
        "-n",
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
