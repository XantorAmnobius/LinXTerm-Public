//! Reads connection metadata from other SSH clients' files. Each parser takes only the fields
//! it names, so passwords and other secrets are never read, kept or copied. Nothing connects.
use crate::{Session, Settings, SshOptions, TerminalOptions};
use serde::Serialize;
use std::collections::BTreeMap;

pub const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;
const MAX_SESSIONS: usize = 2000;
const MAX_REPORTED: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Proposed {
    pub session: Session,
    /// A saved session already has the same protocol, host, port and username.
    pub duplicate: bool,
    /// Settings that were present but not imported, by name only and never by value.
    pub notes: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub format: String,
    pub sessions: Vec<Proposed>,
    pub skipped: Vec<Skipped>,
    pub skipped_count: usize,
    /// About the file as a whole, such as Include lines that were not followed.
    pub notes: Vec<String>,
}
#[derive(Default)]
struct Builder {
    sessions: Vec<Proposed>,
    skipped: Vec<Skipped>,
    skipped_count: usize,
    notes: Vec<String>,
}
impl Builder {
    fn skip(&mut self, name: &str, reason: impl Into<String>) {
        self.skipped_count += 1;
        if self.skipped.len() < MAX_REPORTED {
            self.skipped.push(Skipped {
                name: printable(name),
                reason: reason.into(),
            });
        }
    }
    fn note(&mut self, note: &str) {
        if !self.notes.iter().any(|n| n == note) {
            self.notes.push(note.into());
        }
    }
    fn add(&mut self, mut session: Session, notes: Vec<String>) {
        session.id = format!("import-{}", self.sessions.len() + 1);
        let name = session.name.clone();
        if self.sessions.len() >= MAX_SESSIONS {
            return self.skip(&name, "more than 2,000 sessions in one import");
        }
        match session.validate() {
            Ok(()) => self.sessions.push(Proposed {
                session,
                duplicate: false,
                notes,
            }),
            Err(error) => self.skip(&name, error),
        }
    }
}
/// Names may come from hostile files, so show control characters rather than act on them.
fn printable(value: &str) -> String {
    value
        .chars()
        .take(200)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
fn session_name(value: &str) -> String {
    printable(value).chars().take(120).collect()
}
fn ssh_session(name: &str, folder: &str, host: String, port: u16, username: String) -> Session {
    Session {
        id: String::new(),
        name: session_name(name),
        folder: folder.into(),
        host,
        port,
        settings: Settings::Ssh {
            username,
            identity_file: None,
            options: SshOptions::default(),
        },
        terminal: TerminalOptions::default(),
        reconnect: Default::default(),
        tunnels: Vec::new(),
        vpn: None,
    }
}
fn session_of(name: &str, folder: &str, host: String, port: u16, settings: Settings) -> Session {
    Session {
        settings,
        ..ssh_session(name, folder, host, port, String::new())
    }
}
fn sftp_settings(username: String) -> Settings {
    Settings::Sftp {
        username,
        identity_file: None,
        options: SshOptions::default(),
    }
}
/// UTF-16 for registry exports, UTF-8 with or without a mark, otherwise Latin-1 so that one
/// accented name in an older file does not refuse all of it.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("The import file is limited to 4 MiB.".into());
    }
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .iter()
            .step_by(2)
            .zip(rest.iter().skip(1).step_by(2))
            .map(|(low, high)| u16::from_le_bytes([*low, *high]))
            .collect();
        return String::from_utf16(&units).map_err(|_| "This file is not valid UTF-16.".into());
    }
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    Ok(match std::str::from_utf8(body) {
        Ok(text) => text.into(),
        Err(_) => body.iter().map(|&b| b as char).collect(),
    })
}
/// Recognizes the format from the content, then marks sessions that match an existing one.
pub fn preview(bytes: &[u8], existing: &[Session]) -> Result<Preview, String> {
    let text = decode(bytes)?;
    let (format, mut built) = if text.contains("SimonTatham\\PuTTY\\Sessions") {
        ("PuTTY", parse_putty(&text))
    } else if text
        .lines()
        .any(|l| l.trim_start().starts_with("[Sessions\\"))
    {
        ("WinSCP", parse_winscp(&text))
    } else if text.contains("<FileZilla3") {
        ("FileZilla", parse_filezilla(&text))
    } else if text
        .lines()
        .any(|l| l.trim_start().starts_with("[Bookmarks"))
    {
        ("MobaXterm", parse_mobaxterm(&text))
    } else if text.lines().any(|l| {
        l.trim_start()
            .split(|c: char| c.is_whitespace() || c == '=')
            .next()
            .is_some_and(|key| key.eq_ignore_ascii_case("host"))
    }) {
        ("OpenSSH", parse_openssh(&text))
    } else {
        return Err(
            "This does not look like an OpenSSH config, a PuTTY .reg export, a MobaXterm .mxtsessions export, a WinSCP.ini or a FileZilla sitemanager.xml."
                .into(),
        );
    };
    for proposed in &mut built.sessions {
        proposed.duplicate = existing
            .iter()
            .any(|saved| same_target(saved, &proposed.session));
    }
    Ok(Preview {
        format: format.into(),
        sessions: built.sessions,
        skipped: built.skipped,
        skipped_count: built.skipped_count,
        notes: built.notes,
    })
}
fn same_target(a: &Session, b: &Session) -> bool {
    // The same rule as saving one by hand.
    a.identity().is_some() && a.identity() == b.identity()
}

