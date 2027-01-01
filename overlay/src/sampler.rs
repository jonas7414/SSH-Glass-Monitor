use super::*;
use std::process::{Child, Command, Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt},
    runtime::Runtime,
    sync::{mpsc::UnboundedSender, watch},
    time::timeout,
};
#[derive(Clone, Copy, PartialEq)]
struct Sampling {
    poll: PollInterval,
    fields: details::Fields,
    top: processes::Options,
}

enum Update {
    Configure(Sampling),
    #[cfg_attr(not(windows), allow(dead_code))]
    Top(processes::Request),
}

#[cfg(windows)]
pub struct Access {
    pub server: Arc<str>,
    pub options: processes::Options,
    sender: std::sync::Weak<UnboundedSender<Update>>,
}

#[cfg(windows)]
impl Access {
    pub fn request(&self, req: processes::Request) {
        if self.options.enabled(req.metric)
            && let Some(sender) = self.sender.upgrade()
        {
            let _ = sender.send(Update::Top(req));
        }
    }
}

#[derive(Default)]
pub struct Workers {
    live: HashMap<Key, Worker>,
    // An unconfigured host with no usable SSH key must not be retried
    // on every tree refresh. A new connection or explicit save can try again.
    unconfirmed: HashSet<Key>,
    blocked: HashSet<Key>,
    invalid: HashSet<Key>,
    // Compatibility decisions are scoped to this connection and its transport
    // settings. Never persist a fallback or share it between SSH sessions.
    fallback: HashMap<Key, Value>,
    runtime: Option<Runtime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    BuiltIn,
    OpenSsh,
    Fallback,
}

// A worker has a single producer. Invalid and NeedsOpenSsh are terminal
// states, so the last value must remain readable even after sender drop.
#[derive(Clone, Copy)]
enum Progress {
    Starting(Instant),
    Sample(Instant, PollInterval),
    Invalid,
    NeedsOpenSsh,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Waiting,
    Starting,
    Live(Backend),
    Unavailable,
    Invalid,
    Blocked,
}

impl Workers {
    pub fn health(&self, key: &Key, series: Option<&Series>) -> Health {
        if self.blocked.contains(key) {
            return Health::Blocked;
        }
        if self.invalid.contains(key) {
            return Health::Invalid;
        }
        let Some(w) = self.live.get(key) else {
            return if self.unconfirmed.contains(key) {
                Health::Unavailable
            } else {
                Health::Waiting
            };
        };
        if w.exited {
            return Health::Unavailable;
        }
        if !w.confirmed {
            return Health::Starting;
        }
        match series.and_then(|s| s.points.back()) {
            Some(p) if p.time.elapsed() <= p.poll.stale_after() => Health::Live(w.backend),
            Some(_) => Health::Unavailable,
            None => Health::Starting,
        }
    }

    // Remove the target before storage I/O. Drop the worker outside the UI
    // lock because reaping an OpenSSH process can block.
    pub fn stop(&mut self, shared: &Shared, name: &str) {
        let key = {
            let mut state = shared.lock().unwrap();
            let Some(key) = state.targets.remove(name) else {
                return;
            };
            state.stats.remove(&key);
            #[cfg(windows)]
            state.lookups.remove(&key);
            key
        };
        self.retry(&key);
    }

    // A manual retry still has to pass the ordinary visibility, endpoint
    // and SSH checks on the next tree update.
    pub fn retry(&mut self, key: &Key) {
        self.blocked.remove(key);
        self.invalid.remove(key);
        self.unconfirmed.remove(key);
        self.fallback.remove(key);
        self.live.remove(key);
    }
}

enum Owner {
    OpenSsh(Child),
    BuiltIn(tokio::task::JoinHandle<()>),
}

