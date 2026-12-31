use serde_json::Value;
use std::collections::{HashMap, HashSet};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

// OxideTerm beta.2 appends " (N)" to the tab title for split terminals.
// Its sessions API reports terminal IDs by node, without HWNDs or pane IDs.
const MAX_PANES_PER_TAB: usize = 16;

pub fn terminal_count(node: &Value) -> usize {
    let Some(terminals) = node["terminalIds"].as_array() else {
        return 0;
    };
    if let [only] = terminals.as_slice() {
        return usize::from(only.as_str().is_some_and(|id| !id.is_empty()));
    }
    let mut ids = HashSet::with_capacity(terminals.len());
    for terminal in terminals {
        let Some(id) = terminal.as_str() else {
            return 0;
        };
        if id.is_empty() || !ids.insert(id) {
            return 0;
        }
    }
    ids.len()
}

#[derive(Default)]
pub struct Titles {
    profiles: HashMap<String, Terminals>,
    windows: Vec<String>,
}

#[derive(Default)]
struct Terminals {
    available: usize,
    displayed: usize,
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum Match<'a> {
    Confirmed(&'a str),
    // A title change can precede the next sessions.getTree response.
    Pending(&'a str),
}

fn split_title(title: &str) -> Option<(&str, usize)> {
    let (base, suffix) = title.strip_suffix(')')?.rsplit_once(" (")?;
    if !suffix.as_bytes().first()?.is_ascii_digit() || suffix.starts_with('0') {
        return None;
    }
    let count = suffix.parse().ok()?;
    (2..=MAX_PANES_PER_TAB)
        .contains(&count)
        .then_some((base, count))
}

impl Titles {
    pub fn set_tree(&mut self, tree: &Value) {
        // Include unconfigured names so a literal "server (2)" cannot be
        // mistaken for a split of another profile named "server".
        self.profiles.clear();
        for node in tree.as_array().into_iter().flatten() {
            if let Some(name) = node["label"].as_str().filter(|s| !s.is_empty()) {
                // Distinct nodes with the same name must never pool terminals.
                self.profiles
                    .entry(name.to_owned())
                    .and_modify(|entry| entry.available = 0)
                    .or_insert_with(|| Terminals {
                        available: terminal_count(node),
                        displayed: 0,
                    });
            }
        }
        self.count_windows();
    }

    #[cfg(any(windows, test))]
    pub fn set_windows(&mut self, windows: Vec<String>) {
        if self.windows != windows {
            self.windows = windows;
            self.count_windows();
        }
    }

    fn profile<'a>(&self, title: &'a str) -> Option<(&'a str, usize)> {
        let exact = self.profiles.contains_key(title);
        if let Some((base, panes)) = split_title(title)
            && self.profiles.contains_key(base)
        {
            return (!exact).then_some((base, panes));
        }
        exact.then_some((title, 1))
    }

    // Recount on either snapshot change, never per animation frame. A split
    // "lab (2)" plus a detached "lab" needs three terminals on the same node.
    fn count_windows(&mut self) {
        for entry in self.profiles.values_mut() {
            entry.displayed = 0;
        }
        for title in &self.windows {
            if let Some((name, panes)) = self.profile(title)
                && let Some(entry) = self.profiles.get_mut(name)
            {
                entry.displayed += panes;
            }
        }
    }

    pub fn visible_profiles(&self) -> impl Iterator<Item = &str> {
        self.profiles.iter().filter_map(|(name, entry)| {
            (entry.displayed > 0 && entry.displayed <= entry.available).then_some(name.as_str())
        })
    }

    #[cfg(any(windows, test))]
    fn lookup<'a>(&self, title: &'a str) -> Option<Match<'a>> {
        let (name, panes) = self.profile(title)?;
        let entry = self.profiles.get(name)?;
        if entry.available == 0 {
            return None;
        }
        Some(if entry.displayed.max(panes) <= entry.available {
            Match::Confirmed(name)
        } else {
            Match::Pending(name)
        })
    }

    // The title and the session tree can change in either order. Allow one
    // tree interval plus one window scan, without extending it on each frame.
    // Only an existing HUD for this connection can use the grace period.
    #[cfg(any(windows, test))]
    pub fn for_hud<'a>(
        &self,
        title: &'a str,
        now: Instant,
        previous: Option<(&str, Instant)>,
    ) -> Option<(&'a str, Instant)> {
        match self.lookup(title)? {
            Match::Confirmed(name) => Some((name, now)),
            Match::Pending(name) => {
                let (old, confirmed) = previous?;
                let grace = crate::TREE_INTERVAL + Duration::from_millis(500);
                (old == name && now.saturating_duration_since(confirmed) <= grace)
                    .then_some((name, confirmed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn from_tree(tree: &Value) -> Titles {
        let mut titles = Titles::default();
        titles.set_tree(tree);
        titles
    }

    #[test]
    fn detached_windows_share_one_profile_before_and_after_merging() {
        let mut titles = Titles::default();
        titles.set_windows(vec!["lab".into(), "lab".into()]);
        assert_eq!(titles.visible_profiles().count(), 0);
        titles.set_tree(&json!([{"label":"lab","terminalIds":["1","2","3"]}]));
        let now = Instant::now();
        for count in [2, 3, 1, 2] {
            titles.set_windows(vec!["lab".into(); count]);
            assert_eq!(titles.visible_profiles().collect::<Vec<_>>(), ["lab"]);
            assert_eq!(titles.for_hud("lab", now, None), Some(("lab", now)));
        }
        titles.set_windows(vec![]);
        assert_eq!(titles.visible_profiles().count(), 0);
    }

    #[test]
    fn a_split_and_a_detached_window_need_distinct_terminals() {
        let mut titles = from_tree(&json!([{"label":"lab","terminalIds":["1","2"]}]));
        titles.set_windows(vec!["lab".into(), "lab (2)".into()]);
        assert_eq!(titles.visible_profiles().count(), 0);
        assert_eq!(titles.lookup("lab"), Some(Match::Pending("lab")));
        assert_eq!(titles.lookup("lab (2)"), Some(Match::Pending("lab")));
        titles.set_tree(&json!([{"label":"lab","terminalIds":["1","2","3"]}]));
        assert_eq!(titles.lookup("lab"), Some(Match::Confirmed("lab")));
        assert_eq!(titles.lookup("lab (2)"), Some(Match::Confirmed("lab")));
        assert_eq!(titles.visible_profiles().collect::<Vec<_>>(), ["lab"]);
    }

    #[test]
    fn unmatched_duplicate_titles_cannot_start_a_sampler_or_borrow_another_node() {
        let mut titles = from_tree(&json!([
            {"label":"lab","terminalIds":["1"]},
            {"label":"other","terminalIds":["2","3"]}
        ]));
        titles.set_windows(vec!["lab".into(), "lab".into(), "other".into()]);
        let now = Instant::now();
        assert_eq!(titles.for_hud("lab", now, None), None);
        assert_eq!(titles.visible_profiles().collect::<Vec<_>>(), ["other"]);
        let old = Some(("lab", now));
        assert_eq!(titles.for_hud("lab", now, old), old);
        assert_eq!(
            titles.for_hud("lab", now + Duration::from_secs(3), old),
            None
        );
        titles.set_tree(&json!([
            {"label":"lab","id":"a","terminalIds":["1","2"]},
            {"label":"lab","id":"b","terminalIds":["3","4"]}
        ]));
        assert_eq!(titles.for_hud("lab", now, old), None);
        assert_eq!(titles.visible_profiles().count(), 0);
    }

    #[test]
    fn only_recognize_native_pane_counts_for_the_matching_node() {
        let titles = from_tree(&json!([
            {"label":"125", "terminalIds":["1","2"]},
            {"label":"lab (east)", "terminalIds":["3","4","5"]}
        ]));
        assert_eq!(titles.lookup("125"), Some(Match::Confirmed("125")));
        assert_eq!(titles.lookup("125 (2)"), Some(Match::Confirmed("125")));
        assert_eq!(titles.lookup("125 (3)"), Some(Match::Pending("125")));
        assert_eq!(
            titles.lookup("lab (east) (3)"),
            Some(Match::Confirmed("lab (east)"))
        );
        for bad in [
            "125 (1)",
            "125 (02)",
            "125 (+2)",
            "125 (17)",
            "125(2)",
            "other (2)",
        ] {
            assert_eq!(titles.lookup(bad), None);
        }
    }

    #[test]
    fn tolerate_out_of_order_split_events_only_for_the_current_host() {
        let titles = from_tree(&json!([{"label":"beta", "terminalIds":["1"]}]));
        let now = Instant::now();
        let later = now + crate::TREE_INTERVAL;
        let previous = titles.for_hud("beta", now, None);
        assert_eq!(titles.for_hud("beta (2)", later, previous), previous);
        assert_eq!(
            titles.for_hud("beta (2)", later + Duration::from_secs(1), previous),
            None
        );
        assert_eq!(titles.for_hud("beta (2)", now, None), None);
        assert_eq!(titles.for_hud("beta (2)", now, Some(("alpha", now))), None);
    }

    #[test]
    fn conflicting_literal_titles_are_never_redirected() {
        let literal = json!({"label":"lab (2)", "terminalIds":["a"]});
        let alone = from_tree(&json!([literal]));
        assert_eq!(alone.lookup("lab (2)"), Some(Match::Confirmed("lab (2)")));
        let both = from_tree(&json!([literal, {"label":"lab", "terminalIds":["b","c"]}]));
        assert_eq!(both.lookup("lab (2)"), None);
    }
}
