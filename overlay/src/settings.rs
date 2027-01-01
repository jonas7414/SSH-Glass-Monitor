use super::*;
use sampler::{Backend, Health};
use std::collections::BTreeMap;
const ROUTE_WARNING: &str =
    "Direct SSH paused. Check jump hosts, proxy rules, Include or Match, then retry.";
const PAGE_SIZE: usize = 8;
const MAX_SAVED: usize = 100;
const TAB: &str = "glass-settings";
pub const TITLE: &str = "SSH Glass Settings";
const PANEL: &str = "glass-panel";
const KEY: &str = "glassProfiles";

pub(super) fn refresh_clicked(event: &Value) -> bool {
    let p = &event["payload"];
    event["name"] == "ui.event"
        && p["surfaceKind"] == "tab"
        && p["surfaceId"] == TAB
        && p["type"] == "click"
        && p["controlId"] == "refreshSessions"
}

fn register(kind: &str, id: &str, schema: Value) -> io::Result<()> {
    let metadata = if kind == "tab" {
        json!({"tabId":id,"schema":schema})
    } else {
        json!({"panelId":id,"schema":schema})
    };
    emit(
        None,
        json!({"type":"registerContribution","registration":{"pluginId":PLUGIN_ID,"registrationId":id,"kind":kind,"metadata":metadata}}),
    )
}
pub(super) fn request(id: &str, ns: &str, method: &str, args: Value) -> io::Result<()> {
    emit(
        None,
        json!({"type":"callHostApi","requestId":id,"namespace":ns,"method":method,"args":args}),
    )
}
pub fn request_theme(seq: u64) -> io::Result<String> {
    let id = format!("theme-{seq}");
    request(&id, "theme", "getTokens", json!({}))?;
    Ok(id)
}
fn open() -> io::Result<()> {
    request("open-glass", "ui", "openTab", json!({"tabId":TAB}))
}
fn option(name: &str) -> Value {
    json!({"label":name,"value":name})
}

// Preserve both ends of long paths and profile names. The host renders
// tooltips as plain text, so a mount point cannot inject markup.
fn readout(id: &str, icon: &str, value: &str) -> Value {
    let mut item = json!({"kind":"readout","id":id,"icon":icon,"text":value});
    let len = value.chars().count();
    if len > 28 {
        let head: String = value.chars().take(13).collect();
        let tail: String = value.chars().skip(len - 14).collect();
        item["text"] = json!(format!("{head}…{tail}"));
        item["tooltip"] = json!(value);
    }
    item
}

#[derive(Clone, PartialEq)]
pub struct Preview {
    pub fields: details::Fields,
    pub top: processes::Options,
    pub mount: String,
    pub poll: PollInterval,
    pub opacity: u64,
}

impl Preview {
    fn layout(&self) -> String {
        let mount = if self.mount.chars().count() > 9 {
            format!("{}…", self.mount.chars().take(8).collect::<String>())
        } else {
            self.mount.clone()
        };
        let mut text = format!(
            "● Preview           Last {:>6}\nCPU     23.4%     ▁▂▄▃▂▅▆▃▂▃▂▂\nRAM     56.7%     ▃▃▃▄▄▄▄▄▄▄▄▄\nRX   1.2 MiB/s    ▁▆▂▂▃▂▁▂▁▄▂▃\nTX    82 KiB/s    ▂▁▃▂▁▁▅▂▃▁▁▂\nDisk  {mount:<9}  ██████░░░░ 62%",
            self.poll.chart_label()
        );
        for (name, value) in self.fields.example().rows {
            text.push_str(&format!("\n{name:<8}{value:>23}"));
        }
        text
    }
}

#[derive(PartialEq)]
struct Monitor {
    key: Key,
    health: Health,
    mounts: Vec<String>,
}

// Old hosts reject an entire contribution when any nested control is unknown.
// Until the version reply arrives, use only controls available on every host.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    #[default]
    Stacked,
    EventColumns,
    Columns,
    Current,
}

// Old manual installs may ignore engines.oxideterm. Never start a
// background sampler on hosts known to leave it running after Disable.
fn host_release(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()?
        .split('.');
    let release = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(release)
}

pub fn supported_host(version: &str) -> bool {
    host_release(version).is_some_and(|v| ((2, 0, 13)..(2, 8, 0)).contains(&v))
}

impl Layout {
    fn for_version(version: &str) -> Self {
        match host_release(version) {
            Some((2, minor, patch)) => match (minor, patch) {
                v if v >= (3, 3) => Self::Current,
                v if v >= (2, 5) => Self::Columns,
                v if v >= (2, 1) => Self::EventColumns,
                _ => Self::Stacked,
            },
            _ => Self::Stacked,
        }
    }

    fn adapt(self, controls: &mut Vec<Value>) {
        if self == Self::Current {
            return;
        }
        controls.retain_mut(|control| {
            match control["kind"].as_str() {
                Some("columns" | "actionRow") if self == Self::Stacked => {
                    control["kind"] = json!("stack");
                }
                Some("spacer") => return false,
                Some("readout") => {
                    // Legacy badges have a narrow fixed width. Keep longer
                    // messages and endpoint names in a literal text block.
                    let text = control["text"].take();
                    *control = if text.as_str().is_some_and(|s| s.chars().count() > 20) {
                        json!({"kind":"code","text":text})
                    } else {
                        json!({"kind":"statusBadge","label":text,"size":"small","tone":"neutral"})
                    };
                }
                _ => {}
            }
            if let Some(children) = control.get_mut("children").and_then(Value::as_array_mut) {
                self.adapt(children);
            }
            true
        });
    }
}

fn revision_matches(path: &std::path::Path, cfg: &Value) -> bool {
    let mut revision = String::new();
    match std::fs::File::open(path) {
        Ok(file) => {
            file.take(65).read_to_string(&mut revision).is_ok()
                && (1..=64).contains(&revision.len())
                && cfg["stopRevision"].as_str() == Some(revision.as_str())
        }
        Err(e) => e.kind() == io::ErrorKind::NotFound && cfg.get("stopRevision").is_none(),
    }
}

fn write_revision(path: &std::path::Path, revision: &str) -> io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    // A torn or empty marker also causes a fail-closed startup.
    let mut file = std::fs::File::create(path)?;
    file.write_all(revision.as_bytes())?;
    file.sync_all()
}

#[derive(Default)]
pub struct Settings {
    layout: Layout,
    pub saved: Value,
    hosts: BTreeMap<String, Value>,
    roots: HashSet<String>,
    selected: String,
    draft: Value,
    opacity: u64,
    disks: Vec<String>,
    scan: Option<sampler::Scan>,
    notice: String,
    last: Value,
    pending: Option<Value>,
    verify: usize,
    write_seq: u64,
    deadline: Option<Instant>,
    local_restriction: bool,
    // A host read-back is in-memory only. Keep a separate revision, never
    // hostnames or credentials, for detecting a rollback after a restart.
    revision_path: Option<std::path::PathBuf>,
    revision_failed: bool,
    recovered: bool,
    selection_seq: u64,
    page: usize,
    ready: bool,
    actual_size: bool,
    monitors: HashMap<String, Monitor>,
    monitor_changed: bool,
    pub retry: Option<Key>,
}
impl Settings {
    pub fn needs_session_events(&self) -> bool {
        matches!(self.layout, Layout::Stacked | Layout::EventColumns)
    }

