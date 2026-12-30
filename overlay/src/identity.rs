// Resolve a single explicit OpenSSH identity without executing Match exec,
// changing the SSH destination or opening private key files in the plugin.
use serde_json::Value;
use std::{io::Read, path::PathBuf};

pub fn configured(cfg: &Value) -> Option<String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let file = std::fs::File::open(PathBuf::from(home).join(".ssh/config")).ok()?;
    const LIMIT: u64 = 1024 * 1024;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > LIMIT {
        return None;
    }
    lookup(&text, cfg).map(str::to_owned)
}

#[derive(Default)]
struct Block<'a> {
    names: &'a str,
    hostname: Option<&'a str>,
    user: Option<&'a str>,
    port: Option<&'a str>,
    identity: Option<&'a str>,
    unsupported: bool,
}

impl Block<'_> {
    fn matches(&self, host: &str, user: &str, port: u64) -> bool {
        if self.names.is_empty() || self.names.contains(['!', '*', '?']) {
            return false;
        }
        let endpoint = self.hostname.map_or_else(
            || {
                self.names
                    .split_whitespace()
                    .any(|n| n.eq_ignore_ascii_case(host))
            },
            |h| h.eq_ignore_ascii_case(host),
        );
        endpoint
            && self.user.is_none_or(|s| s == user)
            && self.port.is_none_or(|s| s.parse::<u64>() == Ok(port))
    }
}

// Only literal Host blocks and simple HostName aliases are supported.
// Never guess between different identities for the same endpoint.
fn lookup<'a>(text: &'a str, cfg: &Value) -> Option<&'a str> {
    let (host, user, port) = (
        cfg["host"].as_str()?,
        cfg["username"].as_str()?,
        cfg["port"].as_u64()?,
    );
    let mut block = Block::default();
    let mut selected = None;
    let mut consider = |block: &Block<'a>| {
        if block.matches(host, user, port) {
            if block.unsupported {
                return None;
            }
            if let Some(path) = block.identity {
                if selected.is_some_and(|old| old != path) {
                    return None;
                }
                selected = Some(path);
            }
        }
        Some(())
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let split = line.find(|c: char| c.is_whitespace() || c == '=')?;
        let key = line[..split].to_ascii_lowercase();
        let rest = line[split..].trim_start();
        let raw = rest.strip_prefix('=').unwrap_or(rest).trim_start();
        let value = raw
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(raw);
        match key.as_str() {
            "host" | "match" => {
                consider(&block)?;
                block = Block::default();
                if key == "host" && !value.contains('#') {
                    block.names = value;
                }
            }
            "include" => return None,
            "hostname" => block.unsupported |= block.hostname.replace(value).is_some(),
            "user" => block.unsupported |= block.user.replace(value).is_some(),
            "port" => block.unsupported |= block.port.replace(value).is_some(),
            "identityfile" => {
                block.unsupported |= block.identity.replace(value).is_some()
                    || value.eq_ignore_ascii_case("none")
                    || value.is_empty()
                    || value.contains(['#', '"', '%', '$'])
                    || value.contains(char::is_control)
                    || value.starts_with(['-', '\\'])
                    || value.starts_with("//")
                    || !(value.starts_with("~/") || std::path::Path::new(value).is_absolute());
            }
            _ => {}
        }
    }
    consider(&block)?;
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn selects_only_the_bound_endpoint() {
        let cfg = json!({"host":"lab","username":"dev","port":2222});
        let config = r#"Host production
  HostName lab
  User admin
  IdentityFile ~/admin
Host laptop
  HostName LAB
  User dev
  Port 2222
  IdentityFile = "~/my keys/lab"
Host lab
  Port 22
  IdentityFile ~/wrong-port
Match all
  IdentityFile ~/other"#;
        assert_eq!(lookup(config, &cfg), Some("~/my keys/lab"));
        assert_eq!(
            lookup("Host lab\n IdentityFile ~/.ssh/special", &cfg),
            Some("~/.ssh/special")
        );
    }
    #[test]
    fn ignores_ambiguous_and_unrelated_keys() {
        let cfg = json!({"host":"lab","username":"dev","port":22});
        for config in [
            "Host *\nIdentityFile ~/global",
            "Host lab\nHostName other\nIdentityFile ~/other",
            "Host lab\nIdentityFile ~/a\nHost lab\nIdentityFile ~/b",
            "Host lab\nIdentityFile ~/a\nIdentityFile ~/b",
            "Host lab\nIdentityFile ~/a\nInclude other",
            "Match exec test\nIdentityFile ~/secret",
        ] {
            assert_eq!(lookup(config, &cfg), None);
        }
    }
}
