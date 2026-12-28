//! The person's own list of known SSH servers, `known_hosts`, as `ssh` reads and writes it. Ubuntu and
//! Debian have `ssh` hash the names in it, so a server's name is never compared as text alone. An
//! SSH library built without its `hash-sha1` feature finds none of them, and every server is asked
//! about again on each connection; the tests here notice it.
use super::*;
use ring::hmac;
use russh::keys::{self, PublicKey};
use std::io::Write;

/// The keys recorded for a server. `ssh` writes a server's name in small letters.
pub(super) fn recorded(path: &std::path::Path, host: &str, port: u16) -> Result<Vec<PublicKey>> {
    let small = host.to_lowercase();
    let mut found = Vec::new();
    for name in [Some(host), (small != host).then_some(small.as_str())]
        .into_iter()
        .flatten()
    {
        let keys =
            keys::known_hosts::known_host_keys_path(name, port, path).map_err(|e| e.to_string())?;
        found.extend(keys.into_iter().map(|(_, key)| key));
    }
    Ok(found)
}

/// A server's name hashed as OpenSSH does: `|1|salt|HMAC-SHA1 of the name`. It hides names from a
/// reader of the file; the server's key is what is trusted.
fn hashed(name: &str) -> Result<String> {
    let mut salt = [0; 20];
    getrandom::fill(&mut salt).map_err(|_| "Cannot hash the server's name.")?;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt);
    let base64 = crate::alert_delivery::base64;
    let sum = hmac::sign(&key, name.as_bytes());
    Ok(format!("|1|{}|{}", base64(&salt), base64(sum.as_ref())))
}

/// Remembers a server's key a person accepted. Its name is hashed when others in the file are.
pub(super) fn remember(
    path: &std::path::Path,
    host: &str,
    port: u16,
    key: &PublicKey,
) -> Result<()> {
    // Two connections to one server can have asked at the same moment.
    if recorded(path, host, port).is_ok_and(|keys| keys.contains(key)) {
        return Ok(());
    }
    let problem = |e: std::io::Error| format!("The server could not be remembered: {e}");
    let text = key.to_openssh().map_err(|e| e.to_string())?;
    let mut parts = text.split(' ');
    let (Some(kind), Some(data)) = (parts.next(), parts.next()) else {
        return Err("The server's key could not be written down.".into());
    };
    let small = host.to_lowercase();
    if small.is_empty() || small.contains(|c: char| c.is_whitespace() || c.is_control() || c == ',')
    {
        return Err("The server's name cannot be written to known_hosts.".into());
    }
    let before = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(problem(e)),
    };
    let mut name = if port == 22 {
        small
    } else {
        format!("[{small}]:{port}")
    };
    if before
        .split(|b| *b == b'\n')
        .any(|line| line.starts_with(b"|1|"))
    {
        name = hashed(&name)?;
    }
    if let Some(folder) = path.parent().filter(|folder| !folder.is_dir()) {
        let mut made = std::fs::DirBuilder::new();
        made.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut made, 0o700);
        made.create(folder).map_err(problem)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let start = if before.is_empty() || before.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    // One write, so that `ssh` writing at the same moment does not land inside the line.
    options
        .open(path)
        .and_then(|mut file| file.write_all(format!("{start}{name} {kind} {data}\n").as_bytes()))
        .map_err(problem)
}