impl Drop for Owner {
    fn drop(&mut self) {
        match self {
            Self::OpenSsh(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            Self::BuiltIn(task) => task.abort(),
        }
    }
}

struct Worker {
    _owner: Owner,
    backend: Backend,
    config: Value,
    sampling: Sampling,
    changes: Arc<UnboundedSender<Update>>,
    confirmed: bool,
    exited: bool,
    heartbeats: watch::Receiver<Progress>,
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

pub fn endpoint(node: &Value) -> Option<Value> {
    // Only the address may come from the session tree. Never accept key
    // paths, trust settings or optional metrics supplied by a session.
    matches(node, node)
        .then(|| json!({"host":node["host"],"username":node["username"],"port":node["port"]}))
}

// Session snapshots may omit the host application's private proxy. A
// root node alone is never consent to open another direct connection.
pub fn approved(cfg: &Value, name: &str, node: &Value) -> bool {
    let saved = &cfg["hosts"][name];
    cfg["autoDirect"] == true || (saved["allowDirect"] == true && matches(node, saved))
}

fn profile(cfg: &Value, name: &str, node: &Value) -> Option<Value> {
    // Wait for verified storage before starting even a default monitor.
    let hosts = cfg["hosts"].as_object()?;
    if cfg["stopped"].get(name).is_some() || !approved(cfg, name, node) {
        return None;
    }
    match hosts.get(name) {
        Some(saved) => matches(node, saved).then(|| saved.clone()),
        None => endpoint(node),
    }
}

pub fn sync(shared: &Shared, pool: &mut Workers, tree: &Value, cfg: &Value) {
    let Workers {
        live: workers,
        unconfirmed,
        blocked,
        invalid,
        fallback,
        runtime,
    } = pool;
    let mut targets = resolve(tree);
    let nodes: HashMap<_, _> = tree
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["label"].as_str()?, n)))
        .collect();
    let mut configs = HashMap::new();
    targets.retain(|name, k| {
        let Some(node) = nodes.get(name.as_str()) else {
            return false;
        };
        let Some(mut transport) = profile(cfg, name, node) else {
            return false;
        };
        if !route::root(node) {
            // Retain the settings entry but drop the worker and its history.
            blocked.insert(k.clone());
            return true;
        }
        let sampling = Sampling {
            poll: PollInterval::for_host(&transport),
            fields: details::Fields::for_host(&transport),
            top: processes::Options::for_host(&transport),
        };
        // Changing the disk, cadence or detail rows must not restart SSH.
        let fields = transport.as_object_mut().unwrap();
        fields.remove("allowDirect");
        fields.remove("mount");
        fields.remove("pollSeconds");
        if fields.get("builtInSsh") == Some(&Value::Bool(true)) {
            fields.remove("builtInSsh");
        }
        for (id, _) in details::OPTIONS.into_iter().chain(processes::OPTIONS) {
            fields.remove(id);
        }
        let automatic = cfg["hosts"].get(name).is_none();
        configs.insert(k.clone(), (transport, sampling, automatic));
        true
    });
    let mut visible = HashMap::new();
    blocked.retain(|key| targets.values().any(|target| target == key));
    {
        let mut s = shared.lock().unwrap();
        s.alpha = (cfg["opacity"].as_u64().unwrap_or(65).clamp(10, 100) * 255 / 100) as u8;
        s.stats.retain(|k, _| configs.contains_key(k));
        s.titles.set_tree(tree);
        for name in s.titles.visible_profiles() {
            if let Some(key) = targets.get(name) {
                visible.insert(key.clone(), name.to_owned());
            }
        }
        s.targets = targets;
    }
    // Visibility gates new logins, including retries. Keep an existing sampler
    // across tab switches and splits while the configured connection stays active.
    fallback.retain(|key, previous| configs.get(key).is_some_and(|(cfg, _, _)| cfg == previous));
    invalid.retain(|key| configs.contains_key(key));
    workers.retain(|key, w| {
        let Some((transport, sampling, _)) = configs.get(key) else {
            return false;
        };
        if transport != &w.config {
            return false;
        }
        // Check for closure first. A closed channel still owns the final state.
        w.exited = w.heartbeats.has_changed().is_err();
        match *w.heartbeats.borrow() {
            Progress::NeedsOpenSsh => {
                fallback.insert(key.clone(), transport.clone());
                unconfirmed.remove(key);
                return false;
            }
            Progress::Invalid => {
                invalid.insert(key.clone());
                return false;
            }
            Progress::Sample(at, poll) => {
                unconfirmed.remove(key);
                w.confirmed = true;
                // Check the interval that produced this point. Configure wakes
                // the worker promptly, but only a real point renews its lease.
                if at.elapsed() >= poll.worker_timeout() {
                    return false;
                }
            }
            Progress::Starting(at) => {
                if at.elapsed() >= Duration::from_secs(16) {
                    invalid.insert(key.clone());
                    return false;
                }
            }
        }
        if unconfirmed.contains(key) && w.exited {
            // Reap a failed initial login promptly. Only a saved profile retries.
            return false;
        }
        if *sampling != w.sampling {
            if w.changes.send(Update::Configure(*sampling)).is_err() {
                return false;
            }
            w.sampling = *sampling;
        }
        true
    });
    unconfirmed.retain(|key| configs.get(key).is_some_and(|(_, _, auto)| *auto));
    for (key, name) in visible {
        if workers.contains_key(&key) || blocked.contains(&key) || invalid.contains(&key) {
            continue;
        }
        let (transport, sampling, automatic) = configs.remove(&key).unwrap();
        if automatic && !unconfirmed.insert(key.clone()) {
            continue;
        }
        // Only check files before opening a transport, including fallback.
        // A blocked route stays paused until Retry or a new session.
        if !route::direct(&transport, &name) {
            blocked.insert(key.clone());
            unconfirmed.remove(&key);
            fallback.remove(&key);
            shared.lock().unwrap().stats.remove(&key);
            continue;
        }
        // Reserve a history only for an actual sampler. Inactive profiles
        // can be present in a large session tree without a single reading.
        shared.lock().unwrap().stats.entry(key.clone()).or_default();
        let backend = Backend::select(&transport, fallback.contains_key(&key));
        if let Ok(w) = spawn(
            runtime,
            shared.clone(),
            key.clone(),
            transport,
            sampling,
            backend,
        ) {
            workers.insert(key, w);
        }
    }
    #[cfg(windows)]
    {
        let mut state = shared.lock().unwrap();
        state.lookups.retain(|key, _| workers.contains_key(key));
        for (key, worker) in workers.iter() {
            if state
                .lookups
                .get(key)
                .is_none_or(|a| a.options != worker.sampling.top || a.sender.strong_count() == 0)
            {
                state.lookups.insert(
                    key.clone(),
                    Access {
                        server: placement::server(&worker.config).into(),
                        options: worker.sampling.top,
                        sender: Arc::downgrade(&worker.changes),
                    },
                );
            }
        }
    }
}

