// Before 2.2.5 the host reads stdout only during a request. Its API resolver
// freezes getTree at dispatch, then resets the comparison baseline when it
// applies the effects. Ask for one new dispatch at that boundary. Never spin
// on an idle pipe or treat custom event data as an SSH target.
use super::*;

pub const CHECK: &str = "plugin.io.github.ssh-glass-monitor:recheck";

const BURST: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct Feed {
    pub tree: Value,
    seq: u64,
    last_settle: Option<Instant>,
    recheck_sent: Option<Instant>,
    snapshot_opening: Option<(String, Instant)>,
    tabs: u64,
    trace: Option<(std::fs::File, Instant)>,
    pending: Option<String>,
    waiting_since: Option<Instant>,
    // A title disappearing without a layout/tree update can also mean that
    // the last terminal was closed. A fresh tree confirms background sessions.
    visible: HashSet<String>,
    missing: HashMap<String, Instant>,
}

impl Feed {
    // Opt-in CI timing only. Use a fresh per-process file, cap the trace
    // and never record payloads, window titles, identifiers or addresses.
    fn trace(&mut self, kind: char) {
        if self.seq == 0
            && std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
            && std::env::var("SSH_GLASS_CI_TIMING").as_deref() == Ok("1")
        {
            let file = std::env::temp_dir().join(format!("glass-{}.timing", std::process::id()));
            self.trace = std::fs::File::create_new(file)
                .ok()
                .map(|f| (f, Instant::now()));
        }
        if self.seq < 80
            && let Some((file, origin)) = self.trace.as_mut()
        {
            let _ = writeln!(
                file,
                "{}{kind}{}",
                origin.elapsed().as_millis(),
                resolve(&self.tree).len()
            );
        }
    }

    // Legacy 2.0.13 samples subscriptions every 80 ms. While a terminal is
    // opening, an immediate callback can capture the same unfinished snapshot
    // twice, then reset the comparison baseline to active. Allow two host
    // ticks before it applies our effect. Bound the cost to one per burst.
    pub fn opening(&mut self, event: &Value, now: Instant) -> bool {
        let transition = match event["name"].as_str() {
            Some("sessions.treeChanged") => self.new_connection(&event["payload"]).is_some(),
            Some("ui.layoutChanged") => {
                let count = event["payload"]["tabCount"].as_u64().unwrap_or(self.tabs);
                let old = std::mem::replace(&mut self.tabs, count);
                count > old
                    && self
                        .snapshot_opening
                        .take()
                        .is_some_and(|(_, t)| now.duration_since(t) < BURST)
            }
            _ => false,
        };
        if !transition
            || self
                .last_settle
                .is_some_and(|t| now.duration_since(t) < BURST)
        {
            return false;
        }
        self.last_settle = Some(now);
        true
    }

