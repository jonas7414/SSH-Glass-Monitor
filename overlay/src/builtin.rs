//! Prefer direct in-process SSH. Only compatibility failures may hand off
//! to OpenSSH. Never retry a rejected host key or a broken transport.
use crate::identity;
use russh::{
    client,
    keys::{
        Algorithm, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate,
        ssh_key::known_hosts::{HostPatterns, KnownHosts, Marker},
    },
};
use serde_json::Value;
use std::{
    fs::File,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unsupported,
    Stop,
}
use Failure::{Stop, Unsupported};

impl From<russh::Error> for Failure {
    fn from(error: russh::Error) -> Self {
        match error {
            russh::Error::NoCommonAlgo { .. } | russh::Error::UnsupportedAuthMethod => Unsupported,
            _ => Stop,
        }
    }
}

pub struct HostKeys(Vec<PublicKey>);

impl HostKeys {
    // A server can advertise several host key types. Only negotiate a type
    // with a local pin, without enabling any algorithms disabled by russh.
    fn supports(&self, algo: &Algorithm) -> bool {
        self.0.iter().any(|pin| {
            let pinned = pin.algorithm();
            pinned == *algo || (pinned.is_rsa() && matches!(algo, Algorithm::Rsa { .. }))
        })
    }

    fn load(&mut self, text: &str, target: &str) -> Result<(), Failure> {
        for entry in KnownHosts::new(text) {
            let entry = entry.map_err(|_| Unsupported)?;
            // Fail closed on revocation lists. Defer more complex policies to OpenSSH.
            match entry.marker() {
                Some(Marker::Revoked) => return Err(Stop),
                Some(_) => continue,
                None => {}
            }
            let HostPatterns::Patterns(names) = entry.host_patterns() else {
                continue;
            };
            if names.iter().any(|s| s.contains(['!', '*', '?']))
                || !names.iter().any(|s| s.eq_ignore_ascii_case(target))
            {
                continue;
            }
            let key = entry.public_key();
            if self
                .0
                .iter()
                .any(|old| old.algorithm() == key.algorithm() && old.key_data() != key.key_data())
            {
                return Err(Stop);
            }
            self.0.push(key.clone());
        }
        Ok(())
    }
}
impl client::Handler for HostKeys {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        presented: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(
            matches!(presented, PublicKeyOrCertificate::PublicKey { key, .. }
            if self.0.iter().any(|pin| pin.key_data() == key.key_data())),
        )
    }
}

fn local_path(home: &Path, path: &str) -> Option<PathBuf> {
    if path.starts_with(['/', '\\']) && (cfg!(windows) || path.starts_with("//"))
        || path.contains(char::is_control)
    {
        return None;
    }
    let path = match path.strip_prefix("~/") {
        Some(rest) if !rest.starts_with(['/', '\\']) && !rest.contains(':') => home.join(rest),
        _ => PathBuf::from(path),
    };
    (path.is_absolute() && !path.components().any(|c| c == Component::ParentDir)).then_some(path)
}

