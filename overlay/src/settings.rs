use super::*;
use std::collections::BTreeMap;
const TAB: &str = "glass-settings";
const PANEL: &str = "glass-panel";
const KEY: &str = "glassProfiles";
const ID: &str = "io.github.oxide-hud";

fn register(kind: &str, id: &str, schema: Value) -> io::Result<()> {
    let metadata = if kind == "tab" {
        json!({"tabId":id,"schema":schema})
    } else {
        json!({"panelId":id,"schema":schema})
    };
    emit(
        None,
        json!({"type":"registerContribution","registration":{"pluginId":ID,"registrationId":id,"kind":kind,"metadata":metadata}}),
    )
}
fn request(id: &str, ns: &str, method: &str, args: Value) -> io::Result<()> {
    emit(
        None,
        json!({"type":"callHostApi","requestId":id,"namespace":ns,"method":method,"args":args}),
    )
}
fn open() -> io::Result<()> {
    request("open-glass", "ui", "openTab", json!({"tabId":TAB}))
}
fn option(name: &str) -> Value {
    json!({"label":name,"value":name})
}

#[derive(Default)]
pub struct Settings {
    pub saved: Value,
    hosts: BTreeMap<String, Value>,
    selected: String,
    draft: Value,
    opacity: u64,
    disks: Vec<String>,
    scan: Option<sampler::Scan>,
    notice: String,
    last: Value,
    pending: Option<Value>,
    verify: usize,
    ready: bool,
}
impl Settings {
    pub fn start(&mut self) -> io::Result<()> {
        self.opacity = 65;
        register(
            "sidebar-panel",
            PANEL,
            json!({"kind":"form","title":"SSH Glass","sections":[{"id":"glass","controls":[
               {"kind":"button","id":"open","label":"SSH Glass Settings"},
               {"kind":"markdown","text":"Drag the six-dot handle to move the overlay. Right-click it to reset."}
            ]}]}),
        )?;
        self.render()?;
        request("load-glass", "storage", "get", json!({"key":KEY}))
    }
    fn select(&mut self, name: String) {
        self.scan = None;
        self.selected = name;
        let saved = &self.saved["hosts"][&self.selected];
        let mut draft = self.hosts.get(&self.selected).cloned().unwrap_or_default();
        if sampler::matches(&draft, saved) {
            draft = saved.clone();
        }
        if draft.is_object() && draft["mount"].is_null() {
            draft["mount"] = json!("/");
        }
        self.disks = vec!["/".into()];
        if let Some(m) = draft["mount"].as_str().filter(|m| *m != "/") {
            self.disks.push(m.into())
        }
        self.draft = draft;
        self.notice = String::new();
    }
    pub fn response(&mut self, id: &str, r: &Value) -> io::Result<()> {
        if id == "load-glass" && !self.ready {
            if r["status"] != "ok" || !(r["value"].is_null() || r["value"]["hosts"].is_object()) {
                self.notice =
                    "Cannot read settings. Check permissions and reload the plugin.".into();
                self.render()?;
                return open();
            }
            let first = r["value"].is_null();
            self.saved = if first {
                json!({"hosts":{},"opacity":65})
            } else {
                r["value"].clone()
            };
            self.opacity = self.saved["opacity"].as_u64().unwrap_or(65);
            self.ready = true;
            self.select(self.selected.clone());
            self.render()?;
            if first {
                open()?;
            }
        } else if id == format!("verify-{}", self.verify) && self.pending.is_some() {
            if r["status"] == "ok" && self.pending.as_ref() == Some(&r["value"]) {
                let saved = self.pending.take().unwrap();
                self.notice = if saved["hosts"].as_object().map_or(0, |m| m.len())
                    < self.saved["hosts"].as_object().map_or(0, |m| m.len())
                {
                    "Monitoring stopped."
                } else {
                    "Saved. Return to the SSH terminal to see the overlay."
                }
                .into();
                self.saved = saved;
            } else if self.verify >= 4 {
                self.pending = None;
                self.notice =
                    "Save could not be verified. Check plugin permissions and try again.".into();
            }
            self.render()?;
        }
        Ok(())
    }
    pub fn refresh(&mut self, tree: &Value) -> io::Result<()> {
        let valid = resolve(tree);
        self.hosts = tree
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| {
                let name = node["label"].as_str()?;
                if !valid.contains_key(name) || !sampler::matches(node, node) {
                    return None;
                }
                Some((
                    name.to_owned(),
                    json!({"host":node["host"],"username":node["username"],"port":node["port"]}),
                ))
            })
            .take(128)
            .collect();
        if !(self.hosts.is_empty() && self.selected.is_empty())
            && !self
                .hosts
                .get(&self.selected)
                .is_some_and(|v| sampler::matches(v, &self.draft))
        {
            self.select(self.hosts.keys().next().cloned().unwrap_or_default());
        }
        if let Some(mut disks) = self.scan.as_mut().and_then(|s| s.poll()) {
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
        if self.pending.is_some() {
            self.verify += 1;
            request(
                &format!("verify-{}", self.verify),
                "storage",
                "get",
                json!({"key":KEY}),
            )?;
        }
        self.render()
    }
    // Apply menu selections only to the current session, and batch simultaneous
    // changes into one verified storage write. Never hold the lock during I/O.
    pub fn sync_disks(&mut self, shared: &Shared) -> io::Result<()> {
        if self.pending.is_some() {
            return Ok(());
        }
        let mut changes = vec![];
        {
            let mut state = shared.lock().unwrap();
            let State { targets, stats, .. } = &mut *state;
            for (name, key) in targets {
                let series = stats.entry(key.clone()).or_default();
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
        if changes.is_empty() {
            return Ok(());
        }
        let mut cfg = self.saved.clone();
        for (name, path) in changes {
            cfg["hosts"][&name]["mount"] = json!(path);
            if self.selected == name && sampler::matches(&self.draft, &cfg["hosts"][&name]) {
                self.draft["mount"] = json!(path);
                if !self.disks.contains(&path) {
                    self.disks.push(path);
                }
            }
        }
        self.save(cfg)?;
        self.render()
    }
    fn render(&mut self) -> io::Result<()> {
        let mut controls = vec![];
        if !self.ready && self.notice.is_empty() {
            controls.push(json!({"kind":"markdown","text":"Loading plugin settings…"}));
        } else if !self.ready || self.hosts.is_empty() {
            controls.push(json!({"kind":"markdown","text":"Connect a Linux SSH terminal first. Use a unique profile name and one terminal per node. This list refreshes automatically."}));
        } else {
            let hosts = self.hosts.keys().map(|n| option(n)).collect::<Vec<_>>();
            let disks = self.disks.iter().map(|m| option(m)).collect::<Vec<_>>();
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
            controls.extend([
       json!({"kind":"select","id":"host","label":"SSH host","value":self.selected,"options":hosts,"disabled":self.pending.is_some()}),
       json!({"kind":"statusBadge","label":endpoint,"text":endpoint,"tone":"info"}),
            ]);
            if self.draft["identityFile"]
                .as_str()
                .is_some_and(|path| !path.is_empty())
            {
                controls.push(json!({"kind":"button","id":"autoKey","label":"Use automatic SSH key instead of saved key","disabled":busy}));
            } else {
                controls.push(json!({"kind":"markdown","text":"SSH key · Automatic (OpenSSH config, agent or default keys)"}));
            }
            controls.extend([
       json!({"kind":"text","id":"knownHostsFile","label":"Known hosts file (optional)","placeholder":"Use OpenSSH known_hosts","value":self.draft["knownHostsFile"].as_str().unwrap_or("")}),
       json!({"kind":"button","id":"scan","label":"Load disks","disabled":busy}),
       json!({"kind":"select","id":"disk","label":"Disk","value":self.draft["mount"],"options":disks,"disabled":busy}),
       json!({"kind":"select","id":"opacity","label":"Overlay opacity · all hosts","value":self.opacity.to_string(),"options":opacity}),
       json!({"kind":"button","id":"save","label":"Save and monitor","disabled":busy}),
       ]);
        }
        if !self.notice.is_empty() {
            controls.push(json!({"kind":"markdown","text":self.notice}));
        }
        if let Some(saved) = self.saved["hosts"].as_object() {
            for (i, (name, c)) in saved.iter().take(100).enumerate() {
                controls.push(json!({"kind":"button","id":format!("remove-{i}"),"label":format!("Stop monitoring  ·  {name}  ·  {}",c["mount"].as_str().unwrap_or("/")),"disabled":self.pending.is_some()}));
            }
        }
        let schema = json!({"kind":"form","title":"SSH Glass Settings","description":"Load disks and monitoring use a separate OpenSSH connection. Verify the host key first. Never enter a password here.","sections":[{"id":"profiles","controls":controls}]});
        if self.last != schema {
            register("tab", TAB, schema.clone())?;
            self.last = schema;
        }
        Ok(())
    }
    fn save(&mut self, cfg: Value) -> io::Result<()> {
        self.verify = 0;
        self.notice = "Saving…".into();
        request(
            "write-glass",
            "storage",
            "set",
            json!({"key":KEY,"value":cfg}),
        )?;
        self.pending = Some(cfg);
        Ok(())
    }
    pub fn event(&mut self, event: &Value) -> io::Result<()> {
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
            || self.pending.is_some()
        {
            return Ok(());
        }
        let value = p["value"].as_str().unwrap_or("");
        match (p["type"].as_str().unwrap_or(""), id) {
            ("change", "host") if self.hosts.contains_key(value) => self.select(value.into()),
            ("change", "disk")
                if self.disks.iter().any(|m| m == value) && self.draft.is_object() =>
            {
                self.draft["mount"] = json!(value)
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
                return Ok(());
            }
            ("click", "scan") if self.draft.is_object() && self.scan.is_none() => {
                self.scan = sampler::Scan::begin(&self.draft).ok();
                self.notice = if self.scan.is_some() {
                    "Reading mount points…"
                } else {
                    "Unable to start OpenSSH. Check the client and file paths."
                }
                .into();
            }
            ("click", "save") if self.draft.is_object() && self.scan.is_none() => {
                if self.saved["hosts"][&self.selected].is_null()
                    && self.saved["hosts"]
                        .as_object()
                        .is_some_and(|map| map.len() >= 100)
                {
                    self.notice =
                        "Stop monitoring another profile before adding more than 100.".into();
                    return self.render();
                }
                let mut cfg = self.saved.clone();
                cfg["hosts"][&self.selected] = self.draft.clone();
                cfg["opacity"] = json!(self.opacity);
                self.save(cfg)?;
            }
            ("click", remove) if remove.starts_with("remove-") => {
                let mut cfg = self.saved.clone();
                if let Some(index) = remove[7..].parse::<usize>().ok()
                    && let Some(map) = cfg["hosts"].as_object_mut()
                    && let Some(name) = map.keys().nth(index).cloned()
                {
                    map.remove(&name);
                    self.save(cfg)?;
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
    fn profiles_follow_endpoints_and_isolate_drafts() {
        let mut s = Settings::default();
        let node = json!({"label":"a","id":"1","host":"localhost","port":22,"username":"dev","terminalIds":["t"],"connectionId":"conn","connectionState":"active"});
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
            session: "s".into(),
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
            series.disks.insert("/".into(), "47%".into());
            series.disks.insert("/data".into(), "84%".into());
            series.choose("/data".into());
        }
        s.sync_disks(&shared).unwrap();
        let written = s.pending.clone().unwrap();
        assert_eq!(written["hosts"]["beta"]["mount"], "/data");
        assert_eq!(written["hosts"]["alpha"]["mount"], "/");
        assert_eq!(s.saved["hosts"]["beta"]["mount"], "/");
        s.response("verify-0", &json!({"status":"ok","value":written}))
            .unwrap();
        s.sync_disks(&shared).unwrap();
        assert_eq!(s.saved, written);
        assert!(s.pending.is_none());
    }

    #[test]
    fn save_requires_matching_readback() {
        let mut s = Settings::default();
        let cfg = json!({"hosts":{},"opacity":45});
        s.save(cfg.clone()).unwrap();
        s.refresh(&json!([])).unwrap();
        s.response("verify-1", &json!({"status":"ok","value":null}))
            .unwrap();
        assert!(s.saved.is_null());
        s.refresh(&json!([])).unwrap();
        s.response("verify-2", &json!({"status":"ok","value":cfg}))
            .unwrap();
        assert_eq!(s.saved, cfg);
        assert!(s.pending.is_none());
    }
}