// ---- OpenSSH client configuration ----

/// `Key value`, `Key=value` or `Key "quoted value"`, with `#` comments.
fn config_line(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let split = line
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(line.len());
    let key = line[..split].to_ascii_lowercase();
    let rest = line[split..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    let mut values = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in rest.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '#' if !quoted && !started => break,
            c if c.is_whitespace() && !quoted => {
                if started {
                    values.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        values.push(current);
    }
    Some((key, values))
}
/// OpenSSH's `*` and `?` patterns, matched without recursion: at most the pattern's length times the
/// name's steps. The recursive match it replaced took exponential time on a pattern of many stars,
/// which the fuzz target `session_import` found (a crafted config hung the import).
fn glob(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0, 0);
    // The last star seen, and where in the text it last began to match.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == '?' || c.eq_ignore_ascii_case(&text[t]) => {
                p += 1;
                t += 1;
            }
            _ => match star {
                // Let the last star take one more character, and try again after it.
                Some((s, from)) => {
                    star = Some((s, from + 1));
                    p = s + 1;
                    t = from + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}
fn pattern_matches(patterns: &[String], alias: &str) -> bool {
    let text: Vec<char> = alias.chars().collect();
    let mut matched = false;
    for pattern in patterns {
        let (negated, body) = match pattern.strip_prefix('!') {
            Some(body) => (true, body),
            None => (false, pattern.as_str()),
        };
        if glob(&body.chars().collect::<Vec<_>>(), &text) {
            if negated {
                return false;
            }
            matched = true;
        }
    }
    matched
}
struct Block {
    /// None is everything before the first Host line, which applies to all hosts.
    patterns: Option<Vec<String>>,
    entries: Vec<(String, Vec<String>)>,
}
fn expand_home(path: &str) -> Option<String> {
    let rest = path.strip_prefix("~/").or(path.strip_prefix("~\\"));
    let Some(rest) = rest else {
        // Tokens such as %h depend on the connection, and ~user on another account.
        return (!path.contains('%') && !path.starts_with('~')).then(|| path.into());
    };
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok()?;
    Some(format!("{}/{}", home.trim_end_matches(['/', '\\']), rest))
}
fn truthy(value: &str) -> bool {
    value.eq_ignore_ascii_case("yes") || value.eq_ignore_ascii_case("true")
}
fn parse_openssh(text: &str) -> Builder {
    let mut built = Builder::default();
    let mut blocks = vec![Block {
        patterns: None,
        entries: vec![],
    }];
    let mut in_match = false;
    let mut aliases: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((key, values)) = config_line(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                in_match = false;
                for value in &values {
                    if !value.contains(['*', '?', '!']) && !aliases.contains(value) {
                        aliases.push(value.clone());
                    }
                }
                blocks.push(Block {
                    patterns: Some(values),
                    entries: vec![],
                });
            }
            "match" => {
                in_match = true;
                built.note("Match blocks were not evaluated, so their settings are not included.");
            }
            "include" => {
                built.note("Include lines were not followed. Import those files separately.")
            }
            _ if !in_match => blocks.last_mut().unwrap().entries.push((key, values)),
            _ => (),
        }
    }
    for alias in aliases {
        openssh_host(&alias, &blocks, &mut built);
    }
    built
}
fn openssh_host(alias: &str, blocks: &[Block], built: &mut Builder) {
    // As in OpenSSH, the first value found for each setting wins.
    let mut settings: BTreeMap<&str, &Vec<String>> = BTreeMap::new();
    let mut identities = 0;
    for block in blocks {
        if block
            .patterns
            .as_ref()
            .is_some_and(|p| !pattern_matches(p, alias))
        {
            continue;
        }
        for (key, values) in &block.entries {
            if key == "identityfile" {
                identities += 1;
            }
            settings.entry(key).or_insert(values);
        }
    }
    let first = |key: &str| {
        settings
            .get(key)
            .and_then(|v| v.first())
            .map(String::as_str)
    };
    let mut notes = Vec::new();
    let host = first("hostname").unwrap_or(alias).replace("%h", alias);
    let port = match first("port") {
        None => 22,
        Some(value) => match value.parse() {
            Ok(port) => port,
            Err(_) => return built.skip(alias, "its Port is not a number from 1 to 65535"),
        },
    };
    let jump = match first("proxyjump") {
        None => String::new(),
        Some(value) if value.eq_ignore_ascii_case("none") => String::new(),
        Some(value) if value.contains(',') => {
            return built.skip(
                alias,
                "it needs a chain of jump hosts, and LinXTerm supports one",
            )
        }
        Some(value) => value.strip_prefix("ssh://").unwrap_or(value).into(),
    };
    let mut session = ssh_session(
        alias,
        "OpenSSH import",
        host,
        port,
        first("user").unwrap_or_default().into(),
    );
    let mut options = SshOptions {
        jump_host: jump,
        compression: first("compression").is_some_and(truthy),
        forward_x11: first("forwardx11").is_some_and(truthy),
        forward_agent: first("forwardagent").is_some_and(truthy),
        ..SshOptions::default()
    };
    match first("serveraliveinterval").map(str::parse) {
        // A 0 written down is a choice to have none.
        Some(Ok(0)) => options.keepalive_off = true,
        Some(Ok(seconds)) if seconds <= 3600 => options.server_alive_interval = seconds,
        Some(_) => notes.push("ServerAliveInterval".to_string()),
        None => (),
    }
    match first("connecttimeout").map(str::parse) {
        Some(Ok(seconds)) if seconds <= 600 => options.connect_timeout = seconds,
        Some(_) => notes.push("ConnectTimeout".to_string()),
        None => (),
    }
    let mut identity = None;
    match first("identityfile") {
        Some(value) if value.eq_ignore_ascii_case("none") => (),
        Some(value) => match expand_home(value) {
            Some(path) => identity = Some(path),
            None => notes.push("IdentityFile".to_string()),
        },
        None => (),
    }
    if identities > 1 {
        notes.push("additional IdentityFile entries".to_string());
    }
    for key in [
        "proxycommand",
        "localforward",
        "remoteforward",
        "dynamicforward",
        "remotecommand",
        "certificatefile",
        "sendenv",
        "setenv",
    ] {
        if settings.contains_key(key) {
            notes.push(key.to_string());
        }
    }
    if settings.contains_key("proxycommand") {
        // It would connect differently from what the user configured.
        return built.skip(alias, "it uses ProxyCommand, which LinXTerm does not run");
    }
    if let Settings::Ssh {
        identity_file,
        options: slot,
        ..
    } = &mut session.settings
    {
        *identity_file = identity;
        *slot = options;
    }
    built.add(session, notes);
}