    fn new_connection<'a>(&self, tree: &'a Value) -> Option<&'a str> {
        let mut candidates = tree
            .as_array()?
            .iter()
            .filter(|n| {
                matches!(
                    n["connectionState"].as_str(),
                    Some("connecting" | "connected")
                )
            })
            .peekable();
        candidates.peek()?;
        // Layout only reports tab counts, not SSH activity. Compare stable
        // node IDs before replacing the tree. Active -> connected is a close.
        let previous: HashMap<_, _> = self
            .tree
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| Some((n["id"].as_str()?, n["connectionState"].as_str()?)))
            .collect();
        candidates.find_map(|n| {
            let id = n["id"].as_str().filter(|s| !s.is_empty())?;
            let old = previous.get(id).copied();
            let new = if n["connectionState"] == "connecting" {
                old != Some("connecting")
            } else {
                !matches!(old, Some("active" | "connected"))
            };
            new.then_some(id)
        })
    }

    // The callback asks for the latest snapshot, so events received while
    // it is queued share it. A lost notification must not block future ones.
    fn schedule(&mut self, now: Instant) -> bool {
        if self
            .recheck_sent
            .is_some_and(|t| now.duration_since(t) < BURST)
        {
            return false;
        }
        self.recheck_sent = Some(now);
        true
    }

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
        self.snapshot_opening = None;
        self.tree.clone_from(tree);
    }

    pub fn accept(&mut self, id: &str, result: &Value, now: Instant) -> bool {
        if self.pending.as_deref() != Some(id) {
            return false;
        }
        if result["status"] == "ok" && !self.overdue(now) {
            // On startup a frozen API result can be the only indication of
            // a new SSH connection. Allow one imminent layout increase to
            // settle it. Identical replies never renew this short window.
            let tree = &result["value"];
            let opening = self
                .new_connection(tree)
                .map(|id| (id.to_owned(), now))
                .or_else(|| {
                    self.snapshot_opening.take().filter(|(id, t)| {
                        now.duration_since(*t) < BURST
                            && tree.as_array().is_some_and(|nodes| {
                                nodes.iter().any(|n| {
                                    n["id"] == id.as_str()
                                        && matches!(
                                            n["connectionState"].as_str(),
                                            Some("connecting" | "connected")
                                        )
                                })
                            })
                    })
                });
            self.replace(tree);
            self.snapshot_opening = opening;
        } else {
            self.replace(&Value::Null);
        }
        self.trace('R');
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
        self.trace(match name {
            None => 'A',
            Some(CHECK) => 'C',
            Some("sessions.treeChanged") => 'T',
            Some("ui.layoutChanged") => 'L',
            _ => 'E',
        });
        // Settings edits and theme notifications do not invalidate sessions.
        // A manual refresh needs only the snapshot taken at the button click.
        let manual = event.is_some_and(settings::refresh_clicked);
        match name {
            Some(CHECK) => self.recheck_sent = None,
            Some("sessions.treeChanged" | "ui.layoutChanged") => (),
            _ if event.is_some() && !manual => return Ok(false),
            _ => (),
        }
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
        if !manual && name != Some(CHECK) && self.schedule(Instant::now()) {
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
    fn only_new_ssh_transitions_settle_once_per_burst() {
        let mut feed = Feed::default();
        let now = Instant::now();
        let layout = json!({"name":"ui.layoutChanged","payload":{"tabCount":20}});
        let tree = |nodes: Value| json!({"name":"sessions.treeChanged","payload":nodes});
        let idle = json!({"id":"one","connectionState":"connected"});
        let starting = json!({"id":"two","connectionState":"connecting"});
        assert!(!feed.opening(&layout, now));
        assert!(feed.opening(&tree(json!([idle])), now));
        feed.replace(&json!([idle]));
        assert!(!feed.opening(&tree(json!([idle, starting])), now));
        let later = now + TREE_INTERVAL;
        assert!(!feed.opening(&tree(json!([idle])), later));
        assert!(!feed.opening(&layout, later));
        assert!(feed.opening(&tree(json!([starting, idle])), later));
        feed.replace(&json!([idle, starting]));
        assert!(!feed.opening(&tree(json!([starting, idle])), later + TREE_INTERVAL));
        feed.replace(&json!([{"id":"one","connectionState":"active"}]));
        assert!(!feed.opening(&tree(json!([idle])), later + TREE_INTERVAL));
        assert!(!feed.opening(&tree(json!([])), later + TREE_INTERVAL));
    }

    #[test]
    fn snapshot_only_transition_expires_and_is_not_renewed_by_identical_results() {
        let now = Instant::now();
        let pending = json!([{"id":"one","connectionState":"connected"}]);
        let layout = |n| json!({"name":"ui.layoutChanged","payload":{"tabCount":n}});
        let reply = |feed: &mut Feed, time: Instant, tree: &Value| {
            let id = feed.begin(time);
            assert!(feed.accept(&id, &json!({"status":"ok","value":tree}), time));
        };
        let mut feed = Feed::default();
        reply(&mut feed, now, &pending);
        reply(&mut feed, now + BURST / 2, &pending);
        assert!(!feed.opening(&layout(1), now + BURST));
        let mut feed = Feed::default();
        reply(&mut feed, now, &pending);
        reply(&mut feed, now, &json!([]));
        assert!(!feed.opening(&layout(1), now));
        reply(&mut feed, now, &pending);
        assert!(!feed.opening(&layout(1), now));
        assert!(feed.opening(&layout(2), now));
        assert!(feed.snapshot_opening.is_none());
        assert!(!feed.opening(&layout(3), now + BURST));
    }

    #[test]
    fn lost_recheck_does_not_suppress_later_events() {
        let mut feed = Feed::default();
        let now = Instant::now();
        assert!(feed.schedule(now));
        assert!(!feed.schedule(now + Duration::from_millis(599)));
        assert!(feed.schedule(now + Duration::from_millis(600)));
    }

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