type Socket = tokio::io::BufReader<russh::ChannelStream<russh::client::Msg>>;

enum Connection<'a> {
    // Only polled on a dedicated OS thread, never on the socket event loop.
    Pipes(&'a mut (dyn Write + Send), &'a mut (dyn BufRead + Send)),
    BuiltIn(&'a mut Socket),
}

impl Connection<'_> {
    async fn exchange(
        &mut self,
        tick: &[u8],
        lines: &mut Vec<String>,
        buf: &mut Vec<u8>,
    ) -> io::Result<()> {
        match self {
            Self::Pipes(input, _) => input.write_all(tick)?,
            Self::BuiltIn(socket) => {
                socket.get_mut().write_all(tick).await?;
                socket.get_mut().flush().await?;
            }
        }
        let mut count = 0;
        loop {
            buf.clear();
            let bytes = match self {
                Self::Pipes(_, stream) => (&mut **stream).take(4097).read_until(b'\n', buf)?,
                Self::BuiltIn(socket) => (&mut **socket).take(4097).read_until(b'\n', buf).await?,
            };
            if !(1..=4096).contains(&bytes) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let text = String::from_utf8_lossy(buf);
            let text = text.trim_end_matches(['\r', '\n']);
            if text == "END" {
                lines.truncate(count);
                return Ok(());
            }
            if count >= 256 + details::MAX_LOGINS {
                return Err(io::ErrorKind::InvalidData.into());
            }
            // Reuse short counter and disk lines, but don't retain a large
            // response when the next poll is small.
            if let Some(line) = lines.get_mut(count).filter(|s| s.capacity() <= 512) {
                line.clear();
                line.push_str(text);
            } else {
                lines.truncate(count);
                lines.push(text.to_owned());
            }
            count += 1;
        }
    }
}

#[test]
fn reused_response_buffer_drops_previous_disk_login_and_process_rows() {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let mut input = Vec::new();
            let mut stream = &b"C 200 30\r\nD 50% /\nA alex\nEND\nP 1 80 busy\nEND\nEND\n"[..];
            let (mut lines, mut buf) = (Vec::new(), Vec::new());
            for expected in [
                vec!["C 200 30", "D 50% /", "A alex"],
                vec!["P 1 80 busy"],
                vec![],
            ] {
                Connection::Pipes(&mut input, &mut stream)
                    .exchange(b"\n", &mut lines, &mut buf)
                    .await
                    .unwrap();
                assert_eq!(lines, expected);
            }
            assert_eq!(input, b"\n\n\n");
        });
}

pub fn prefer_builtin(cfg: &Value) -> bool {
    cfg["builtInSsh"].as_bool().unwrap_or(true)
}

impl Backend {
    fn select(cfg: &Value, fallback: bool) -> Self {
        if !prefer_builtin(cfg) {
            Self::OpenSsh
        } else if fallback {
            Self::Fallback
        } else {
            Self::BuiltIn
        }
    }
}