// ---- PuTTY registry export ----

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // Slicing bytes, not the string: a stray % can precede a multi-byte character.
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let digits = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = digits.and_then(|d| u8::from_str_radix(d, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn reg_value(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix('"')?;
    let (key, value) = rest.split_once("\"=")?;
    if let Some(hex) = value.strip_prefix("dword:") {
        return Some((
            key.into(),
            u32::from_str_radix(hex.trim(), 16).ok()?.to_string(),
        ));
    }
    let inner = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some((
        key.into(),
        inner
            .replace("\\\\", "\u{0}")
            .replace("\\\"", "\"")
            .replace('\u{0}', "\\"),
    ))
}
fn parse_putty(text: &str) -> Builder {
    const PREFIX: &str = "\\Software\\SimonTatham\\PuTTY\\Sessions\\";
    let mut built = Builder::default();
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    let mut finished = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            finished.extend(current.take());
            if let Some(index) = line.find(PREFIX) {
                let name = line[index + PREFIX.len()..].trim_end_matches(']');
                current = Some((percent_decode(name), BTreeMap::new()));
            }
        } else if let Some((_, values)) = &mut current {
            if let Some((key, value)) = reg_value(line) {
                // Taken by name below, so a stored proxy password is never used or kept.
                values.insert(key, value);
            }
        }
    }
    finished.extend(current);
    for (name, values) in finished {
        putty_session(&name, &values, &mut built);
    }
    built
}
fn putty_session(name: &str, values: &BTreeMap<String, String>, built: &mut Builder) {
    let get = |key: &str| values.get(key).map(String::as_str).unwrap_or_default();
    let on = |key: &str| get(key) != "0" && !get(key).is_empty();
    let protocol = get("Protocol").to_ascii_lowercase();
    if protocol == "serial" {
        return putty_serial(name, values, built);
    }
    let host_field = get("HostName");
    if host_field.is_empty() {
        // PuTTY's Default Settings and other templates have no host.
        return built.skip(name, "it has no host name");
    }
    if !matches!(protocol.as_str(), "" | "ssh" | "telnet" | "rlogin") {
        return built.skip(
            name,
            format!(
                "LinXTerm does not import {} sessions yet",
                printable(&protocol)
            ),
        );
    }
    let (user, host) = match host_field.rsplit_once('@') {
        Some((user, host)) => (user, host),
        None => (get("UserName"), host_field),
    };
    let port = match get("PortNumber") {
        "" => match protocol.as_str() {
            "telnet" => 23,
            "rlogin" => 513,
            _ => 22,
        },
        value => match value.parse() {
            Ok(port) => port,
            Err(_) => return built.skip(name, "its port is not a number from 1 to 65535"),
        },
    };
    let mut notes = Vec::new();
    if on("ProxyMethod") {
        // A session reached through a proxy would connect differently here.
        return built.skip(name, "it uses a PuTTY proxy, which is not imported");
    }
    if protocol == "telnet" || protocol == "rlogin" {
        let username = user.to_string();
        let settings = if protocol == "telnet" {
            Settings::Telnet {
                username,
                proxy: None,
            }
        } else {
            Settings::Rlogin { username }
        };
        return built.add(
            session_of(name, "PuTTY import", host.into(), port, settings),
            Vec::new(),
        );
    }
    let mut session = ssh_session(name, "PuTTY import", host.into(), port, user.into());
    let key = get("PublicKeyFile");
    let identity = if key.is_empty() {
        None
    } else if key.to_ascii_lowercase().ends_with(".ppk") {
        notes.push("PuTTY-format key (.ppk): convert it to OpenSSH format and set it".to_string());
        None
    } else {
        Some(key.to_string())
    };
    if !get("PortForwardings").is_empty() {
        notes.push("PortForwardings".to_string());
    }
    if !get("RemoteCommand").is_empty() {
        notes.push("RemoteCommand".to_string());
    }
    if let Settings::Ssh {
        identity_file,
        options,
        ..
    } = &mut session.settings
    {
        *identity_file = identity;
        options.compression = on("Compression");
        options.forward_x11 = on("X11Forward");
        options.forward_agent = on("AgentFwd");
        if let Ok(seconds) = get("PingIntervalSecs").parse::<u16>() {
            if seconds <= 3600 {
                options.server_alive_interval = seconds;
            }
        }
    }
    built.add(session, notes);
}

