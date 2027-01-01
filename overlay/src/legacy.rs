// Before 2.2.5 the host reads stdout only during a request. Its API resolver
// freezes getTree at dispatch, then resets the comparison baseline when it
// applies the effects. Ask for one new dispatch at that boundary. Never spin
// on an idle pipe or treat custom event data as an SSH target.
use super::*;

pub const CHECK: &str = "plugin.io.github.ssh-glass-monitor:recheck";

#[derive(Default)]
pub struct Feed {
    pub tree: Value,
    seq: u64,
    pending: Option<String>,
    waiting_since: Option<Instant>,
    // A title disappearing without a layout/tree update can also mean that
    // the last terminal was closed. A fresh tree confirms background sessions.
    visible: HashSet<String>,
    missing: HashMap<String, Instant>,
}

impl Feed {
    fn begin(&mut self, now: Instant) -> String {
        self.seq += 1;
        let id = format!("legacy-tree-{}", self.seq);
        self.pending = Some(id.clone());
        self.waiting_since.get_or_insert(now);
        id
    }

    fn replace(&mut self, tree: &Value) {
        self.pending = None;
        self.waiting_since = None;
        self.missing.clear();
        self.visible.clear();
        self.tree.clone_from(tree);
    }

    pub fn accept(&mut self, id: &str, result: &Value, now: Instant) -> bool {
        if self.pending.as_deref() != Some(id) {
            return false;
        }
        if result["status"] == "ok" && !self.overdue(now) {
            self.replace(&result["value"]);
        } else {
            self.replace(&Value::Null);
        }
        true
    }

    fn overdue(&self, now: Instant) -> bool {
        self.waiting_since
            .is_some_and(|t| now.duration_since(t) >= TreePoll::TTL)
    }

    fn shown(shared: &Shared) -> HashSet<String> {
        shared
            .lock()
            .unwrap()
            .titles
            .visible_profiles()
            .map(str::to_owned)
            .collect()
    }

    pub fn remember_windows(&mut self, shared: &Shared) {
        // The tab can close before the first timer tick after an event.
        self.visible = Self::shown(shared);
    }

    pub fn tick(&mut self, shared: &Shared, now: Instant) -> bool {
        if self.overdue(now) {
            self.replace(&Value::Null);
            return true;
        }
        let visible = Self::shown(shared);
        for name in self.visible.difference(&visible) {
            self.missing.entry(name.clone()).or_insert(now);
        }
        self.visible = visible;
        let mut changed = false;
        self.missing.retain(|name, since| {
            if self.visible.contains(name) {
                return false;
            }
            if now.duration_since(*since) < TreePoll::TTL {
                return true;
            }
            for node in self.tree.as_array_mut().into_iter().flatten() {
                if node["label"] == *name {
                    node["connectionState"] = json!("unconfirmed");
                    changed = true;
                }
            }
            false
        });
        changed
    }

    // All calls must be written before acknowledging the event. The host
    // takes a new snapshot for CHECK. CHECK never emits another CHECK.
    pub fn refresh(&mut self, event: Option<&Value>) -> io::Result<bool> {
        let name = event.and_then(|ev| ev["name"].as_str());
        let changed = name == Some("sessions.treeChanged");
        if let Some(ev) = event.filter(|_| changed) {
            self.replace(&ev["payload"]);
        } else {
            settings::request(
                &self.begin(Instant::now()),
                "sessions",
                "getTree",
                json!({}),
            )?;
        }
        if name != Some(CHECK) {
            self.seq += 1;
            settings::request(
                &format!("recheck-{}", self.seq),
                "events",
                "emit",
                json!({"name":"recheck"}),
            )?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_results_never_revive_a_closed_or_newer_session() {
        let now = Instant::now();
        let mut feed = Feed::default();
        let initial = feed.begin(now);
        let layout = feed.begin(now);
        let active = json!({"status":"ok","value":[{"label":"lab"}]});
        assert!(!feed.accept(&initial, &active, now));
        assert!(feed.accept(&layout, &active, now));
        let delayed = feed.begin(now);
        feed.replace(&json!([]));
        assert!(!feed.accept(&delayed, &active, now));
        assert_eq!(feed.tree, json!([]));
        let error = feed.begin(now);
        assert!(feed.accept(&error, &json!({"status":"error"}), now));
        assert!(feed.tree.is_null());
        assert_eq!(CHECK, format!("plugin.{PLUGIN_ID}:recheck"));
    }
    #[test]
    fn unanswered_layout_requests_cannot_extend_the_deadline() {
        let now = Instant::now();
        let mut feed = Feed::default();
        feed.replace(&json!([{"label":"lab"}]));
        feed.begin(now);
        let last = feed.begin(now + TREE_INTERVAL);
        assert!(feed.tick(&Shared::default(), now + TreePoll::TTL));
        assert!(feed.tree.is_null());
        assert!(!feed.accept(
            &last,
            &json!({"status":"ok","value":[]}),
            now + TreePoll::TTL
        ));
    }
    #[test]
    fn lost_close_expires_only_the_unconfirmed_window() {
        let s = Shared::default();
        let now = Instant::now();
        let mut feed = Feed::default();
        let tree = json!([{"label":"one","terminalIds":["a"],"connectionState":"active"},
                          {"label":"two","terminalIds":["b"],"connectionState":"active"}]);
        feed.replace(&tree);
        {
            let mut state = s.lock().unwrap();
            state.titles.set_tree(&tree);
            state.titles.set_windows(vec!["one".into(), "two".into()]);
        }
        feed.remember_windows(&s);
        s.lock().unwrap().titles.set_windows(vec!["two".into()]);
        assert!(!feed.tick(&s, now));
        assert!(feed.tick(&s, now + TreePoll::TTL));
        assert_eq!(feed.tree[0]["connectionState"], "unconfirmed");
        assert_eq!(feed.tree[1]["connectionState"], "active");
        feed.replace(&tree);
        assert!(!feed.tick(&s, now + TreePoll::TTL * 3));
        assert_eq!(feed.tree, tree);
    }
}