fn spawn(
    runtime: &mut Option<Runtime>,
    shared: Shared,
    key: Key,
    cfg: Value,
    sampling: Sampling,
    backend: Backend,
) -> io::Result<Worker> {
    let (changes, updates) = tokio::sync::mpsc::unbounded_channel();
    let (tx, rx) = watch::channel(Progress::Starting(Instant::now()));
    let script = include_str!("sample.sh").replace("\r\n", "\n");
    let owner = if backend == Backend::BuiltIn {
        // One event loop for every built-in monitor, even across different hosts.
        if runtime.is_none() {
            *runtime = Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .max_blocking_threads(2)
                    .thread_keep_alive(Duration::from_secs(2))
                    .enable_all()
                    .build()?,
            );
        }
        let profile = cfg.clone();
        Owner::BuiltIn(runtime.as_ref().unwrap().spawn(async move {
            let (_session, channel) =
                match timeout(Duration::from_secs(12), builtin::connect(&profile, &script)).await {
                    Ok(Ok(connected)) => connected,
                    Ok(Err(builtin::Failure::Unsupported)) => {
                        let _ = tx.send(Progress::NeedsOpenSsh);
                        return;
                    }
                    Ok(Err(builtin::Failure::Stop)) | Err(_) => return,
                };
            let mut socket = tokio::io::BufReader::with_capacity(1024, channel);
            monitor(
                Connection::BuiltIn(&mut socket),
                shared,
                key,
                sampling,
                updates,
                tx,
            )
            .await;
        }))
    } else {
        // Tokio implements Windows child pipes with a blocking pool. One
        // thread per child bounds stack use, including simultaneous polls.
        let mut child = ssh(&cfg)?
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if cfg!(feature = "frame-metrics") {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut stream = io::BufReader::with_capacity(1024, child.stdout.take().unwrap());
        let owner = Owner::OpenSsh(child);
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                if let Ok(clock) = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                {
                    clock.block_on(monitor(
                        Connection::Pipes(&mut input, &mut stream),
                        shared,
                        key,
                        sampling,
                        updates,
                        tx,
                    ));
                }
            })?;
        owner
    };
    Ok(Worker {
        _owner: owner,
        backend,
        config: cfg,
        sampling,
        changes: Arc::new(changes),
        confirmed: false,
        exited: false,
        heartbeats: rx,
    })
}

// Both transports share the same bounded protocol, sampling cadence and hover cache.
async fn monitor(
    mut connection: Connection<'_>,
    shared: Shared,
    key: Key,
    sampling: Sampling,
    mut updates: tokio::sync::mpsc::UnboundedReceiver<Update>,
    tx: watch::Sender<Progress>,
) {
    let mut current = sampling;
    let mut first = true;
    let mut misses = 0;
    let mut lines = Vec::new();
    let mut buf = Vec::new();
    let mut cache = processes::Cache::default();
    let mut pending: Option<processes::Request> = None;
    loop {
        // Send one fixed request on the dedicated monitoring connection.
        let sent = Instant::now();
        if connection
            .exchange(current.fields.tick(), &mut lines, &mut buf)
            .await
            .is_err()
        {
            break;
        }
        {
            let reading = Reading::parse(&lines, current.fields);
            let mut s = shared.lock().unwrap();
            let Some(series) = s.stats.get_mut(&key) else {
                break;
            };
            // A baseline, malformed reply or counter reset is not a point.
            // Allow a new baseline and one transient error before pausing.
            if reading
                .and_then(|r| series.apply(r, current.poll))
                .is_some()
            {
                misses = 0;
                if tx
                    .send(Progress::Sample(Instant::now(), current.poll))
                    .is_err()
                {
                    break;
                }
            } else {
                misses += 1;
                if misses >= 3 {
                    let _ = tx.send(Progress::Invalid);
                    break;
                }
            }
        }
        // The first reading only establishes a baseline for rates. Get the
        // first usable point promptly, even on a 60-second profile.
        let mut next = if first || misses > 0 {
            first = false;
            Instant::now() + Duration::from_secs(1)
        } else {
            sent + current.poll.period()
        };
        // Defer an uncached query at most once, even on slow connections.
        let mut just_polled = true;
        loop {
            if let Some(req) = &pending {
                let metric = req.metric;
                let now = Instant::now();
                let cached = cache.get(metric, now);
                let margin = match metric {
                    processes::Metric::Cpu => Duration::from_millis(400),
                    processes::Metric::Ram => Duration::from_millis(100),
                };
                if req.reply.strong_count() == 0 || !current.top.enabled(metric) {
                    pending = None;
                } else if cached.is_some()
                    || just_polled
                    || next.saturating_duration_since(now) > margin
                {
                    let report = if let Some(cached) = cached {
                        cached
                    } else {
                        if connection
                            .exchange(metric.tick(), &mut lines, &mut buf)
                            .await
                            .is_err()
                        {
                            return;
                        }
                        cache.store(metric, processes::parse(&lines), current.poll)
                    };
                    if let Some(reply) = req.reply.upgrade() {
                        let _ = reply.set(report);
                    }
                    pending = None;
                }
            }
            just_polled = false;
            match timeout(
                next.saturating_duration_since(Instant::now()),
                updates.recv(),
            )
            .await
            {
                Ok(Some(Update::Top(req))) => pending = Some(req),
                Ok(Some(Update::Configure(new))) => {
                    // Start the new cadence promptly without a burst.
                    if current.poll != new.poll || current.fields != new.fields {
                        next = sent + Duration::from_secs(1);
                    }
                    cache.configure(new.top);
                    current = new;
                }
                Err(_) => break,
                Ok(None) => return,
            }
        }
    }
}
#[test]
fn splitting_or_closing_the_original_pane_keeps_only_that_connections_history() {
    let shared = Shared::default();
    let mut workers = Workers::default();
    let cfg =
        json!({"autoDirect":true,"hosts":{"lab":{"host":"localhost","port":22,"username":"dev"}}});
    let mut node = json!({
        "label":"lab","id":"node-1","connectionId":"conn-1","connectionState":"active","parentId":null,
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
fn defaults_only_use_a_valid_endpoint_after_storage_load() {
    let node = json!({"host":"lab","port":2222,"username":"dev",
        "builtInSsh":false,"identityFile":"untrusted","knownHostsFile":"untrusted","pollSeconds":1,
        "mount":"/backup","showUsers":true,"showCpuTop":true});
    assert!(profile(&Value::Null, "lab", &node).is_none());
    let empty = json!({"autoDirect":true,"hosts":{}});
    let auto = profile(&empty, "lab", &node).unwrap();
    assert_eq!(auto, json!({"host":"lab","port":2222,"username":"dev"}));
    assert_eq!(Backend::select(&auto, false), Backend::BuiltIn);
    assert_eq!(Backend::select(&auto, true), Backend::Fallback);
    assert_eq!(Backend::select(&node, false), Backend::OpenSsh);
    assert_eq!(Backend::select(&node, true), Backend::OpenSsh);
    assert_eq!(PollInterval::for_host(&auto).seconds(), 3);
    assert_eq!(details::Fields::for_host(&auto).tick(), b"\n");
    assert!(processes::Options::for_host(&auto) == processes::Options::default());
    let saved = json!({"autoDirect":true,"hosts":{"lab":node}});
    assert_eq!(profile(&saved, "lab", &node), Some(node.clone()));
    let mut other = node;
    other["port"] = json!(22);
    assert!(profile(&saved, "lab", &other).is_none());
    other["host"] = json!("-invalid");
    assert!(profile(&empty, "new", &other).is_none());
}

#[test]
fn compatibility_choice_is_scoped_to_the_connection_and_transport() {
    let shared = Shared::default();
    let mut pool = Workers::default();
    let mut tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
        "host":"lab.invalid","port":22,"username":"dev","terminalIds":["1"]}]);
    let auto = endpoint(&tree[0]).unwrap();
    let key = resolve(&tree)["lab"].clone();
    pool.fallback.insert(key.clone(), auto.clone());
    let mut cfg = json!({"autoDirect":true,"hosts":{}});
    sync(&shared, &mut pool, &tree, &cfg);
    assert!(pool.fallback.contains_key(&key));
    cfg["hosts"]["lab"] = auto.clone();
    for (field, value) in [
        ("builtInSsh", json!(true)),
        ("mount", json!("/data")),
        ("pollSeconds", json!(60)),
    ] {
        cfg["hosts"]["lab"][field] = value;
        sync(&shared, &mut pool, &tree, &cfg);
        assert!(pool.fallback.contains_key(&key));
    }
    cfg["hosts"]["lab"]["builtInSsh"] = json!(false);
    sync(&shared, &mut pool, &tree, &cfg);
    assert!(pool.fallback.is_empty());
    cfg["hosts"]["lab"] = auto.clone();
    pool.fallback.insert(key.clone(), auto.clone());
    pool.retry(&key);
    assert!(pool.fallback.is_empty());
    pool.fallback.insert(key, auto);
    tree[0]["connectionId"] = json!("new");
    sync(&shared, &mut pool, &tree, &cfg);
    assert!(pool.fallback.is_empty());
}