/// PuTTY's serial settings: its line, speed and framing, with parity and flow control as PuTTY's
/// own numbers and stop bits counted in halves.
fn putty_serial(name: &str, values: &BTreeMap<String, String>, built: &mut Builder) {
    let get = |key: &str| values.get(key).map(String::as_str).unwrap_or_default();
    let device = get("SerialLine").trim();
    if device.is_empty() {
        return built.skip(name, "it has no serial line");
    }
    let number = |key: &str, default: u32| match get(key) {
        "" => Some(default),
        value => value.parse::<u32>().ok(),
    };
    let Some(baud) = number("SerialSpeed", 9600) else {
        return built.skip(name, "its serial speed is not a number");
    };
    let Some(data_bits) = number("SerialDataBits", 8).and_then(|b| u8::try_from(b).ok()) else {
        return built.skip(name, "its data bits are not a number");
    };
    let stop_bits = match number("SerialStopHalfbits", 2) {
        Some(2) => 1,
        Some(4) => 2,
        _ => return built.skip(name, "LinXTerm uses 1 or 2 stop bits"),
    };
    let parity = match number("SerialParity", 0) {
        Some(0) => "none",
        Some(1) => "odd",
        Some(2) => "even",
        _ => return built.skip(name, "LinXTerm has no mark or space parity"),
    };
    let flow = match number("SerialFlowControl", 1) {
        Some(0) => "none",
        Some(1) => "software",
        Some(2) => "hardware",
        _ => return built.skip(name, "LinXTerm has no DSR/DTR flow control"),
    };
    let settings = Settings::Serial {
        device: device.to_string(),
        baud,
        data_bits,
        parity: parity.into(),
        stop_bits,
        flow: flow.into(),
        input: crate::serial::InputOptions::default(),
    };
    built.add(
        session_of(name, "PuTTY import", "localhost".into(), 1, settings),
        Vec::new(),
    );
}