    pub fn start(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            let Some(root) = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute())
            else {
                self.notice = "Cannot locate Local AppData. Monitoring paused.".into();
                return self.render();
            };
            self.revision_path = Some(root.join(PLUGIN_ID).join("stop-revision"));
        }
        self.opacity = 65;
        let subscribe = |id: &str, event: &str| {
            emit(
                None,
                json!({"type":"registerContribution","registration":{
                    "pluginId":PLUGIN_ID, "registrationId":id, "kind":"event-subscription",
                    "metadata":{"event":event}
                }}),
            )
        };
        subscribe("glass-theme", "app.themeChanged")?;
        if self.needs_session_events() {
            subscribe("glass-sessions", "sessions.treeChanged")?;
            subscribe("glass-layout", "ui.layoutChanged")?;
            subscribe("glass-recheck", legacy::CHECK)?;
        }
        register(
            "sidebar-panel",
            PANEL,
            json!({"kind":"form","title":"SSH Glass","sections":[{"id":"glass","controls":[
               {"kind":"row","children":[{"kind":"button","id":"open","label":"Settings","icon":"settings","variant":"outline","size":"small"}]},
               {"kind":"markdown","text":"Allow direct SSH in Settings before monitoring a host. OxideTerm may hide proxy settings. Sampling continues in background tabs. Use Stop in Settings to disconnect the monitor. Before uninstalling, disable SSH Glass in Plugin Manager and wait for oxide-hud.exe to exit. Drag the six dots to move or the lower-left corner to resize. Each server remembers its layout. Right-click the dots to reset."}
            ]}]}),
        )?;
        self.render()?;
        request("load-glass", "storage", "get", json!({"key":KEY}))
    }
    fn select(&mut self, name: String) {
        self.scan = None;
        self.selection_seq += 1;
        self.selected = name;
        let saved = &self.saved["hosts"][&self.selected];
        let mut draft = self.hosts.get(&self.selected).cloned().unwrap_or_default();
        if sampler::matches(&draft, saved) {
            draft = saved.clone();
            // Consent belongs to the verified endpoint, never to editable fields.
            draft.as_object_mut().unwrap().remove("allowDirect");
        }
        if draft.is_object() && draft["mount"].is_null() {
            draft["mount"] = json!("/");
        }
        self.draft = draft;
        self.update_disks();
        self.notice = String::new();
    }

    fn update_disks(&mut self) {
        self.disks = self
            .monitors
            .get(&self.selected)
            .filter(|m| !m.mounts.is_empty())
            .map_or_else(|| vec!["/".into()], |m| m.mounts.clone());
        if let Some(mount) = self.draft["mount"].as_str()
            && !self.disks.iter().any(|m| m == mount)
        {
            self.disks.truncate(127);
            self.disks.push(mount.into());
        }
    }

    // Keep the editor independent of sample values. A new reading only
    // affects the form when availability or the list of mount names changes.
    pub fn observe(&mut self, shared: &Shared, workers: &sampler::Workers) {
        let s = shared.lock().unwrap();
        self.monitor_changed |=
            self.monitors.contains_key(&self.selected) && !s.targets.contains_key(&self.selected);
        self.monitors.retain(|name, _| s.targets.contains_key(name));
        for (name, key) in &s.targets {
            let series = s.stats.get(key);
            let health = workers.health(key, series);
            let mounts = series.into_iter().flat_map(|v| v.disks.keys()).take(128);
            if self.monitors.get(name).is_some_and(|m| {
                m.key == *key && m.health == health && m.mounts.iter().eq(mounts.clone())
            }) {
                continue;
            }
            self.monitors.insert(
                name.clone(),
                Monitor {
                    key: key.clone(),
                    health,
                    mounts: mounts.cloned().collect(),
                },
            );
            if *name == self.selected {
                self.monitor_changed = true;
                if matches!(
                    health,
                    Health::Unavailable | Health::Invalid | Health::Blocked
                ) && self.pending.is_none()
                {
                    self.notice.clear();
                }
            }
        }
    }

    fn preview(&self) -> Preview {
        Preview {
            fields: details::Fields::for_host(&self.draft),
            top: processes::Options::for_host(&self.draft),
            mount: self.draft["mount"].as_str().unwrap_or("/").to_owned(),
            poll: PollInterval::for_host(&self.draft),
            opacity: self.opacity,
        }
    }

    #[cfg(windows)]
    pub fn sync_preview(&self, shared: &Shared) {
        let mut state = shared.lock().unwrap();
        if self.ready && state.placements.is_none() {
            state.placements = Some(placement::Book::load(&self.saved["placements"]));
        }
        state.preview = self.actual_size.then(|| self.preview());
    }
    pub fn response(&mut self, id: &str, r: &Value) -> io::Result<()> {
        if id == "glass-host-version" && r["status"] == "ok" {
            let layout = Layout::for_version(r["value"].as_str().unwrap_or_default());
            if self.layout != layout {
                self.layout = layout;
                if self.ready {
                    self.render()?;
                }
            }
        } else if id == "load-glass" && !self.ready {
            let value = &r["value"];
            if r["status"] != "ok"
                || !(value.is_null()
                    || (value["hosts"].is_object()
                        && value.get("stopped").is_none_or(Value::is_object)))
            {
                self.notice =
                    "Cannot read settings. Check permissions and reload the plugin.".into();
                return self.render();
            }
            self.saved = if value.is_null() {
                json!({"hosts":{},"opacity":65})
            } else {
                value.clone()
            };
            if let Some(path) = &self.revision_path
                && !revision_matches(path, &self.saved)
            {
                // Do this before the first sync, including automatic logins.
                // A stale file cannot tell us which host was stopped.
                self.saved["autoDirect"] = json!(false);
                for host in self.saved["hosts"].as_object_mut().unwrap().values_mut() {
                    if let Some(fields) = host.as_object_mut() {
                        fields.remove("allowDirect");
                    }
                }
                self.recovered = true;
            }
            self.opacity = self.saved["opacity"].as_u64().unwrap_or(65);
            self.ready = true;
            self.select(self.selected.clone());
            self.render()?;
        } else if self.pending.is_some() {
            // A late response from an older write (including a save overtaken
            // by Stop) cannot approve this write or roll back a local stop.
            if id == format!("write-glass-{}", self.write_seq) {
                if r["status"] != "ok" {
                    return self.failed_write();
                }
                if self.verify == 0 {
                    self.verify_write()?;
                }
            } else if let Some(n) = id
                .strip_prefix(&format!("verify-{}-", self.write_seq))
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n <= self.verify)
            {
                if r["status"] == "ok" && self.pending.as_ref() == Some(&r["value"]) {
                    self.deadline = None;
                    let approved = self.approved();
                    self.saved = self.pending.take().unwrap();
                    if self.approved() != approved {
                        self.selection_seq += 1;
                    }
                    self.notice = if self.local_restriction {
                        "Stopped locally. OxideTerm confirmed the change in memory only."
                    } else {
                        "Applied in OxideTerm. Disk save unconfirmed."
                    }
                    .into();
                    self.local_restriction = self.revision_failed;
                    self.recovered = false;
                    self.render()?;
                } else if n >= 4 {
                    return self.failed_write();
                }
            }
        }
        Ok(())
    }

    fn verify_write(&self) -> io::Result<()> {
        request(
            &format!("verify-{}-{}", self.write_seq, self.verify),
            "storage",
            "get",
            json!({"key":KEY}),
        )
    }

    fn failed_write(&mut self) -> io::Result<()> {
        self.deadline = None;
        self.pending = None;
        self.notice = "Save could not be verified. Check plugin permissions and try again.".into();
        self.render()
    }

    pub fn check_timeout(&mut self, now: Instant) -> io::Result<()> {
        if self.deadline.is_some_and(|limit| now >= limit) {
            self.failed_write()?;
        }
        Ok(())
    }

    pub fn refresh(&mut self, tree: &Value) -> io::Result<()> {
        let valid = resolve(tree);
        let mut roots = HashSet::new();
        let hosts = tree
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| {
                let name = node["label"].as_str()?;
                if !valid.contains_key(name) {
                    return None;
                }
                let endpoint = sampler::endpoint(node)?;
                if route::root(node) {
                    roots.insert(name.to_owned());
                }
                Some((name.to_owned(), endpoint))
            })
            .take(128)
            .collect();
        let mut dirty = std::mem::take(&mut self.monitor_changed);
        if dirty && self.scan.is_none() {
            self.update_disks();
        }
        if self.roots != roots {
            self.roots = roots;
            if !self.roots.contains(&self.selected) {
                self.scan = None;
            }
            dirty = true;
        }
        if self.hosts != hosts {
            self.hosts = hosts;
            dirty = true;
        }
        if !(self.hosts.is_empty() && self.selected.is_empty())
            && !self
                .hosts
                .get(&self.selected)
                .is_some_and(|v| sampler::matches(v, &self.draft))
        {
            self.select(self.hosts.keys().next().cloned().unwrap_or_default());
            dirty = true;
        }
        if let Some(mut disks) = self.scan.as_mut().and_then(|s| s.poll()) {
            dirty = true;
            self.scan = None;
            if disks.is_empty() {
                self.notice =
                    "No disks found. Check OpenSSH, the host fingerprint and key access.".into();
            } else {
                disks.sort();
                if !disks.iter().any(|m| self.draft["mount"] == *m) {
                    self.draft["mount"] = json!(disks[0]);
                }
                self.notice = format!(
                    "{} mount points found. Choose a disk and save.",
                    disks.len()
                );
                self.disks = disks;
            }
        }
        if self.pending.is_some() && self.verify < 4 {
            self.verify += 1;
            self.verify_write()?;
        }
        if dirty {
            self.render()?;
        }
        Ok(())
    }
    // Batch disk selections and completed placement gestures into one verified
    // write. Only disk selections can create a saved monitoring profile.
    // Never hold the lock during I/O.
    pub fn sync_controls(&mut self, shared: &Shared) -> io::Result<()> {
        if self.pending.is_some() {
            return Ok(());
        }
        let mut changes = vec![];
        #[cfg(any(windows, test))]
        let placement_changes;
        #[cfg(not(any(windows, test)))]
        let placement_changes: Option<Value> = None;
        {
            let mut state = shared.lock().unwrap();
            #[cfg(any(windows, test))]
            {
                placement_changes = state.placements.as_mut().and_then(placement::Book::changes);
            }
            let State { targets, stats, .. } = &mut *state;
            for (name, key) in targets {
                let Some(series) = stats.get_mut(key) else {
                    continue;
                };
                let saved = self.saved["hosts"][name.as_str()]["mount"]
                    .as_str()
                    .unwrap_or("/");
                if let Some(path) = series
                    .choice
                    .take()
                    .filter(|path| series.disks.contains_key(path) && path != saved)
                {
                    changes.push((name.clone(), path));
                } else if series.mount != saved {
                    series.mount = saved.to_owned();
                }
            }
        }
        if changes.is_empty() && placement_changes.is_none() {
            return Ok(());
        }
        let mut cfg = self.saved.clone();
        if let Some(rows) = placement_changes {
            cfg["placements"] = rows;
        }
        for (name, path) in changes {
            // A first explicit disk selection promotes an automatic session
            // to a saved profile. Never persist the settings editor's draft.
            if cfg["hosts"].get(&name).is_none() {
                let Some(endpoint) = self.hosts.get(&name) else {
                    continue;
                };
                if Self::full(&cfg, &name) {
                    self.notice =
                        "Saved host limit reached. Stop a saved profile to save another disk."
                            .into();
                    continue;
                }
                cfg["hosts"][&name] = endpoint.clone();
            }
            cfg["hosts"][&name]["mount"] = json!(path);
            if self.selected == name && sampler::matches(&self.draft, &cfg["hosts"][&name]) {
                self.draft["mount"] = json!(path);
                if !self.disks.contains(&path) {
                    self.disks.push(path);
                }
            }
        }
        if cfg != self.saved {
            self.save(cfg)?;
        }
        self.render()
    }
    fn full(cfg: &Value, name: &str) -> bool {
        cfg["hosts"]
            .as_object()
            .is_some_and(|m| m.len() >= MAX_SAVED && !m.contains_key(name))
    }
    fn automatic(&self) -> bool {
        self.hosts.contains_key(&self.selected)
            && self.saved["hosts"].get(&self.selected).is_none()
            && self.saved["stopped"].get(&self.selected).is_none()
    }
    fn approved(&self) -> bool {
        sampler::approved(&self.saved, &self.selected, &self.draft)
    }

    fn stop(
        &mut self,
        name: &str,
        shared: &Shared,
        workers: &mut sampler::Workers,
    ) -> io::Result<()> {
        // Restrictive changes apply before the first storage request. Only a
        // verified, explicit resume can remove a stop from this process.
        if self.selected == name {
            self.selection_seq += 1;
            self.scan = None;
        }
        workers.stop(shared, name);
        self.monitors.remove(name);
        // Apply only the restriction locally. Keep all unverified changes
        // (including a different host's resume) confined to the next write.
        let restrict = |cfg: &mut Value| {
            cfg["hosts"].as_object_mut().unwrap().remove(name);
            cfg["stopped"][name] = json!(true);
        };
        restrict(&mut self.saved);
        let mut cfg = self.pending.take().unwrap_or_else(|| self.saved.clone());
        restrict(&mut cfg);
        self.actual_size = false;
        self.local_restriction = true;
        self.save(cfg)
    }
    fn status_bar(&self) -> Value {
        let monitor = self.monitors.get(&self.selected);
        let stopped = self.saved["stopped"].get(&self.selected).is_some();
        let saved = &self.saved["hosts"][&self.selected];
        let unsaved = self.opacity != self.saved["opacity"].as_u64().unwrap_or(65)
            || sampler::prefer_builtin(saved) != sampler::prefer_builtin(&self.draft)
            || PollInterval::for_host(saved) != PollInterval::for_host(&self.draft)
            || self.draft["mount"].as_str().unwrap_or("/")
                != saved["mount"].as_str().unwrap_or("/")
            || details::Fields::for_host(saved) != details::Fields::for_host(&self.draft)
            || processes::Options::for_host(saved) != processes::Options::for_host(&self.draft)
            || ["identityFile", "knownHostsFile"]
                .iter()
                .any(|k| self.draft[*k].as_str().unwrap_or("") != saved[*k].as_str().unwrap_or(""));
        let (label, tone, message) = if stopped {
            ("Stopped", "neutral", "Save this host to resume monitoring.")
        } else if self.saved["hosts"]
            .get(&self.selected)
            .is_some_and(|cfg| !sampler::matches(&self.draft, cfg))
        {
            (
                "Review",
                "warning",
                "Connection changed. Verify the address and username before saving.",
            )
        } else if !self.roots.contains(&self.selected) && monitor.is_none() {
            ("Route blocked", "warning", ROUTE_WARNING)
        } else if !self.approved() {
            (
                "Approval needed",
                "warning",
                "Allow only if a separate direct SSH login is permitted.",
            )
        } else {
            match monitor.map(|m| m.health).unwrap_or(Health::Waiting) {
                Health::Live(_) if self.automatic() => {
                    ("Live", "success", "Using automatic settings.")
                }
                Health::Live(_) => ("Live", "success", "Using saved settings."),
                Health::Starting => ("Starting", "info", "Waiting for the first SSH readings…"),
                Health::Waiting => (
                    "Waiting",
                    "neutral",
                    "Show the SSH terminal to start monitoring.",
                ),
                Health::Blocked => ("Route blocked", "warning", ROUTE_WARNING),
                Health::Invalid => (
                    "No data",
                    "warning",
                    "No usable Linux counters. Check /proc and retry.",
                ),
                Health::Unavailable => (
                    "No data",
                    "warning",
                    "Check the host key, SSH access and Linux support.",
                ),
            }
        };
        let mut items = vec![
            json!({"kind":"statusBadge","label":label,"tone":tone,"strong":true}),
            json!({"kind":"readout","id":"notice","text":if self.notice.is_empty() {message} else {&self.notice}}),
        ];
        if !stopped && let Some(Health::Live(backend)) = monitor.map(|m| m.health) {
            let name = match backend {
                Backend::BuiltIn => "Built-in SSH",
                Backend::OpenSsh => "Windows OpenSSH",
                Backend::Fallback => "OpenSSH · fallback",
            };
            items.insert(
                1,
                json!({"kind":"statusBadge","tone":"info","size":"small","label":name}),
            );
        }
        if unsaved && !stopped && self.pending.is_none() {
            items.push(
                json!({"kind":"statusBadge","tone":"warning","label":"Unsaved","size":"small"}),
            );
        }
        items.push(json!({"kind":"spacer"}));
        if monitor.is_some_and(|m| {
            matches!(
                m.health,
                Health::Unavailable | Health::Invalid | Health::Blocked
            )
        }) && !stopped
        {
            items.push(json!({"kind":"button","id":"retry","label":"Retry","value":self.selected,
                "icon":"refresh-cw","variant":"outline","size":"small","disabled":self.pending.is_some()}));
        }
        if self.automatic() {
            items.push(json!({
                "kind":"button","id":"stopAuto","value":self.selected,"label":"Stop",
                "variant":"outline","size":"small","icon":"square"
            }));
        }
        json!({"kind":"toolbar","gap":"normal","children":items})
    }

    fn preview_button(&self) -> Value {
        json!({"kind":"row","children":[
            {"kind":"button","id":"preview","label":if self.actual_size {"Hide preview"} else {"Preview actual size"},
                "icon":"eye","variant":"outline","size":"small","disabled":self.pending.is_some()}
        ]})
    }
    fn editor(&self) -> Value {
        let hosts = self.hosts.keys().map(|n| option(n)).collect::<Vec<_>>();
        let disks = self.disks.iter().map(|m| option(m)).collect::<Vec<_>>();
        let intervals = PollInterval::CHOICES
            .into_iter()
            .map(|s| json!({"label":format!("{s} s  ·  {} chart", PollInterval::new(s).unwrap().chart_label()), "value":s.to_string()}))
            .collect::<Vec<_>>();
        let opacity = (10..=100)
            .step_by(5)
            .map(|v| json!({"label":format!("{v}%"),"value":v.to_string()}))
            .collect::<Vec<_>>();
        let endpoint = format!(
            "{}@{} · port {}",
            self.draft["username"].as_str().unwrap_or(""),
            self.draft["host"].as_str().unwrap_or(""),
            self.draft["port"]
        );
        let busy = self.scan.is_some() || self.pending.is_some();
        let key = if self.draft["identityFile"]
            .as_str()
            .is_some_and(|path| !path.is_empty())
        {
            json!({"kind":"button","id":"autoKey","label":"Use auto key","size":"small",
                "icon":"key-round","variant":"outline","disabled":busy})
        } else {
            json!({"kind":"statusBadge","label":"Auto key","tone":"info"})
        };
        let builtin = sampler::prefer_builtin(&self.draft);
        let mut connection = json!({
            "kind":"card","label":"Connection","gap":"normal","children":[
                {"kind":"select","id":"host","label":"SSH host","value":self.selected,
                    "options":hosts,"disabled":self.pending.is_some()},
                {"kind":"select","id":"pollSeconds","label":"SSH poll interval",
                    "value":PollInterval::for_host(&self.draft).seconds().to_string(),
                    "options":intervals,"disabled":busy},
                {"kind":"text","id":"knownHostsFile","label":"Known hosts file (optional)",
                    "placeholder":"Default OpenSSH known_hosts","disabled":self.pending.is_some(),
                    "value":self.draft["knownHostsFile"].as_str().unwrap_or("")},
                {"kind":"row","children":[
                    readout("endpoint", "server", &endpoint),
                    key
                ]},
                {"kind":"checkbox","id":"builtInSsh","label":"Prefer built-in SSH",
                    "value":builtin,"disabled":busy}
            ]
        });
        connection["children"].as_array_mut().unwrap().push(json!({
            "kind":"markdown",
            "text":"Direct SSH opens a separate login and keeps sampling in background tabs. OxideTerm may hide proxy settings. Only allow this host if direct access is permitted."
        }));
        if builtin {
            connection["children"].as_array_mut().unwrap().push(json!({
                "kind":"markdown",
                "text":"The plugin verifies the host before reading an unencrypted local key. Unsupported setups automatically use Windows OpenSSH."
            }));
        }
        let live_disks = self
            .monitors
            .get(&self.selected)
            .filter(|m| matches!(m.health, Health::Live(_)) && !m.mounts.is_empty());
        let mut actions = vec![];
        if live_disks.is_none() || self.scan.is_some() {
            actions.push(
                json!({"kind":"button","id":"scan","label":"Load disks","variant":"outline",
                "icon":"refresh-cw","size":"small","disabled":busy || !self.approved() || !self.roots.contains(&self.selected) || self.monitors.get(&self.selected).is_some_and(|m|m.health == Health::Blocked),"loading":self.scan.is_some()}),
            );
        }
        actions.push(
            json!({"kind":"button","id":"save","label":if self.approved() {"Save & monitor"} else {"Allow direct SSH & save"},"size":"small",
            "value":self.selection_seq.to_string(),
            "disabled":busy || !self.roots.contains(&self.selected),"loading":self.pending.is_some()}),
        );
        let disk_label = match live_disks.map(|m| m.mounts.len()) {
            Some(n) if n > 1 => format!("Disk · {n} mounts"),
            _ => "Disk".into(),
        };
        let mut overlay = json!({
            "kind":"card","label":"Overlay","gap":"normal","children":[
                {"kind":"select","id":"disk","label":disk_label,"value":self.draft["mount"],
                    "options":disks,"disabled":busy},
                {"kind":"select","id":"opacity","label":"Opacity · all hosts",
                    "value":self.opacity.to_string(),"options":opacity,"disabled":self.pending.is_some()},
                {"kind":"row","children":actions}
            ]
        });
        if cfg!(windows) {
            overlay["children"]
                .as_array_mut()
                .unwrap()
                .push(self.preview_button());
        }
        json!({"kind":"columns","gap":"spacious","children":[connection,overlay]})
    }

    fn appearance(&self) -> Value {
        let fields = details::OPTIONS
            .iter()
            .chain(processes::OPTIONS.iter())
            .map(|(id, label)| {
                json!({"kind":"checkbox","id":id,"label":label,
                "value":self.draft[*id] == true,"disabled":self.pending.is_some()})
            })
            .collect::<Vec<_>>();
        let preview = self.preview();
        json!({"kind":"columns","gap":"spacious","children":[
            {"kind":"card","label":"System details","gap":"normal","children":fields},
            {"kind":"card","label":format!("Sample preview · {}%",preview.opacity),
                "gap":"compact","children":[{"kind":"code","text":preview.layout()}]}
        ]})
    }

    fn saved_profiles(&mut self) -> Option<Value> {
        let saved = self.saved["hosts"].as_object().filter(|m| !m.is_empty())?;
        // Each profile needs several controls. Limit each page to stay within
        // the host's 64-child and 256-control bounds even with 100 profiles.
        let pages = saved.len().div_ceil(PAGE_SIZE);
        self.page = self.page.min(pages - 1);
        let start = self.page * PAGE_SIZE;
        let mut rows = vec![];
        for (i, (name, cfg)) in saved.iter().enumerate().skip(start).take(PAGE_SIZE) {
            let connected = self
                .hosts
                .get(name)
                .is_some_and(|h| sampler::matches(h, cfg));
            let mount = cfg["mount"].as_str().unwrap_or("/");
            rows.push(json!({"kind":"actionRow","gap":"normal","children":[
                {"kind":"row","gap":"compact","children":[
                    readout(&format!("host-{i}"), "server", name),
                    {"kind":"statusBadge","size":"small",
                        "label":if connected {"Connected"} else {"Offline"},
                        "tone":if connected {"success"} else {"neutral"}},
                    {"kind":"spacer"},
                    readout(&format!("mount-{i}"), "hard-drive", mount)
                ]},
                {"kind":"button","id":format!("remove-{i}"),"value":name,"label":"Stop",
                    "variant":"outline","size":"small","icon":"square"}
            ]}));
        }
        if pages > 1 {
            rows.push(json!({"kind":"row","children":[
                {"kind":"button","id":"prev","label":"Previous","size":"small","variant":"outline","disabled":self.page == 0},
                {"kind":"readout","id":"page","text":format!("{} / {pages}", self.page+1)},
                {"kind":"button","id":"next","label":"Next","size":"small","variant":"outline","disabled":self.page+1 == pages}
            ]}));
        }
        Some(json!({"kind":"card","label":format!("Saved hosts ({})",saved.len()),"children":rows}))
    }

    fn render(&mut self) -> io::Result<()> {
        let mut controls = vec![];
        if !self.ready && self.notice.is_empty() {
            controls.push(json!({"kind":"markdown","text":"Loading settings…"}));
        } else if self.ready && self.hosts.is_empty() {
            controls.push(json!({"kind":"emptyState","icon":"server","label":"Connect a Linux SSH host",
                "description":"Use a unique profile name. Split panes on the same SSH connection share one monitor."}));
        } else if self.ready {
            controls.push(self.status_bar());
            controls.push(self.editor());
        }
        if self.ready {
            if self.needs_session_events() {
                // Clicking sends ui.event, which also refreshes an empty tree.
                controls.push(json!({"kind":"row","children":[{"kind":"button",
                    "id":"refreshSessions","label":"Refresh sessions","size":"small","variant":"outline"}]}));
            }
            if self.recovered {
                controls.push(json!({"kind":"markdown","text":"Stop history could not be confirmed. Previous direct SSH approvals are paused. Review hosts before granting access again."}));
            }
            if self.local_restriction && self.pending.is_none() {
                controls.push(json!({"kind":"row","children":[
                    {"kind":"readout","id":"localOnly","text":if self.revision_failed {
                        "Stopped locally. Cannot write the restart safeguard. Monitoring may resume after restart."
                    } else {
                        "Stopped locally. Storage not confirmed. Retry saving."
                    }},
                    {"kind":"button","id":"retrySave","label":"Retry save","size":"small","variant":"outline"}
                ]}));
            }
            controls.push(json!({"kind":"card","label":"Automatic monitoring","children":[
                {"kind":"checkbox","id":"autoDirect","label":"Allow automatic direct SSH for all eligible hosts",
                "value":self.saved["autoDirect"]==true,"disabled":self.pending.is_some()},
                {"kind":"markdown","text":"Off by default. Turn on only if every host allows direct access without a proxy. Stopped hosts stay off. Turning this off keeps individual approvals."}
            ]}));
            controls.push(self.appearance());
            if self.hosts.is_empty() && cfg!(windows) {
                controls.push(self.preview_button());
            }
        }
        if (!self.ready || self.hosts.is_empty()) && !self.notice.is_empty() {
            controls.push(json!({"kind":"readout","id":"notice","icon":"info","text":self.notice}));
        }
        if let Some(saved) = self.saved_profiles() {
            controls.push(saved);
        }
        self.layout.adapt(&mut controls);
        let schema = json!({"kind":"form","componentVersion":1,"title":TITLE,
            "sections":[{"id":"profiles","controls":controls}]});
        if self.last != schema {
            register("tab", TAB, schema.clone())?;
            self.last = schema;
        }
        Ok(())
    }
    fn save(&mut self, mut cfg: Value) -> io::Result<()> {
        self.verify = 0;
        self.write_seq += 1;
        if (self.local_restriction || self.recovered)
            && let Some(path) = &self.revision_path
        {
            // Persist the guard first. If the host never writes this revision,
            // the next process will reject its stale direct-login grants.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let revision = format!("{now:x}-{:x}-{:x}", std::process::id(), self.write_seq);
            self.revision_failed = write_revision(path, &revision).is_err();
            cfg["stopRevision"] = json!(revision);
        }
        self.deadline = Some(Instant::now() + Duration::from_secs(12));
        self.notice = if self.needs_session_events() {
            "Return to the terminal to finish saving."
        } else {
            "Saving…"
        }
        .into();
        request(
            &format!("write-glass-{}", self.write_seq),
            "storage",
            "set",
            json!({"key":KEY,"value":cfg}),
        )?;
        self.pending = Some(cfg);
        Ok(())
    }
    #[cfg(test)]
    fn event(&mut self, event: &Value) -> io::Result<()> {
        self.handle_event(event, &Shared::default(), &mut sampler::Workers::default())
    }

    pub fn handle_event(
        &mut self,
        event: &Value,
        shared: &Shared,
        workers: &mut sampler::Workers,
    ) -> io::Result<()> {
        if event["name"] != "ui.event" {
            return Ok(());
        }
        let p = &event["payload"];
        let id = p["controlId"].as_str().unwrap_or("");
        if p["surfaceKind"] == "sidebarPanel"
            && p["surfaceId"] == PANEL
            && id == "open"
            && p["type"] == "click"
        {
            return open();
        }
        if p["surfaceKind"] != "tab"
            || p["surfaceId"] != TAB
            || !self.ready
            || (self.pending.is_some() && id != "stopAuto" && !id.starts_with("remove-"))
        {
            return Ok(());
        }
        let value = p["value"].as_str().unwrap_or("");
        if matches!(p["type"].as_str(), Some("change" | "input")) {
            self.notice.clear();
        }
        match (p["type"].as_str().unwrap_or(""), id) {
            ("click", "retrySave") if self.local_restriction => self.save(self.saved.clone())?,
            ("change", "autoDirect") if p["value"].is_boolean() => {
                // Invalidate the old button even when revoking immediately
                // changes the label before the storage reply arrives.
                self.selection_seq += 1;
                let mut cfg = self.saved.clone();
                cfg["autoDirect"] = p["value"].clone();
                if p["value"] == false {
                    self.scan = None;
                    self.saved = cfg.clone();
                    self.local_restriction = true;
                    let names: Vec<_> = shared.lock().unwrap().targets.keys().cloned().collect();
                    for name in names {
                        if !self
                            .hosts
                            .get(&name)
                            .is_some_and(|node| sampler::approved(&cfg, &name, node))
                        {
                            workers.stop(shared, &name);
                            self.monitors.remove(&name);
                        }
                    }
                }
                self.save(cfg)?;
            }
            ("click", "retry") if value == self.selected && self.approved() => {
                if let Some(m) = self.monitors.get_mut(value)
                    && matches!(
                        m.health,
                        Health::Unavailable | Health::Invalid | Health::Blocked
                    )
                    && self.saved["stopped"].get(value).is_none()
                {
                    self.retry = Some(m.key.clone());
                    m.health = Health::Waiting;
                    self.notice.clear();
                }
            }
            ("change", id)
                if details::OPTIONS
                    .iter()
                    .chain(processes::OPTIONS.iter())
                    .any(|(key, _)| *key == id) =>
            {
                if let Some(checked) = p["value"].as_bool() {
                    self.draft[id] = json!(checked);
                }
            }
            ("click", "preview") => self.actual_size = !self.actual_size,
            ("change", "host") if self.hosts.contains_key(value) => self.select(value.into()),
            ("change", "disk")
                if self.disks.iter().any(|m| m == value) && self.draft.is_object() =>
            {
                self.draft["mount"] = json!(value)
            }
            ("change", "pollSeconds") if self.draft.is_object() && self.scan.is_none() => {
                if let Some(poll) = value.parse().ok().and_then(PollInterval::new) {
                    self.draft["pollSeconds"] = json!(poll.seconds());
                }
            }
            ("change", "builtInSsh") if self.draft.is_object() && self.scan.is_none() => {
                if let Some(checked) = p["value"].as_bool() {
                    self.draft[id] = json!(checked);
                }
            }
            ("change", "opacity") => {
                if let Ok(n @ 10..=100) = value.parse::<u64>() {
                    self.opacity = n
                }
            }
            ("click", "autoKey") if self.scan.is_none() && self.draft.is_object() => {
                self.draft.as_object_mut().unwrap().remove("identityFile");
                self.notice = "Automatic key selection enabled. Save to apply.".into();
            }
            ("input", "knownHostsFile") if self.draft.is_object() => {
                self.scan = None;
                self.draft[id] = json!(value.trim().trim_matches('"'));
                // Refresh the badge on the next tree tick, not on every keystroke.
                self.monitor_changed = true;
                return Ok(());
            }
            ("click", "scan") if self.draft.is_object() && self.scan.is_none() => {
                let scan = if self.approved()
                    && self.roots.contains(&self.selected)
                    && self
                        .hosts
                        .get(&self.selected)
                        .is_some_and(|n| sampler::matches(n, &self.draft))
                    && self
                        .monitors
                        .get(&self.selected)
                        .is_none_or(|m| m.health != Health::Blocked)
                {
                    sampler::Scan::begin(&self.draft, &self.selected)
                } else {
                    Err(io::ErrorKind::PermissionDenied.into())
                };
                self.notice = match scan {
                    Ok(scan) => {
                        self.scan = Some(scan);
                        "Reading mount points…"
                    }
                    Err(e) if e.kind() == io::ErrorKind::PermissionDenied => ROUTE_WARNING,
                    Err(_) => "Unable to start OpenSSH. Check the client and file paths.",
                }
                .into();
            }
            ("click", "save")
                if self.draft.is_object()
                    && self.roots.contains(&self.selected)
                    && self.scan.is_none()
                    && value == self.selection_seq.to_string() =>
            {
                if Self::full(&self.saved, &self.selected) {
                    self.notice =
                        "Stop monitoring another profile before adding more than 100.".into();
                    return self.render();
                }
                let mut cfg = self.saved.clone();
                if let Some(stopped) = cfg.get_mut("stopped").and_then(Value::as_object_mut) {
                    stopped.remove(&self.selected);
                }
                self.selection_seq += 1;
                cfg["hosts"][&self.selected] = self.draft.clone();
                if self.saved["autoDirect"] != true
                    || self.saved["hosts"][&self.selected]["allowDirect"] == true
                        && sampler::matches(&self.draft, &self.saved["hosts"][&self.selected])
                {
                    cfg["hosts"][&self.selected]["allowDirect"] = json!(true);
                }
                cfg["opacity"] = json!(self.opacity);
                self.actual_size = false;
                self.save(cfg)?;
            }
            ("click", "prev") => self.page = self.page.saturating_sub(1),
            ("click", "next") => self.page += 1,
            ("click", "stopAuto") if self.automatic() && value == self.selected => {
                self.stop(value, shared, workers)?;
            }
            ("click", remove) if remove.starts_with("remove-") => {
                if let Some(index) = remove[7..].parse::<usize>().ok()
                    && let Some(map) = self.saved["hosts"].as_object()
                    // A stale click must not remove a different host after a list change.
                    && map.keys().nth(index).is_some_and(|name| name == value)
                {
                    self.stop(value, shared, workers)?;
                }
            }
            _ => return Ok(()),
        }
        self.render()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(s: &mut Settings, id: &str, value: &str) {
        s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"change","controlId":id,"value":value}})).unwrap();
    }

    #[test]
    fn geometry_writes_preserve_profiles_and_queue_behind_pending_saves() {
        let shared = Shared::default();
        let mut ui = Settings::default();
        let cfg = json!({"hosts":{},"stopped":{"other":true},"opacity":65});
        ui.response("load-glass", &json!({"status":"ok", "value":cfg}))
            .unwrap();
        let mut book = placement::Book::default();
        let area = placement::Area::new((0, 0, 1024, 720), 96, 150);
        let default = placement::Preference::default();
        let resized = area.drag(default, area.fit(default).unwrap(), -80, 41, true);
        book.remember("[example]:22", resized);
        shared.lock().unwrap().placements = Some(book);
        ui.sync_controls(&shared).unwrap();
        let first = ui.pending.clone().unwrap();
        assert_eq!(first["hosts"], cfg["hosts"]);
        assert_eq!(first["stopped"], cfg["stopped"]);
        assert_eq!(first["opacity"], cfg["opacity"]);
        assert_eq!(
            placement::Book::load(&first["placements"]).get("[example]:22"),
            resized
        );
        shared
            .lock()
            .unwrap()
            .placements
            .as_mut()
            .unwrap()
            .remember("[example]:22", default);
        ui.sync_controls(&shared).unwrap();
        assert_eq!(ui.pending.as_ref(), Some(&first));
        ui.response("verify-1-0", &json!({"status":"ok","value":first}))
            .unwrap();
        ui.sync_controls(&shared).unwrap();
        assert_eq!(ui.pending.as_ref().unwrap()["placements"], json!([]));
    }

    #[test]
    fn runtime_range_matches_manifest_and_excludes_hosts_without_shutdown() {
        let manifest: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        assert_eq!(manifest["engines"]["oxideterm"], ">=2.0.13, <2.8.0");
        for version in ["v2.0.13", "2.6.0", "2.7.0-beta.4"] {
            assert!(supported_host(version));
        }
        for version in ["2.0.10", "2.0.12", "2.8.0", "invalid"] {
            assert!(!supported_host(version));
        }
    }

    #[test]
    fn settings_use_only_controls_supported_by_the_host() {
        let mut s = Settings::default();
        let endpoint = json!({"host":"localhost","port":22,"username":"dev","mount":"/data"});
        let saved = json!({"hosts":{"lab":endpoint}});
        s.response("load-glass", &json!({"status":"ok","value":saved}))
            .unwrap();
        let tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
            "host":"localhost","port":22,"username":"dev","terminalIds":["1"]}]);
        s.refresh(&tree).unwrap();
        change(&mut s, "pollSeconds", "60");
        let draft = s.draft.clone();
        // Version discovery can finish after storage and the first user edit.
        for (version, expected) in [
            ("2.0.13", Layout::Stacked),
            ("2.2.0", Layout::Stacked),
            ("2.2.1", Layout::EventColumns),
            ("2.2.4", Layout::EventColumns),
            ("2.2.5", Layout::Columns),
            ("2.3.2", Layout::Columns),
            ("2.3.3", Layout::Current),
            ("2.6.0", Layout::Current),
            ("2.7.0-beta.2", Layout::Current),
            ("invalid", Layout::Stacked),
        ] {
            s.response(
                "glass-host-version",
                &json!({"status":"ok","value":version}),
            )
            .unwrap();
            assert_eq!(s.layout, expected);
            let schema = s.last.to_string();
            for kind in ["readout", "spacer"] {
                assert_eq!(
                    schema.contains(&format!(r#""kind":"{kind}""#)),
                    expected == Layout::Current
                );
            }
            for kind in ["columns", "actionRow"] {
                assert_eq!(
                    schema.contains(&format!(r#""kind":"{kind}""#)),
                    expected != Layout::Stacked
                );
            }
            for id in [
                "save",
                "builtInSsh",
                "host",
                "disk",
                "remove-0",
                "opacity",
                "pollSeconds",
            ] {
                assert!(schema.contains(&format!(r#""id":"{id}""#)));
            }
            assert!(schema.contains("dev@localhost") && schema.contains("/data"));
            assert_eq!(s.draft, draft);
            assert_eq!(s.saved, saved);
            assert!(s.pending.is_none());
        }
    }

    #[test]
    fn builtin_ssh_defaults_on_and_honors_a_saved_opt_out() {
        let node = json!({"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
            "host":"localhost","port":22,"username":"dev","terminalIds":["1"],"builtInSsh":false});
        let mut s = Settings::default();
        s.response("load-glass", &json!({"status":"ok","value":null}))
            .unwrap();
        s.refresh(&json!([node])).unwrap();
        assert!(sampler::prefer_builtin(&s.draft));
        assert!(s.editor().to_string().contains("unencrypted"));
        assert!(s.editor().to_string().contains("Prefer built-in SSH"));
        change(&mut s, "builtInSsh", "false");
        assert!(sampler::prefer_builtin(&s.draft));
        s.event(
            &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
            "type":"change","controlId":"builtInSsh","value":false}}),
        )
        .unwrap();
        assert!(!sampler::prefer_builtin(&s.draft));
        assert!(s.status_bar().to_string().contains("Unsaved"));
        assert!(s.editor().to_string().contains("\"scan\""));
        assert!(sampler::prefer_builtin(&s.saved["hosts"]["lab"]));
        s.event(
            &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
            "type":"click","controlId":"save","value":s.selection_seq.to_string()}}),
        )
        .unwrap();
        let write = s.pending.clone().unwrap();
        assert!(sampler::prefer_builtin(&s.saved["hosts"]["lab"]));
        s.response("verify-1-0", &json!({"status":"ok","value":write}))
            .unwrap();
        assert!(!sampler::prefer_builtin(&s.saved["hosts"]["lab"]));
    }

    #[test]
    fn details_preview_uses_draft_and_saves_only_the_selected_host() {
        let a = json!({"label":"alpha","id":"1","host":"localhost","port":22,"username":"dev",
            "terminalIds":["t"],"connectionId":"conn","connectionState":"active","parentId":null});
        let mut b = a.clone();
        b["label"] = json!("beta");
        b["id"] = json!("2");
        let tree = json!([a, b]);
        let saved = json!({"hosts":{"alpha":a,"beta":b},"opacity":70});
        let mut s = Settings::default();
        s.response("load-glass", &json!({"status":"ok","value":saved}))
            .unwrap();
        s.refresh(&tree).unwrap();
        change(&mut s, "host", "beta");
        change(&mut s, "showUsers", "true");
        assert!(!s.preview().layout().contains("Users"));
        for (i, (id, _)) in details::OPTIONS
            .iter()
            .chain(processes::OPTIONS.iter())
            .enumerate()
        {
            s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"change","controlId":id,"value":true}})).unwrap();
            let control = &s.appearance()["children"][0]["children"][i];
            assert_eq!(control["kind"], "checkbox");
            assert_eq!(control["value"], true);
        }
        change(&mut s, "opacity", "85");
        change(&mut s, "pollSeconds", "60");
        let sample = s.preview().layout();
        assert!(s.preview().top.enabled(processes::Metric::Cpu));
        assert!(s.preview().top.enabled(processes::Metric::Ram));
        assert_eq!(s.preview().opacity, 85);
        for expected in ["Uptime", "Boot", "Load avg", "Users", "20m"] {
            assert!(sample.contains(expected));
        }
        assert!(!sample.contains("localhost"));
        assert_eq!(
            sample
                .lines()
                .last()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>(),
            ["Users", "2"]
        );
        assert!(!sample.contains("alex"));
        assert!(!sample.contains("192.0.2.24"));
        s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"click","controlId":"preview"}})).unwrap();
        assert!(s.actual_size);
        assert_eq!(s.saved, saved);
        s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"click","controlId":"save","value":s.selection_seq.to_string()}})).unwrap();
        assert!(!s.actual_size);
        let write = s.pending.clone().unwrap();
        assert_eq!(write["hosts"]["alpha"], saved["hosts"]["alpha"]);
        s.response("verify-1-0", &json!({"status":"ok","value":write}))
            .unwrap();
        change(&mut s, "host", "alpha");
        assert!(s.preview().fields.example().rows.is_empty());
        assert!(!s.preview().top.enabled(processes::Metric::Cpu));
        assert!(!s.preview().top.enabled(processes::Metric::Ram));
        change(&mut s, "host", "beta");
        assert_eq!(s.preview().layout(), sample);
        assert!(s.preview().top.enabled(processes::Metric::Cpu));
        assert!(s.preview().top.enabled(processes::Metric::Ram));
    }

    #[test]
    fn polling_is_validated_saved_and_reloaded_per_host() {
        let mut s = Settings::default();
        let a = json!({"label":"a","id":"1","host":"localhost","port":22,"username":"dev",
            "terminalIds":["t"],"connectionId":"conn","connectionState":"active","parentId":null});
        let mut b = a.clone();
        b["label"] = json!("b");
        b["id"] = json!("2");
        let mut saved = json!({"hosts":{"a":a,"b":b},"opacity":70});
        saved["hosts"]["b"]["pollSeconds"] = json!(15);
        let tree = json!([a, b]);
        s.response("load-glass", &json!({"status":"ok","value":saved}))
            .unwrap();
        s.refresh(&tree).unwrap();
        let poll = |s: &Settings| s.editor()["children"][0]["children"][1].clone();
        assert_eq!(poll(&s)["id"], "pollSeconds");
        assert_eq!(poll(&s)["value"], "3");
        for seconds in PollInterval::CHOICES {
            change(&mut s, "pollSeconds", &seconds.to_string());
            assert_eq!(poll(&s)["value"], seconds.to_string());
        }
        for bad in ["0", "-1", "1.5", "99", "1; echo nope", ""] {
            change(&mut s, "pollSeconds", bad);
            assert_eq!(poll(&s)["value"], "60");
        }
        change(&mut s, "host", "b");
        assert_eq!(poll(&s)["value"], "15");
        change(&mut s, "host", "a");
        assert_eq!(poll(&s)["value"], "3");
        change(&mut s, "pollSeconds", "2");
        s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"click","controlId":"save","value":s.selection_seq.to_string()}})).unwrap();
        assert_eq!(s.saved, saved);
        let write = s.pending.clone().unwrap();
        assert_eq!(write["hosts"]["a"]["pollSeconds"], 2);
        assert_eq!(write["hosts"]["b"], saved["hosts"]["b"]);
        s.response("verify-1-0", &json!({"status":"ok","value":write}))
            .unwrap();
        let mut restored = Settings::default();
        restored
            .response("load-glass", &json!({"status":"ok","value":s.saved}))
            .unwrap();
        restored.refresh(&tree).unwrap();
        assert_eq!(poll(&restored)["value"], "2");
    }

    #[test]
    fn editor_keeps_actions_compact_and_together() {
        let s = Settings {
            draft: json!({"identityFile":"private-key-path"}),
            ..Settings::default()
        };
        let editor = s.editor();
        assert_eq!(editor["kind"], "columns");
        let cards = &editor["children"];
        let key = &cards[0]["children"][3]["children"][1];
        assert_eq!(key["id"], "autoKey");
        assert!(!editor.to_string().contains("private-key-path"));
        let actions = &cards[1]["children"][2];
        assert_eq!(actions["kind"], "row");
        assert_eq!(actions["children"][0]["id"], "scan");
        assert_eq!(actions["children"][1]["id"], "save");
        for button in [key, &actions["children"][0], &actions["children"][1]] {
            assert_eq!(button["size"], "small");
        }
    }

    #[test]
    fn saved_rows_show_full_paths_on_hover_and_stop_only_the_named_host() {
        let path = "/mnt/用於備份的掛載點/weekly-snapshots/2026";
        let mut s = Settings {
            ready: true,
            saved: json!({"hosts":{}}),
            ..Settings::default()
        };
        for n in 0..=PAGE_SIZE {
            s.saved["hosts"][format!("node{n:02}")] = json!({"mount":path});
        }
        let click = |s: &mut Settings, id: &str, value: &str| {
            s.event(
                &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
                "type":"click","controlId":id,"value":value}}),
            )
            .unwrap();
        };
        click(&mut s, "next", "");
        let saved = s.saved_profiles().unwrap();
        let row = &saved["children"][0]["children"];
        let mount = &row[0]["children"][3];
        assert_eq!(mount["tooltip"], path);
        assert!(mount["text"].as_str().unwrap().contains('…'));
        let stop = &row[1];
        assert_eq!(stop["label"], "Stop");
        let id = stop["id"].as_str().unwrap();
        click(&mut s, id, "node00");
        assert!(s.pending.is_none());
        let name = stop["value"].as_str().unwrap();
        click(&mut s, id, name);
        let saved = s.pending.clone().unwrap();
        assert!(saved["hosts"].get(name).is_none());
        assert_eq!(saved["hosts"]["node00"]["mount"], path);
        s.response("verify-1-0", &json!({"status":"ok","value":saved}))
            .unwrap();
        assert_eq!(s.page, 0);
    }

    #[test]
    fn profiles_follow_endpoints_and_isolate_drafts() {
        let mut s = Settings::default();
        let node = json!({"label":"a","id":"1","host":"localhost","port":22,"username":"dev","terminalIds":["t"],"connectionId":"conn","connectionState":"active","parentId":null});
        let mut second = node.clone();
        second["label"] = json!("b");
        second["id"] = json!("2");
        second["port"] = json!(2222);
        let mut profile = node.clone();
        profile["mount"] = json!("/backup pool");
        profile["identityFile"] = json!("key");
        s.response(
            "load-glass",
            &json!({"status":"ok","value":{"hosts":{"a":profile},"opacity":75}}),
        )
        .unwrap();
        s.refresh(&json!([node, second])).unwrap();
        assert_eq!(s.draft["mount"], "/backup pool");
        assert_eq!(s.opacity, 75);
        change(&mut s, "disk", "/unknown");
        assert_eq!(s.draft["mount"], "/backup pool");
        change(&mut s, "host", "b");
        assert_eq!(s.draft["mount"], "/");
        assert!(s.draft["identityFile"].is_null());
        change(&mut s, "opacity", "101");
        assert_eq!(s.opacity, 75);
        change(&mut s, "host", "a");
        assert_eq!(s.draft["identityFile"], "key");
        s.event(&json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,"type":"click","controlId":"autoKey"}})).unwrap();
        assert!(s.draft.get("identityFile").is_none());
        assert_eq!(s.saved["hosts"]["a"]["identityFile"], "key");
        assert_eq!(s.draft["mount"], "/backup pool");
        let mut changed = node;
        changed["username"] = json!("other");
        s.refresh(&json!([changed])).unwrap();
        assert!(s.draft["identityFile"].is_null());
        assert_eq!(s.draft["mount"], "/");
    }
    #[test]
    fn menu_change_is_scoped_and_persisted_after_verification() {
        let shared = Shared::default();
        let key = Key {
            node: "n".into(),
            connection: "c".into(),
        };
        let mut s = Settings {
            saved: json!({"hosts":{"alpha":{"mount":"/"},"beta":{"mount":"/"}},"opacity":75}),
            ..Settings::default()
        };
        {
            let mut state = shared.lock().unwrap();
            state.targets.insert("beta".into(), key.clone());
            let series = state.stats.entry(key).or_default();
            series.disks.insert("/".into(), Disk::percent(47));
            series.disks.insert("/data".into(), Disk::percent(84));
            series.choose("/data".into());
        }
        s.sync_controls(&shared).unwrap();
        let written = s.pending.clone().unwrap();
        assert_eq!(written["hosts"]["beta"]["mount"], "/data");
        assert_eq!(written["hosts"]["alpha"]["mount"], "/");
        assert_eq!(s.saved["hosts"]["beta"]["mount"], "/");
        s.response("verify-1-0", &json!({"status":"ok","value":written}))
            .unwrap();
        s.sync_controls(&shared).unwrap();
        assert_eq!(s.saved, written);
        assert!(s.pending.is_none());
    }

    #[test]
    fn stop_persists_for_both_automatic_and_saved_profiles_until_resumed() {
        let node = json!({"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
            "host":"localhost","port":22,"username":"dev","terminalIds":["1"]});
        let tree = json!([node]);
        let load = |saved: Value| {
            let mut s = Settings::default();
            s.response("load-glass", &json!({"status":"ok","value":saved}))
                .unwrap();
            s.refresh(&tree).unwrap();
            s
        };
        let click = |s: &mut Settings, id: &str, value: &str| {
            s.event(
                &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
                "type":"click","controlId":id,"value":value}}),
            )
            .unwrap();
        };
        let mut s = load(json!({"autoDirect":true,"hosts":{},"opacity":65}));
        assert!(s.automatic() && s.pending.is_none());
        assert_eq!(s.draft["mount"], "/");
        assert_eq!(s.opacity, 65);
        assert_eq!(
            s.status_bar()["children"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["id"],
            "stopAuto"
        );
        click(&mut s, "stopAuto", "other");
        assert!(s.pending.is_none());
        click(&mut s, "stopAuto", "lab");
        let mut stopped = load(s.pending.unwrap());
        assert_eq!(stopped.saved["stopped"]["lab"], true);
        assert!(!stopped.automatic());
        let token = stopped.selection_seq.to_string();
        click(&mut stopped, "save", &token);
        let mut resumed = load(stopped.pending.unwrap());
        assert!(resumed.saved["stopped"].get("lab").is_none());
        assert_eq!(resumed.saved["hosts"]["lab"]["host"], "localhost");
        click(&mut resumed, "remove-0", "lab");
        let stopped = load(resumed.pending.unwrap());
        assert_eq!(stopped.saved["stopped"]["lab"], true);
        assert!(stopped.saved["hosts"].get("lab").is_none());
        assert!(!stopped.automatic());
    }

    #[test]
    fn automatic_disk_choice_persists_only_the_endpoint_and_mount() {
        let tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
            "host":"localhost","port":2222,"username":"dev","terminalIds":["1"]}]);
        let mut s = Settings::default();
        s.response(
            "load-glass",
            &json!({"status":"ok","value":{"autoDirect":true,"hosts":{}}}),
        )
        .unwrap();
        s.refresh(&tree).unwrap();
        change(&mut s, "pollSeconds", "60");
        let shared = Shared::default();
        sampler::sync(&shared, &mut sampler::Workers::default(), &tree, &s.saved);
        s.sync_controls(&shared).unwrap();
        assert!(s.pending.is_none());
        // A hidden terminal has no sampler or series yet. Simulate the
        // allocation that happens when its window becomes visible.
        {
            let mut state = shared.lock().unwrap();
            assert!(state.stats.is_empty());
            let key = state.targets["lab"].clone();
            state.stats.entry(key).or_default();
        }
        s.sync_controls(&shared).unwrap();
        {
            let mut state = shared.lock().unwrap();
            let series = state.stats.values_mut().next().unwrap();
            assert_eq!(series.mount, "/");
            series.disks.insert("/".into(), Disk::percent(20));
            series.disks.insert("/data".into(), Disk::percent(60));
            series.choose("/data".into());
        }
        s.sync_controls(&shared).unwrap();
        assert_eq!(
            s.pending.unwrap()["hosts"]["lab"],
            json!({"host":"localhost","port":2222,"username":"dev","mount":"/data"})
        );
        assert_eq!(s.draft["mount"], "/data");
        assert_eq!(s.draft["pollSeconds"], 60);
    }

    #[test]
    fn live_mounts_and_feedback_follow_only_the_selected_host() {
        let mut s = Settings::default();
        s.response(
            "load-glass",
            &json!({"status":"ok","value":{"autoDirect":true,"hosts":{}}}),
        )
        .unwrap();
        let node = json!({"label":"lab","id":"n","connectionId":"c","connectionState":"active","parentId":null,
            "host":"localhost","port":2222,"username":"dev","terminalIds":["1"]});
        let mut other = node.clone();
        other["label"] = json!("other");
        other["id"] = json!("o");
        let tree = json!([node, other]);
        let key = resolve(&tree)["lab"].clone();
        s.monitors.insert(
            "lab".into(),
            Monitor {
                key: key.clone(),
                health: Health::Live(Backend::BuiltIn),
                mounts: vec!["/".into(), "/home".into()],
            },
        );
        s.refresh(&tree).unwrap();
        assert_eq!(s.disks, ["/", "/home"]);
        assert_eq!(s.status_bar()["children"][0]["label"], "Live");
        assert!(s.status_bar().to_string().contains("Built-in SSH"));
        s.monitors.get_mut("lab").unwrap().health = Health::Live(Backend::Fallback);
        assert!(s.status_bar().to_string().contains("OpenSSH · fallback"));
        assert!(!s.editor().to_string().contains("Load disks"));
        assert!(!s.status_bar().to_string().contains("Unsaved"));
        change(&mut s, "pollSeconds", "60");
        assert!(s.status_bar().to_string().contains("Unsaved"));
        assert!(s.editor().to_string().contains("20m chart"));
        change(&mut s, "host", "other");
        assert_eq!(s.disks, ["/"]);
        assert_eq!(s.status_bar()["children"][0]["label"], "Waiting");
        assert!(s.editor().to_string().contains("Load disks"));
        change(&mut s, "host", "lab");
        s.monitors.get_mut("lab").unwrap().health = Health::Unavailable;
        assert!(s.status_bar().to_string().contains("Retry"));
        for name in ["other", "lab"] {
            s.event(
                &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
                "type":"click","controlId":"retry","value":name}}),
            )
            .unwrap();
            assert_eq!(s.retry.is_some(), name == "lab");
        }
        assert_eq!(s.retry, Some(key));
        assert!(s.pending.is_none());
    }

    #[test]
    fn jump_host_cannot_scan_disks_even_with_a_direct_ui_event() {
        let mut s = Settings::default();
        s.response(
            "load-glass",
            &json!({"status":"ok","value":{"autoDirect":true,"hosts":{}}}),
        )
        .unwrap();
        let tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active",
            "host":"lab.invalid","port":22,"username":"dev","terminalIds":["1"],"parentId":"gateway"}]);
        let shared = Shared::default();
        let mut workers = sampler::Workers::default();
        update_monitors(&mut s, &shared, &mut workers, &tree).unwrap();
        assert_eq!(s.status_bar()["children"][0]["label"], "Route blocked");
        s.event(
            &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
            "type":"click","controlId":"scan"}}),
        )
        .unwrap();
        assert!(s.scan.is_none());
        assert_eq!(s.notice, ROUTE_WARNING);
    }

    #[test]
    fn approval_is_endpoint_bound_and_scan_cannot_bypass_it() {
        let mut ui = Settings::default();
        let mut tree = json!([{"label":"lab","id":"n","connectionId":"c","connectionState":"active",
            "host":"lab.invalid","port":22,"username":"dev","terminalIds":["1"],"parentId":null}]);
        ui.response("load-glass", &json!({"status":"ok","value":null}))
            .unwrap();
        ui.refresh(&tree).unwrap();
        let click = |id: &str, token: u64| {
            json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
            "type":"click","controlId":id,"value":token.to_string()}})
        };
        ui.event(&click("scan", 0)).unwrap();
        assert!(ui.scan.is_none() && !ui.approved());
        let stale = ui.selection_seq;
        tree[0]["port"] = json!(2222);
        ui.refresh(&tree).unwrap();
        ui.event(&click("save", stale)).unwrap();
        assert!(ui.pending.is_none());
        for i in 1..=2 {
            ui.event(&click("save", ui.selection_seq)).unwrap();
            let saved = ui.pending.clone().unwrap();
            assert_eq!(saved["hosts"]["lab"]["allowDirect"], true);
            ui.response(
                &format!("verify-{i}-0"),
                &json!({"status":"ok","value":saved}),
            )
            .unwrap();
            assert!(ui.approved());
        }
        tree[0]["username"] = json!("new");
        ui.refresh(&tree).unwrap();
        assert!(!ui.approved());
    }

    #[test]
    fn save_requires_matching_readback() {
        let mut s = Settings::default();
        let cfg = json!({"hosts":{},"opacity":45});
        s.save(cfg.clone()).unwrap();
        s.refresh(&json!([])).unwrap();
        s.response("verify-1-1", &json!({"status":"ok","value":null}))
            .unwrap();
        assert!(s.saved.is_null());
        s.refresh(&json!([])).unwrap();
        s.response("verify-1-2", &json!({"status":"ok","value":cfg}))
            .unwrap();
        assert_eq!(s.saved, cfg);
        assert!(s.pending.is_none());
    }

    fn two_hosts(path: Option<std::path::PathBuf>, config: &Value) -> Settings {
        let mut s = Settings {
            revision_path: path,
            ..Settings::default()
        };
        s.response("load-glass", &json!({"status":"ok","value":config}))
            .unwrap();
        let tree: Vec<_> = ["a", "b"]
            .iter()
            .map(|name| {
                json!({
                    "label":name,"id":name,"connectionId":name,"terminalIds":[name],
                    "connectionState":"active","parentId":null,
                    "host":format!("{name}.invalid"),"port":22,"username":"demo"
                })
            })
            .collect();
        s.refresh(&json!(tree)).unwrap();
        s
    }

    fn pair_config() -> Value {
        json!({"autoDirect":true,"hosts":{
            "a":{"host":"a.invalid","port":22,"username":"demo","pollSeconds":3,"allowDirect":true},
            "b":{"host":"b.invalid","port":22,"username":"demo","pollSeconds":3}
        }})
    }

    fn action(s: &mut Settings, kind: &str, id: &str, value: Value) {
        s.event(
            &json!({"name":"ui.event","payload":{"surfaceKind":"tab","surfaceId":TAB,
            "type":kind,"controlId":id,"value":value}}),
        )
        .unwrap();
    }

    fn confirm(s: &mut Settings) {
        let id = format!("verify-{}-0", s.write_seq);
        let value = s.pending.clone().unwrap();
        s.response(&id, &json!({"status":"ok","value":value}))
            .unwrap();
        assert!(s.pending.is_none());
    }

    #[test]
    fn a_cached_stop_readback_cannot_authorize_ssh_from_an_older_file() {
        let dir = std::env::temp_dir().join(format!("glass-guard-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("revision");
        let load = |cfg: &Value| two_hosts(Some(file.clone()), cfg);
        let old = pair_config();
        let mut s = load(&old);
        assert!(s.approved());
        action(&mut s, "click", "remove-0", json!("a"));
        confirm(&mut s);
        assert!(s.notice.contains("memory only"));
        let updated = s.saved.clone();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            updated["stopRevision"].as_str().unwrap()
        );
        let fresh = load(&updated);
        assert!(
            !fresh.recovered
                && fresh.saved["stopped"]["a"] == true
                && fresh.saved["autoDirect"] == true
        );
        let mut stale = load(&old);
        assert!(stale.recovered && !stale.approved());
        assert_eq!(stale.saved["autoDirect"], false);
        assert!(stale.saved["hosts"]["a"].get("allowDirect").is_none());
        assert!(stale.last.to_string().contains("Stop history"));
        let token = stale.selection_seq.to_string();
        action(&mut stale, "click", "save", json!(token));
        confirm(&mut stale);
        assert!(load(&stale.saved).approved());
        assert!(!load(&updated).approved());
        std::fs::write(&file, b"").unwrap();
        assert!(load(&stale.saved).recovered);
        std::fs::remove_file(&file).unwrap();
        assert!(load(&stale.saved).recovered);
        // Simulate a filesystem that cannot create the marker.
        std::fs::create_dir(&file).unwrap();
        action(&mut s, "change", "autoDirect", json!(false));
        confirm(&mut s);
        assert!(s.revision_failed && s.last.to_string().contains("retrySave"));
        std::fs::remove_dir(&file).unwrap();
        action(&mut s, "click", "retrySave", json!(""));
        confirm(&mut s);
        assert!(!s.revision_failed && !load(&s.saved).recovered);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn stop_resume_and_global_revoke_are_independent_of_editor_navigation() {
        for switch in [true, false] {
            let mut s = two_hosts(None, &pair_config());
            assert!(s.draft.get("allowDirect").is_none());
            action(&mut s, "click", "remove-0", json!("a"));
            confirm(&mut s);
            if switch {
                change(&mut s, "host", "b");
                change(&mut s, "host", "a");
            }
            let token = s.selection_seq.to_string();
            action(&mut s, "click", "save", json!(token));
            confirm(&mut s);
            assert!(s.saved["hosts"]["a"].get("allowDirect").is_none());
            let stale = s.selection_seq.to_string();
            action(&mut s, "change", "autoDirect", json!(false));
            confirm(&mut s);
            assert!(!s.approved());
            action(&mut s, "click", "save", json!(stale));
            assert!(s.pending.is_none() && !s.approved());
            let fresh = s.selection_seq.to_string();
            action(&mut s, "click", "save", json!(fresh));
            confirm(&mut s);
            assert!(s.approved());
        }
    }

    #[test]
    fn stop_merges_with_unverified_profile_disk_and_layout_without_early_activation() {
        let mut s = two_hosts(None, &pair_config());
        let mut first = s.saved.clone();
        first["hosts"]["a"]["pollSeconds"] = json!(60);
        first["hosts"]["a"]["mount"] = json!("/data");
        first["placements"] = json!([["[a.invalid]:22", 282, 20, 3000]]);
        s.save(first.clone()).unwrap();
        s.response("write-glass-1", &json!({"status":"ok"}))
            .unwrap();
        action(&mut s, "click", "remove-1", json!("b"));
        assert_eq!(s.saved["stopped"]["b"], true);
        assert_eq!(s.saved["hosts"]["a"]["pollSeconds"], 3);
        s.response("verify-1-0", &json!({"status":"ok","value":first}))
            .unwrap();
        assert_eq!(s.saved["hosts"]["a"]["pollSeconds"], 3);
        confirm(&mut s);
        assert_eq!(s.saved["hosts"]["a"], first["hosts"]["a"]);
        assert_eq!(s.saved["placements"], first["placements"]);
        assert!(s.saved["hosts"].get("b").is_none());
        assert_eq!(s.saved["stopped"]["b"], true);
    }

    #[test]
    fn stopping_same_host_overrides_its_pending_save() {
        let mut s = two_hosts(None, &pair_config());
        change(&mut s, "pollSeconds", "60");
        let token = s.selection_seq.to_string();
        action(&mut s, "click", "save", json!(token));
        action(&mut s, "click", "remove-0", json!("a"));
        confirm(&mut s);
        assert!(s.saved["hosts"].get("a").is_none());
        assert_eq!(s.saved["stopped"]["a"], true);
    }
}
