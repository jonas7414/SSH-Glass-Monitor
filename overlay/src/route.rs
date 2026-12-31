// Neither transport implements jump hosts. Never execute ssh -G (Match exec),
// proxy commands or Includes to discover how a host might be reached.
use serde_json::Value;
use std::{
    env,
    fs::File,
    io::{self, Read},
    path::PathBuf,
};

pub fn root(node: &Value) -> bool {
    // All supported snapshots explicitly encode a root as parentId: null.
    node.get("parentId") == Some(&Value::Null)
        && [
            "parentNodeId",
            "proxyJump",
            "upstreamProxy",
            "upstream_proxy",
            "proxy_command",
            "proxy_jump",
            "jump_host",
            "proxyCommand",
            "proxy",
            "jumpHost",
            "jumpHosts",
        ]
        .iter()
        .all(|field| node[*field].is_null() || node[*field].as_array().is_some_and(Vec::is_empty))
}

fn read(path: PathBuf) -> io::Result<String> {
    const LIMIT: u64 = 1024 * 1024;
    let file = match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        result => result?,
    };
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT || text.contains('\0') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}

pub fn direct(cfg: &Value, label: &str) -> bool {
    let Some(host) = cfg["host"].as_str() else {
        return false;
    };
    let Some(home) = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else {
        return false;
    };
    let Ok(user) = read(PathBuf::from(home).join(".ssh/config")) else {
        return false;
    };
    #[cfg(windows)]
    let system = {
        let Some(data) = env::var_os("ProgramData") else {
            return false;
        };
        let Ok(text) = read(PathBuf::from(data).join("ssh/ssh_config")) else {
            return false;
        };
        text
    };
    #[cfg(not(windows))]
    let system = String::new();
    allowed(&[&user, &system], host, label)
}

// SSH Host patterns use '*' and '?'. Ignore negative exclusions conservatively
// when identifying a possible proxy. Case and a trailing DNS dot are immaterial.
fn matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim_end_matches('.').as_bytes();
    let host = host.trim_end_matches('.').as_bytes();
    let (mut p, mut h, mut star, mut mark) = (0, 0, None, 0);
    while h < host.len() {
        match pattern.get(p) {
            Some(b'*') => {
                p += 1;
                star = Some(p);
                mark = h;
            }
            Some(c) if *c == b'?' || c.eq_ignore_ascii_case(&host[h]) => {
                p += 1;
                h += 1;
            }
            _ => {
                let Some(resume) = star else { return false };
                p = resume;
                mark += 1;
                h = mark;
            }
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

fn allowed(files: &[&str], host: &str, label: &str) -> bool {
    let mut aliases = vec![host, label];
    let mut protected = Vec::new();
    for text in files {
        let mut names = "*";
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
                return false;
            };
            let value = rest.trim_start().trim_start_matches('=').trim();
            if value.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return false;
            }
            match key.to_ascii_lowercase().as_str() {
                "include" | "match" => return false,
                "canonicalizehostname" if !value.eq_ignore_ascii_case("no") => return false,
                "host" => {
                    if value.contains(['\\', '%', '$', '\'', '"', '=']) {
                        return false;
                    }
                    names = value;
                }
                "hostname" => {
                    let target = value.trim_matches('"');
                    if target.contains(['\\', '%', '$', '\'', '"', '*', '?'])
                        || target.contains(char::is_whitespace)
                    {
                        return false;
                    }
                    // A different destination for the session hostname would
                    // also be silently bypassed by -F none.
                    if matches(target, host) {
                        if names.contains(['*', '?']) {
                            return false;
                        }
                        aliases.extend(names.split_whitespace());
                    } else if names.split_whitespace().any(|n| matches(n, host)) {
                        return false;
                    }
                }
                "proxyjump" | "proxycommand" if !value.eq_ignore_ascii_case("none") => {
                    protected.extend(names.split_whitespace().filter(|n| !n.starts_with('!')));
                }
                _ => {}
            }
        }
    }
    // Bound matching cost even for a pathological but size-limited config.
    aliases.len().saturating_mul(protected.len()) <= 4096
        && !protected
            .iter()
            .any(|pattern| aliases.iter().any(|name| matches(pattern, name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn require_an_explicit_root_session() {
        assert!(root(&json!({"parentId":null})));
        for node in [
            json!({}),
            json!({"parentId":"bastion"}),
            json!({"parentId":null,"jumpHosts":["hop"]}),
            json!({"parentId":null,"upstreamProxy":{"host":"gateway"}}),
            json!({"parentId":null,"upstream_proxy":"gateway"}),
            json!({"parentId":null,"proxyCommand":"command"}),
        ] {
            assert!(!root(&node));
        }
    }

    #[test]
    fn block_proxies_even_through_aliases_and_separate_config_files() {
        for text in [
            "ProxyJump bastion",
            "Host *.internal\n PROXYCOMMAND = run %h",
            "Host d?.internal\n ProxyJump=jump # comment",
            "Host DB.INTERNAL.\n ProxyJump jump",
            "Host nickname\nHostName db.internal\nProxyJump jump",
            "Host profile\n ProxyCommand test",
            "Host db.internal\nHostName other",
            "Include extra",
            "Match exec unsafe\n User ignored",
            "Host foo\nHostName %h.net",
            "Host \"db.internal\"\nProxyJump jump",
        ] {
            assert!(!allowed(&[text], "db.internal", "profile"), "{text}");
        }
        assert!(!allowed(
            &["Host nick\nHostName db.internal", "Host n*\nProxyJump jump"],
            "db.internal",
            "profile"
        ));
    }

    #[test]
    fn unrelated_proxy_does_not_disable_an_ordinary_endpoint() {
        assert!(allowed(
            &[
                "Host prod*\nProxyJump gateway\nHost lab\nHostName example.net\nIdentityFile ~/key",
                "Host *\nProxyCommand none"
            ],
            "example.net",
            "lab"
        ));
        assert!(allowed(&["", "# comments"], "localhost", "local"));
    }
}