// ---- WinSCP.ini ----

/// `[Sessions\Folder/Name]` sections, percent-encoded. Only the host, port, username, protocol
/// and FTP encryption are read: stored passwords and every other setting are left alone.
fn parse_winscp(text: &str) -> Builder {
    const WANTED: [&str; 5] = ["HostName", "PortNumber", "UserName", "FSProtocol", "Ftps"];
    let mut built = Builder::default();
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    let mut finished = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            finished.extend(current.take());
            if let Some(name) = line
                .strip_prefix("[Sessions\\")
                .and_then(|rest| rest.strip_suffix(']'))
            {
                current = Some((percent_decode(name), BTreeMap::new()));
            }
        } else if let Some((_, values)) = &mut current {
            if let Some((key, value)) = line.split_once('=') {
                if WANTED.contains(&key.trim()) {
                    values.insert(key.trim().into(), percent_decode(value.trim()));
                }
            }
        }
    }
    finished.extend(current);
    for (path, values) in finished {
        winscp_session(&path, &values, &mut built);
    }
    if !built.sessions.is_empty() {
        built.note("WinSCP settings other than host, port, username, protocol and FTP encryption were not imported, and no stored password was read.");
    }
    built
}
fn winscp_session(path: &str, values: &BTreeMap<String, String>, built: &mut Builder) {
    let get = |key: &str| values.get(key).map(String::as_str).unwrap_or_default();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let host = get("HostName").trim();
    if host.is_empty() {
        // WinSCP's Default Settings has no host.
        return built.skip(name, "it has no host name");
    }
    let user = get("UserName").to_string();
    // WinSCP's own numbers: 0 SCP, 1 SFTP falling back to SCP, 2 SFTP only, 5 FTP, 6 WebDAV, 7 S3.
    // Absent means SFTP, WinSCP's default.
    let (settings, default_port) = match get("FSProtocol") {
        "" | "1" | "2" => (sftp_settings(user), 22),
        "5" => {
            let (security, port) = match get("Ftps") {
                "" | "0" => ("none", 21),
                "1" => ("implicit", 990),
                "2" | "3" => ("explicit", 21),
                _ => return built.skip(name, "its FTP encryption is not one LinXTerm knows"),
            };
            (
                Settings::Ftp {
                    username: user,
                    security: security.into(),
                    active: false,
                    proxy: None,
                },
                port,
            )
        }
        "0" => {
            return built.skip(
                name,
                "LinXTerm has no SCP sessions yet; choose SFTP if the server offers it",
            )
        }
        "6" => return built.skip(name, "LinXTerm has no WebDAV sessions yet"),
        "7" => {
            return built.skip(
                name,
                "S3 sites are not imported; add an S3 session for it in LinXTerm",
            )
        }
        _ => return built.skip(name, "its protocol is not one LinXTerm knows"),
    };
    let port = match get("PortNumber") {
        "" => default_port,
        value => match value.parse() {
            Ok(port) => port,
            Err(_) => return built.skip(name, "its port is not a number from 1 to 65535"),
        },
    };
    let mut full_folder = "WinSCP import".to_string();
    for part in folder.split('/').filter(|p| !p.is_empty()) {
        full_folder.push_str(" / ");
        full_folder.push_str(part);
    }
    built.add(
        session_of(name, &full_folder, host.into(), port, settings),
        Vec::new(),
    );
}

