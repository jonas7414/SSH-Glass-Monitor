use serde_json::Value;
use std::collections::{HashMap, HashSet};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

// OxideTerm beta.2 appends " (N)" to the tab title for split terminals.
// Its sessions API reports terminal IDs by node, without HWNDs or pane IDs.
const MAX_PANES_PER_TAB: usize = 16;

pub fn terminal_count(node: &Value) -> usize {
    let mut ids = HashSet::new();
    if let Some(terminals) = node["terminalIds"].as_array() {
        for terminal in terminals {
            let Some(id) = terminal.as_str() else {
                return 0;
            };
            if id.is_empty() || !ids.insert(id) {
                return 0;
            }
        }
    }
    ids.len()
}

#[derive(Default)]
pub struct Titles {
    counts: HashMap<String, usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Match<'a> {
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
    pub fn from_tree(tree: &Value) -> Self {
        // Include unconfigured names so a literal "server (2)" cannot be
        // mistaken for a split of another profile named "server".
        let counts = tree
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| {
                let name = node["label"].as_str()?;
                Some((name.to_owned(), terminal_count(node)))
            })
            .collect();
        Self { counts }
    }

    pub fn lookup<'a>(&self, title: &'a str) -> Option<Match<'a>> {
        let exact = self.counts.contains_key(title);
        if let Some((base, panes)) = split_title(title)
            && let Some(&total) = self.counts.get(base)
        {
            if exact {
                return None;
            }
            return Some(if panes <= total {
                Match::Confirmed(base)
            } else {
                Match::Pending(base)
            });
        }
        exact.then_some(Match::Confirmed(title))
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

    #[test]
    fn only_recognize_native_pane_counts_for_the_matching_node() {
        let titles = Titles::from_tree(&json!([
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
        let titles = Titles::from_tree(&json!([{"label":"beta", "terminalIds":["1"]}]));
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
        let alone = Titles::from_tree(&json!([literal]));
        assert_eq!(alone.lookup("lab (2)"), Some(Match::Confirmed("lab (2)")));
        let both = Titles::from_tree(&json!([literal, {"label":"lab", "terminalIds":["b","c"]}]));
        assert_eq!(both.lookup("lab (2)"), None);
    }
}