#[cfg(windows)]
#[test]
fn openssh_uses_an_absolute_command_and_independent_working_directory() {
    let system = crate::system_dir().unwrap();
    assert!(system.is_absolute() && system.is_dir());
    let cmd = ssh(&json!({"host":"lab","username":"dev","port":22})).unwrap();
    assert_eq!(cmd.get_current_dir(), Some(system.as_path()));
    assert_eq!(
        cmd.get_program(),
        system.join("OpenSSH/ssh.exe").as_os_str()
    );
}

#[test]
fn fallback_preserves_strict_openssh_checks() {
    let mut cfg = json!({"host":"lab","username":"dev","port":2222,
        "identityFile":"~/key","knownHostsFile":"~/trusted hosts"});
    let cmd = ssh(&cfg).unwrap();
    let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
    for arg in [
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oBatchMode=yes",
        "-oUserKnownHostsFile=\"~/trusted hosts\"",
        "~/key",
    ] {
        assert!(args.contains(&arg));
    }
    cfg["knownHostsFile"] = json!("bad\"file");
    assert!(ssh(&cfg).is_err());
}

#[test]
fn auto_monitor_respects_visibility_stop_and_new_connection_ids() {
    let shared = Shared::default();
    let mut pool = Workers::default();
    let mut cfg = json!({"autoDirect":true,"hosts":{},"opacity":85});
    let mut node = json!({"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
        "host":"localhost","port":22,"username":"dev","terminalIds":["1"]});
    sync(&shared, &mut pool, &json!([node]), &cfg);
    let key = shared.lock().unwrap().targets["lab"].clone();
    assert_eq!(shared.lock().unwrap().alpha, 216);
    assert!(pool.live.is_empty() && pool.unconfirmed.is_empty());
    // A previous automatic login failed. Repeated tree updates must not
    // initiate a second attempt while this terminal is still connected.
    pool.unconfirmed.insert(key.clone());
    shared
        .lock()
        .unwrap()
        .titles
        .set_windows(vec!["lab".into()]);
    sync(&shared, &mut pool, &json!([node]), &cfg);
    assert!(pool.live.is_empty() && pool.unconfirmed.contains(&key));
    shared.lock().unwrap().titles.set_windows(vec![]);
    node["connectionId"] = json!("new");
    sync(&shared, &mut pool, &json!([node]), &cfg);
    assert!(pool.unconfirmed.is_empty());
    assert_ne!(shared.lock().unwrap().targets["lab"], key);
    cfg["stopped"] = json!({"lab":true});
    sync(&shared, &mut pool, &json!([node]), &cfg);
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

// OxideTerm may terminate this process without running Drop. Join a private
// job before spawning OpenSSH so even a termination during spawn closes our
// children. The OS closes the sole, non-inheritable handle at process exit.
// Neither the OxideTerm parent nor independent SSH sessions are in this job.
#[cfg(windows)]
fn bind_ssh_lifetime() -> io::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::{JobObjects::*, Threading::GetCurrentProcess};

    static JOB: OnceLock<io::Result<OwnedHandle>> = OnceLock::new();
    // SAFETY: null security attributes create a non-inheritable handle, owned
    // only after a successful call. The zeroed limit struct contains only
    // numbers and the buffer stays valid for SetInformationJobObject.
    let job = JOB.get_or_init(|| unsafe {
        let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(handle);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            std::ptr::addr_of!(limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    });
    job.as_ref().map(|_| ()).map_err(|e| e.kind().into())
}

fn ssh(cfg: &Value) -> io::Result<Command> {
    if !matches(cfg, cfg) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        bind_ssh_lifetime()?;
        // Also covers disk scans. Never inherit the plugin installation directory.
        let system = crate::system_dir()?;
        let mut c = Command::new(system.join("OpenSSH/ssh.exe"));
        c.current_dir(system).creation_flags(0x08000000);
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
    if let Some(path) = cfg["knownHostsFile"].as_str().filter(|s| !s.is_empty()) {
        if path.contains('"') || path.contains(char::is_control) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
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

#[cfg(all(test, target_os = "linux"))]
#[test]
fn network_totals_skip_loopback_even_when_counters_fill_the_column() {
    // Linux uses fixed minimum widths, so the RX count can touch the colon.
    let fixture = r#"exec 3<<'NET'
    lo:987654321 0 0 0 0 0 0 0 123456789 0
  eth0:123456789 0 0 0 0 0 0 0 100 0
  eth1:      11 0 0 0 0 0 0 0  12 0
NET
exec 0<<'POLL'

POLL
"#;
    let script = include_str!("sample.sh").replace("/proc/net/dev", "/dev/fd/3");
    let out = Command::new("sh")
        .args(["-c", &format!("{fixture}{script}")])
        .output()
        .unwrap();
    assert!(out.status.success());
    let sample = String::from_utf8(out.stdout).unwrap();
    assert!(sample.lines().any(|line| line == "N 123456800 112"));
}
impl Drop for Scan {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Scan {
    pub fn begin(cfg: &Value, name: &str) -> io::Result<Self> {
        if !route::direct(cfg, name) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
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

#[test]
fn jump_host_blocks_default_saved_retry_and_fallback() {
    let shared = Shared::default();
    shared
        .lock()
        .unwrap()
        .titles
        .set_windows(vec!["lab".into()]);
    let tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active",
        "host":"lab.invalid","port":22,"username":"dev","terminalIds":["1"],"parentId":"jump"}]);
    let key = resolve(&tree)["lab"].clone();
    let mut pool = Workers::default();
    let mut cfg = json!({"autoDirect":true,"hosts":{}});
    for builtin in [true, false] {
        pool.retry(&key);
        pool.fallback
            .insert(key.clone(), endpoint(&tree[0]).unwrap());
        sync(&shared, &mut pool, &tree, &cfg);
        assert!(pool.health(&key, None) == Health::Blocked);
        assert!(pool.live.is_empty() && pool.fallback.is_empty() && pool.runtime.is_none());
        assert!(shared.lock().unwrap().stats.is_empty());
        cfg["hosts"]["lab"] = endpoint(&tree[0]).unwrap();
        cfg["hosts"]["lab"]["builtInSsh"] = json!(!builtin);
    }
    sync(&shared, &mut pool, &json!([]), &cfg);
    assert!(pool.blocked.is_empty());
}

#[cfg(test)]
mod regressions {
    use super::*;

    fn tree() -> Value {
        json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
          "host":"example.invalid","port":22,"username":"demo","terminalIds":["1"]}])
    }
    fn click(id: &str, value: &str) -> Value {
        json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":"glass-settings","type":"click","controlId":id,"value":value}})
    }
    fn sampling() -> Sampling {
        Sampling {
            poll: PollInterval::default(),
            fields: details::Fields::for_host(&Value::Null),
            top: processes::Options::for_host(&Value::Null),
        }
    }

    #[test]
    fn stop_cancels_now_despite_failed_missing_or_out_of_order_storage_replies() {
        for (saved, failure) in [(false, "error"), (true, "timeout"), (false, "mismatch")] {
            let tree = tree();
            let transport = endpoint(&tree[0]).unwrap();
            let mut cfg = json!({"hosts":{},"autoDirect":true});
            if saved {
                cfg["hosts"]["lab"] = transport.clone();
            }
            let key = resolve(&tree)["lab"].clone();
            let shared = Shared::default();
            let mut pool = Workers::default();
            let mut ui = settings::Settings::default();
            let original = json!({"status":"ok","value":cfg});
            ui.response("load-glass", &original).unwrap();
            update_monitors(&mut ui, &shared, &mut pool, &tree).unwrap();
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let (changes, _rx) = tokio::sync::mpsc::unbounded_channel();
            let (_tx, heartbeats) =
                watch::channel(Progress::Sample(Instant::now(), PollInterval::default()));
            pool.live.insert(
                key.clone(),
                Worker {
                    _owner: Owner::BuiltIn(rt.spawn(std::future::pending())),
                    backend: Backend::BuiltIn,
                    sampling: sampling(),
                    config: transport,
                    changes: Arc::new(changes),
                    confirmed: true,
                    exited: false,
                    heartbeats,
                },
            );
            let other = Key::default();
            {
                let mut state = shared.lock().unwrap();
                state.stats.entry(key.clone()).or_default();
                state.targets.insert("unrelated".into(), other.clone());
                state.stats.entry(other.clone()).or_default();
            }
            let stop = click(if saved { "remove-0" } else { "stopAuto" }, "lab");
            ui.handle_event(&stop, &shared, &mut pool).unwrap();
            assert!(pool.live.is_empty());
            assert!(!shared.lock().unwrap().stats.contains_key(&key));
            assert!(shared.lock().unwrap().stats.contains_key(&other));
            match failure {
                "error" => ui
                    .response("write-glass-1", &json!({"status":"error"}))
                    .unwrap(),
                "timeout" => ui
                    .check_timeout(Instant::now() + Duration::from_secs(15))
                    .unwrap(),
                _ => {
                    for i in 1..=4 {
                        update_monitors(&mut ui, &shared, &mut pool, &tree).unwrap();
                        ui.response(&format!("verify-1-{i}"), &original).unwrap();
                    }
                }
            }
            assert_eq!(ui.saved["stopped"]["lab"], true);
            ui.handle_event(&click("retrySave", ""), &shared, &mut pool)
                .unwrap();
            ui.response("verify-1-0", &original).unwrap();
            update_monitors(&mut ui, &shared, &mut pool, &tree).unwrap();
            assert!(shared.lock().unwrap().targets.is_empty());
            let persisted = ui.saved.clone();
            ui.response("verify-2-1", &json!({"status":"ok","value":persisted}))
                .unwrap();
            let mut reopened = settings::Settings::default();
            reopened
                .response("load-glass", &json!({"status":"ok","value":persisted}))
                .unwrap();
            assert!(profile(&reopened.saved, "lab", &tree[0]).is_none());
        }
    }

    #[test]
    fn hidden_proxy_route_needs_consent_even_for_an_old_profile() {
        let mut node = tree()[0].clone();
        let mut cfg = json!({"hosts":{}});
        assert!(route::root(&node));
        node["allowDirect"] = json!(true);
        node["autoDirect"] = json!(true);
        assert!(profile(&cfg, "lab", &node).is_none());
        cfg["hosts"]["lab"] = endpoint(&node).unwrap();
        assert!(profile(&cfg, "lab", &node).is_none());
        cfg["hosts"]["lab"]["allowDirect"] = json!(true);
        assert!(profile(&cfg, "lab", &node).is_some());
        node["port"] = json!(2222);
        assert!(profile(&cfg, "lab", &node).is_none());
        assert!(profile(&cfg, "other", &node).is_none());
        cfg["autoDirect"] = json!(true);
        assert!(profile(&cfg, "other", &node).is_some());
    }

    #[test]
    fn incomplete_replies_never_signal_a_sample_and_eventually_stop() {
        let key = resolve(&tree())["lab"].clone();
        let shared = Shared::default();
        shared.lock().unwrap().stats.entry(key.clone()).or_default();
        let (_changes, rx) = tokio::sync::mpsc::unbounded_channel();
        let (tx, heartbeats) = watch::channel(Progress::Starting(Instant::now()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let mut input = Vec::new();
        let data = b"C 100 30\nN 0 0\nT 111\nEND\n".repeat(3);
        let mut response = data.as_slice();
        rt.block_on(monitor(
            Connection::Pipes(&mut input, &mut response),
            shared.clone(),
            key.clone(),
            sampling(),
            rx,
            tx,
        ));
        assert!(matches!(*heartbeats.borrow(), Progress::Invalid));
        let state = shared.lock().unwrap();
        assert!(state.stats[&key].prev.is_none());
        assert!(state.stats[&key].points.is_empty());
    }

    fn test_worker(
        rt: &Runtime,
        heartbeats: watch::Receiver<Progress>,
    ) -> (Worker, tokio::sync::mpsc::UnboundedReceiver<Update>) {
        let (changes, rx) = tokio::sync::mpsc::unbounded_channel();
        let worker = Worker {
            _owner: Owner::BuiltIn(rt.spawn(std::future::pending())),
            backend: Backend::BuiltIn,
            config: endpoint(&tree()[0]).unwrap(),
            sampling: Sampling {
                poll: PollInterval::new(60).unwrap(),
                ..sampling()
            },
            changes: Arc::new(changes),
            confirmed: false,
            exited: false,
            heartbeats,
        };
        (worker, rx)
    }

    #[test]
    fn shorter_poll_uses_the_interval_of_the_last_real_sample_until_the_next_point() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let key = resolve(&tree())["lab"].clone();
        let shared = Shared::default();
        let mut cfg = json!({"hosts":{"lab":endpoint(&tree()[0]).unwrap()},"autoDirect":true});
        let old = PollInterval::new(60).unwrap();
        for (age, new) in [(30, 3), (55, 15), (5, 3)] {
            let mut pool = Workers::default();
            let (tx, heartbeats) = watch::channel(Progress::Sample(
                Instant::now() - Duration::from_secs(age),
                old,
            ));
            let (worker, mut updates) = test_worker(&rt, heartbeats);
            pool.live.insert(key.clone(), worker);
            cfg["hosts"]["lab"]["pollSeconds"] = json!(new);
            for _ in 0..2 {
                sync(&shared, &mut pool, &tree(), &cfg);
                assert!(pool.live[&key].confirmed);
            }
            assert!(
                matches!(updates.try_recv(), Ok(Update::Configure(s)) if s.poll.seconds()==new)
            );
            assert!(updates.try_recv().is_err());
            let poll = PollInterval::new(new).unwrap();
            tx.send(Progress::Sample(
                Instant::now() - poll.worker_timeout(),
                poll,
            ))
            .unwrap();
            sync(&shared, &mut pool, &tree(), &cfg);
            assert!(pool.live.is_empty());
        }
        let mut pool = Workers::default();
        let (_tx, heartbeats) =
            watch::channel(Progress::Starting(Instant::now() - Duration::from_secs(17)));
        let (worker, _updates) = test_worker(&rt, heartbeats);
        pool.live.insert(key.clone(), worker);
        sync(&shared, &mut pool, &tree(), &cfg);
        assert!(pool.health(&key, None) == Health::Invalid);
    }

    #[test]
    fn invalid_survives_two_unread_samples_and_sender_exit_until_retry() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let key = resolve(&tree())["lab"].clone();
        let shared = Shared::default();
        shared.lock().unwrap().stats.entry(key.clone()).or_default();
        let mut pool = Workers::default();
        let (tx, heartbeats) = watch::channel(Progress::Starting(Instant::now()));
        let (worker, updates) = test_worker(&rt, heartbeats);
        pool.live.insert(key.clone(), worker);
        let mut input = Vec::new();
        let good = |i| format!("C {} 20\nM 100 40\nN 0 0\nT {i}\nEND\n", 100 + i);
        let data = good(1) + &good(2) + &good(3) + &"C 200 10\nN 0 0\nT 10\nEND\n".repeat(3);
        let mut response = data.as_bytes();
        rt.block_on(monitor(
            Connection::Pipes(&mut input, &mut response),
            shared.clone(),
            key.clone(),
            Sampling {
                poll: PollInterval::new(1).unwrap(),
                ..sampling()
            },
            updates,
            tx,
        ));
        assert!(response.is_empty());
        assert_eq!(shared.lock().unwrap().stats[&key].points.len(), 2);
        for _ in 0..2 {
            sync(
                &shared,
                &mut pool,
                &tree(),
                &json!({"hosts":{},"autoDirect":true}),
            );
            assert!(pool.live.is_empty());
            assert!(pool.health(&key, None) == Health::Invalid);
        }
        pool.retry(&key);
        assert!(pool.health(&key, None) == Health::Waiting);
    }
}