// ---- FileZilla sitemanager.xml ----

/// Text with XML's escapes undone. Unknown or malformed escapes are kept as written.
fn xml_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';')
            .map(|(i, _)| i)
        else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| entity.strip_prefix('#').map(|d| d.parse::<u32>()))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
/// The sites under `<Servers>`, each in the folders it is in. Only a few named elements of each
/// site are kept, so its password, in `<Pass>`, is never read into anything.
fn parse_filezilla(text: &str) -> Builder {
    const WANTED: [&str; 6] = ["Host", "Port", "Protocol", "Logontype", "User", "Name"];
    let mut built = Builder::default();
    let mut stack: Vec<String> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let mut site: Option<BTreeMap<String, String>> = None;
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        let content = &rest[..open];
        if let Some(top) = stack.last() {
            if let Some(fields) = &mut site {
                let parent = stack.len() >= 2 && stack[stack.len() - 2] == "Server";
                if parent && WANTED.contains(&top.as_str()) {
                    fields
                        .entry(top.clone())
                        .or_default()
                        .push_str(&xml_text(content));
                }
            } else if top == "Folder" {
                // A folder's name is its text before its first site or folder.
                if let Some(name) = folders.last_mut().filter(|n| n.is_empty()) {
                    *name = printable(xml_text(content).trim());
                }
            }
        }
        rest = &rest[open..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[1..close];
        rest = &rest[close + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if tag.starts_with('/') {
            match stack.pop().as_deref() {
                Some("Server") => {
                    if let Some(fields) = site.take() {
                        filezilla_site(&fields, &folders, &mut built);
                    }
                }
                Some("Folder") => {
                    folders.pop();
                }
                _ => {}
            }
            continue;
        }
        if tag.ends_with('/') {
            continue;
        }
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string();
        if stack.len() >= 64 {
            built.note("Folders nested more than 64 deep were not read.");
            break;
        }
        match name.as_str() {
            "Folder" if site.is_none() => folders.push(String::new()),
            "Server" if site.is_none() => site = Some(BTreeMap::new()),
            _ => {}
        }
        stack.push(name);
    }
    if !built.sessions.is_empty() {
        built.note("FileZilla settings other than host, port, username and protocol were not imported, and no stored password was read.");
    }
    built
}
fn filezilla_site(fields: &BTreeMap<String, String>, folders: &[String], built: &mut Builder) {
    let get = |key: &str| fields.get(key).map(|v| v.trim()).unwrap_or_default();
    let host = get("Host");
    let name = if get("Name").is_empty() {
        host
    } else {
        get("Name")
    };
    if host.is_empty() {
        return built.skip(name, "it has no host name");
    }
    // FileZilla's logon type 0 is anonymous.
    let user = if get("Logontype") == "0" {
        String::new()
    } else {
        get("User").to_string()
    };
    let mut notes = Vec::new();
    // FileZilla's protocol numbers: 0 FTP using TLS when offered, 1 SFTP, 3 implicit FTPS,
    // 4 explicit FTPS, 6 plain FTP.
    let (settings, default_port) = match get("Protocol") {
        "1" => (sftp_settings(user), 22),
        protocol @ ("" | "0" | "3" | "4" | "6") => {
            let (security, port) = match protocol {
                "3" => ("implicit", 990),
                "6" => ("none", 21),
                _ => ("explicit", 21),
            };
            if matches!(protocol, "" | "0") {
                notes.push("FileZilla used TLS only when the server offered it; LinXTerm requires it, so choose no encryption for a server without TLS".to_string());
            }
            (
                Settings::Ftp {
                    username: user,
                    security: security.into(),
                    active: false,
                    proxy: None,
                },
                port,
            )
        }
        _ => {
            return built.skip(
                name,
                "LinXTerm imports only FTP and SFTP sites from FileZilla",
            )
        }
    };
    let port = match get("Port") {
        "" => default_port,
        value => match value.parse() {
            Ok(port) => port,
            Err(_) => return built.skip(name, "its port is not a number from 1 to 65535"),
        },
    };
    let mut folder = "FileZilla import".to_string();
    for part in folders.iter().filter(|p| !p.is_empty()) {
        folder.push_str(" / ");
        folder.push_str(part);
    }
    built.add(
        session_of(name, &folder, host.into(), port, settings),
        notes,
    );
}

// ---- MobaXterm session export ----

/// MobaXterm stores `name=#icon#type%host%port%user%…`. Only those fields are read; a session
/// file has no passwords, and the settings further along are not interpreted.
fn parse_mobaxterm(text: &str) -> Builder {
    let mut built = Builder::default();
    let mut folder = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            folder.clear();
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name == "SubRep" {
            folder = value.replace('\\', " / ");
            continue;
        }
        if name == "ImgNum" || !value.starts_with('#') {
            continue;
        }
        mobaxterm_session(name, value, &folder, &mut built);
    }
    if !built.sessions.is_empty() {
        built.note("From MobaXterm: host, port and username; for SSH also X11 forwarding, compression, an SSH gateway and the private key; for RDP the domain. Other settings were not imported.");
    }
    built
}
fn mobaxterm_text(value: &str) -> String {
    value
        .replace("__PTVIRG__", ";")
        .replace("__DBLQUO__", "\"")
        .replace("__DIEZE__", "#")
        .replace("__PIPE__", "|")
        .replace("__PERCENT__", "%")
}
/// An SSH session's settings beyond host, port and user, where the community's notes on the format
/// (studied from MobaXterm 26.3) place them: X11 forwarding at 5, compression at 6, the SSH
/// gateway's hosts, ports and users at 8 to 10, and the private key at 14. The command run at
/// login, at 7, is not imported: it may hold what should not be kept.
fn mobaxterm_ssh(
    fields: &[&str],
    session: &mut Session,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let field = |i: usize| fields.get(i).copied().unwrap_or("");
    let Settings::Ssh {
        username,
        identity_file,
        options,
    } = &mut session.settings
    else {
        return Ok(());
    };
    options.forward_x11 = field(5) == "-1";
    options.compression = field(6) == "-1";
    if !field(7).is_empty() {
        notes.push("the command it runs at login was not imported".into());
    }
    let gateway = field(8);
    if !gateway.is_empty() {
        if gateway.contains("__PIPE__") {
            return Err(
                "it goes through several SSH gateways in turn, which LinXTerm does not chain"
                    .into(),
            );
        }
        let first = |list: &str| list.split("__PIPE__").next().unwrap_or("").to_string();
        let port = first(field(9));
        let port: u16 = if port.is_empty() {
            22
        } else {
            port.parse()
                .map_err(|_| "its SSH gateway's port is not a number from 1 to 65535".to_string())?
        };
        let user = mobaxterm_text(&first(field(10)));
        let user = if user.is_empty() {
            username.clone()
        } else {
            user
        };
        options.jump_host = if user.is_empty() {
            format!("{gateway}:{port}")
        } else {
            format!("{user}@{gateway}:{port}")
        };
    }
    let key = mobaxterm_text(field(14)).replace("_CurrentDrive_", "C:");
    if !key.is_empty() {
        if key.to_ascii_lowercase().ends_with(".ppk") {
            notes.push("PuTTY-format key (.ppk): convert it to OpenSSH format and set it".into());
        } else {
            *identity_file = Some(key);
        }
    }
    Ok(())
}
fn mobaxterm_session(name: &str, value: &str, folder: &str, built: &mut Builder) {
    let Some(connection) = value.split('#').nth(2) else {
        return built.skip(name, "its entry is not in the expected form");
    };
    let fields: Vec<&str> = connection.split('%').collect();
    let field = |i: usize| fields.get(i).copied().unwrap_or("");
    let kind = field(0);
    let label = mobaxterm_text(name);
    let mut full_folder = "MobaXterm import".to_string();
    if !folder.is_empty() {
        full_folder.push_str(" / ");
        full_folder.push_str(&mobaxterm_text(folder));
    }
    const ASSUMED: &str =
        "MobaXterm Telnet, FTP, Mosh and WSL entries were read by assumption; check them in the preview.";
    match kind {
        // A WSL session: by assumption, as the notes on the format give it no fields. It opens the
        // default distribution; the one MobaXterm chose is not known from the entry.
        "14" => {
            built.note(ASSUMED);
            let session = session_of(
                &label,
                &full_folder,
                "localhost".into(),
                1,
                Settings::Wsl {
                    distribution: String::new(),
                },
            );
            return built.add(session, vec!["opens the default WSL distribution".into()]);
        }
        "8" => {
            return built.skip(
                &label,
                "the layout of MobaXterm serial entries is not published, so its settings cannot be read safely",
            )
        }
        "0" | "1" | "4" | "5" | "6" | "7" | "12" => {}
        "" => return built.skip(&label, "its entry is not in the expected form"),
        other => {
            return built.skip(
                &label,
                format!("MobaXterm sessions of type {other} are not imported; LinXTerm imports SSH, SFTP, RDP, VNC, Telnet, FTP, Mosh and WSL ones"),
            )
        }
    }
    if fields.len() < 3 {
        return built.skip(&label, "its entry is not in the expected form");
    }
    let host = field(1);
    let Ok(port) = field(2).parse::<u16>() else {
        return built.skip(&label, "its port is not a number from 1 to 65535");
    };
    let user = mobaxterm_text(field(3));
    let mut notes = Vec::new();
    let session = match kind {
        "0" => {
            let mut session = ssh_session(&label, &full_folder, host.into(), port, user);
            if let Err(reason) = mobaxterm_ssh(&fields, &mut session, &mut notes) {
                return built.skip(&label, reason);
            }
            session
        }
        "4" => {
            // DOMAIN\user names a domain; .\user, an account on that computer, stays as it is.
            let (domain, username) = match user.split_once('\\') {
                Some((domain, name)) if !domain.is_empty() && domain != "." => {
                    (domain.to_string(), name.to_string())
                }
                _ => (String::new(), user),
            };
            if ["5", "6", "7"]
                .iter()
                .any(|i| field(i.parse().unwrap()) == "-1")
            {
                notes.push("drive, printer and port redirection were not imported".into());
            }
            Session {
                settings: Settings::Rdp {
                    options: Default::default(),
                    save_credentials: None,
                    username,
                    domain,
                    dynamic_resolution: true,
                    clipboard: true,
                    shared_folder: None,
                    file_helper: false,
                    remote_scale: None,
                    keyboard_layout: None,
                    all_screens: false,
                    proxy: None,
                    devices: Default::default(),
                },
                ..ssh_session(&label, &full_folder, host.into(), port, String::new())
            }
        }
        "5" => session_of(
            &label,
            &full_folder,
            host.into(),
            port,
            Settings::Vnc {
                view_only: false,
                clipboard: false,
                pointer: String::new(),
                proxy: None,
            },
        ),
        "7" => session_of(&label, &full_folder, host.into(), port, sftp_settings(user)),
        // The published notes on this format name no numbers for these, and these fields are
        // assumed to sit where they do for SSH: the preview says so, and each is ticked by a person.
        "1" => {
            built.note(ASSUMED);
            session_of(
                &label,
                &full_folder,
                host.into(),
                port,
                Settings::Telnet {
                    username: user,
                    proxy: None,
                },
            )
        }
        "6" => {
            built.note(ASSUMED);
            session_of(
                &label,
                &full_folder,
                host.into(),
                port,
                Settings::Ftp {
                    username: user,
                    security: "explicit".into(),
                    active: false,
                    proxy: None,
                },
            )
        }
        _ => {
            built.note(ASSUMED);
            session_of(
                &label,
                &full_folder,
                host.into(),
                port,
                Settings::Mosh { username: user },
            )
        }
    };
    built.add(session, notes);
}