// Bound both allocation and reads. Never log file contents or return key data to the host.
fn read(path: &Path, limit: u64) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Zeroizing::new(vec![0; meta.len() as usize]);
    file.read_exact(&mut bytes)?;
    if file.read(&mut [0])? != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn credentials(cfg: Value) -> Result<(HostKeys, PathBuf), Failure> {
    let home = PathBuf::from(
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok_or(Unsupported)?,
    );
    let host = cfg["host"].as_str().ok_or(Stop)?;
    let port = cfg["port"].as_u64().ok_or(Stop)?;
    let target = if port == 22 {
        host.to_owned()
    } else {
        format!("[{host}]:{port}")
    };
    let mut keys = HostKeys(Vec::new());
    let known = cfg["knownHostsFile"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("~/.ssh/known_hosts");
    let text = read(&local_path(&home, known).ok_or(Stop)?, 4 << 20).map_err(|_| Unsupported)?;
    keys.load(
        std::str::from_utf8(&text).map_err(|_| Unsupported)?,
        &target,
    )?;
    if keys.0.is_empty() {
        // Hashed entries, host certificates and system-only pins need OpenSSH.
        return Err(Unsupported);
    }
    let user_count = keys.0.len();
    // Never let a user pin override a system revocation or conflicting system pin.
    #[cfg(windows)]
    let system = PathBuf::from(std::env::var_os("ProgramData").ok_or(Unsupported)?)
        .join("ssh/ssh_known_hosts");
    #[cfg(not(windows))]
    let system = PathBuf::from("/etc/ssh/ssh_known_hosts");
    for extra in [system, home.join(".ssh/known_hosts2")] {
        match read(&extra, 4 << 20) {
            Ok(text) => keys.load(
                std::str::from_utf8(&text).map_err(|_| Unsupported)?,
                &target,
            )?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(Unsupported),
        }
    }
    keys.0.truncate(user_count);
    let path = cfg["identityFile"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| identity::configured(&cfg))
        .unwrap_or_else(|| "~/.ssh/id_ed25519".to_owned());
    let path = local_path(&home, &path).ok_or(Unsupported)?;
    // Agent-only and alternate default keys should go directly to OpenSSH.
    // Defer reading any private material until host verification succeeds.
    if !path.is_file() {
        return Err(Unsupported);
    }
    Ok((keys, path))
}

pub async fn connect(
    cfg: &Value,
    script: &str,
) -> Result<(client::Handle<HostKeys>, russh::ChannelStream<client::Msg>), Failure> {
    let host = cfg["host"].as_str().ok_or(Stop)?;
    let user = cfg["username"].as_str().ok_or(Stop)?;
    let port = u16::try_from(cfg["port"].as_u64().ok_or(Stop)?).map_err(|_| Stop)?;
    let profile = cfg.clone();
    let (keys, path) = tokio::task::spawn_blocking(move || credentials(profile))
        .await
        .map_err(|_| Stop)??;
    let mut config = client::Config::default();
    let algorithms: Vec<_> = config
        .preferred
        .key
        .iter()
        .filter(|a| keys.supports(a))
        .cloned()
        .collect();
    if algorithms.is_empty() {
        return Err(Unsupported);
    }
    config.preferred.key = algorithms.into();
    config.window_size = 65536;
    config.channel_buffer_size = 8;
    config.keepalive_interval = Some(Duration::from_secs(5));
    config.keepalive_max = 2;
    let mut session = client::connect(Arc::new(config), (host, port), keys).await?;
    // Only open the selected key after the server has proved its identity.
    let key = tokio::task::spawn_blocking(move || {
        let text = read(&path, 65536).ok()?;
        PrivateKey::from_openssh(&*text)
            .ok()
            .filter(|k| !k.is_encrypted())
    })
    .await
    .map_err(|_| Stop)?
    .ok_or(Unsupported)?;
    let hash = match key.algorithm() {
        Algorithm::Rsa { .. } => Some(
            session
                .best_supported_rsa_hash()
                .await?
                .flatten()
                .ok_or(Unsupported)?,
        ),
        Algorithm::Ed25519 | Algorithm::Ecdsa { .. } => None,
        _ => return Err(Unsupported),
    };
    let auth = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
    if !session.authenticate_publickey(user, auth).await?.success() {
        return Err(Stop);
    }
    let channel = session.channel_open_session().await?;
    channel.exec(true, script.as_bytes()).await?;
    Ok((session, channel.into_stream()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::ssh_key::public::Ed25519PublicKey;

    #[test]
    fn do_not_retry_failed_host_verification_or_network_errors() {
        use russh::Error;
        assert_eq!(Failure::from(Error::UnknownKey), Stop);
        assert_eq!(Failure::from(Error::WrongServerSig), Stop);
        assert_eq!(
            Failure::from(Error::IO(io::ErrorKind::TimedOut.into())),
            Stop
        );
        assert_eq!(Failure::from(Error::UnsupportedAuthMethod), Unsupported);
    }

    #[test]
    fn require_an_exact_unambiguous_pin() {
        let key = PublicKey::from(Ed25519PublicKey([1; 32]))
            .to_openssh()
            .unwrap();
        let changed = PublicKey::from(Ed25519PublicKey([2; 32]))
            .to_openssh()
            .unwrap();
        let mut pins = HostKeys(vec![]);
        for pattern in [
            "lab",
            "[lab]:23",
            "!lab,[lab]:2222",
            "*",
            "@cert-authority [lab]:2222",
        ] {
            pins.load(&format!("{pattern} {key}"), "[lab]:2222")
                .unwrap();
            assert!(pins.0.is_empty());
        }
        let target = "[lab]:2222";
        pins.load(&format!("example,{target} {key} comment"), target)
            .unwrap();
        assert_eq!(pins.0.len(), 1);
        assert!(pins.supports(&Algorithm::Ed25519));
        assert!(!pins.supports(&Algorithm::Rsa { hash: None }));
        assert_eq!(pins.load(&format!("{target} {changed}"), target), Err(Stop));
        assert_eq!(pins.load(&format!("@revoked * {key}"), target), Err(Stop));
        assert_eq!(pins.load("lab malformed", "lab"), Err(Unsupported));
    }

    #[test]
    fn local_key_paths_only() {
        let home = std::env::current_dir().unwrap();
        assert_eq!(
            local_path(&home, "~/.ssh/id_ed25519").unwrap(),
            home.join(".ssh/id_ed25519")
        );
        for path in [
            "../key",
            "~/../key",
            "//share/key",
            "~//share/key",
            "relative",
            "key\n",
        ] {
            assert!(local_path(&home, path).is_none());
        }
    }
}
