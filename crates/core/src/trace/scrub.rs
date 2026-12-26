//! Keeping private details out of a trace. It holds application details only:
//! what LinXTerm did, never who or where. Every text a trace keeps passes through here:
//!
//! - the details of saved sessions, VPNs and shared lists, and this computer's user and machine
//!   names, become labels such as `‹host-3f2a1c›`;
//! - addresses, e-mail addresses, web addresses, user@host, paths, host names and long tokens found
//!   in any text become labels too;
//! - LinXTerm's own data and program folders keep their file names, as `‹data›` and `‹install›`.
//!
//! A label is a keyed hash of the value: the same host has the same label in every process and run
//! of one trace, so events can be followed, while the key never leaves this computer, so a label
//! cannot be checked against a guess.
use regex::Regex;
use ring::hmac;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// What a private value is, which names its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Host,
    User,
    Name,
    Path,
    Address,
    Text,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Host => "host",
            Kind::User => "user",
            Kind::Name => "name",
            Kind::Path => "path",
            Kind::Address => "address",
            Kind::Text => "text",
        }
    }
}

/// The longest text kept from one value; the rest is cut.
pub const MOST_TEXT: usize = 2000;
/// Shorter values are too common to replace on their own.
const SHORTEST_KNOWN: usize = 3;

/// Words of LinXTerm's own events, never treated as private even when a saved value equals one.
const VOCABULARY: &[&str] = &[
    "ssh",
    "sftp",
    "ftp",
    "ftps",
    "rdp",
    "vnc",
    "telnet",
    "rlogin",
    "serial",
    "mosh",
    "shell",
    "local",
    "browser",
    "database",
    "file",
    "files",
    "xdmcp",
    "wsl",
    "true",
    "false",
    "none",
    "null",
    "running",
    "connected",
    "connecting",
    "failed",
    "ended",
    "closed",
    "open",
    "ready",
    "error",
    "password",
    "key",
    "agent",
    "default",
    "auto",
    "automatic",
    "yes",
    "no",
    "off",
    "on",
    "upload",
    "download",
    "copy",
    "move",
    "delete",
    "complete",
    "cancelled",
    "waiting",
    "tcp",
    "udp",
    "http",
    "https",
    "socks",
    "socks5",
    "proxy",
    "tunnel",
    "vpn",
    "windows",
    "linux",
    "utf-8",
    "xterm",
    "xterm-256color",
    "light",
    "dark",
    "classic",
    "balanced",
    "native",
];

/// The keys of saved data that hold choices of LinXTerm's own, not anything of the person's.
const CHOICE_KEYS: &[&str] = &[
    "protocol",
    "kind",
    "type",
    "mode",
    "encoding",
    "terminal_type",
    "theme",
    "format",
    "version",
    "id",
    "auth",
    "authentication",
    "method",
    "cipher",
    "compression",
    "color_scheme",
    "layout",
    "keyboard",
    "quality",
    "security",
    "colour_depth",
    "color_depth",
    "sound",
    "state",
];

pub struct Scrubber {
    key: hmac::Key,
    /// Lower-case value and its kind, longest first.
    known: Vec<(String, Kind)>,
    finder: Option<Regex>,
    /// Folders kept by name, replaced by their own label: (folder as written, label).
    folders: Vec<(String, &'static str)>,
}

impl Scrubber {
    pub fn new(secret: &[u8]) -> Self {
        Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, secret),
            known: Vec::new(),
            finder: None,
            folders: Vec::new(),
        }
    }

    /// The label for a private value: the same value always gives the same label in one trace.
    pub fn label(&self, kind: Kind, value: &str) -> String {
        let tag = hmac::sign(&self.key, value.trim().to_lowercase().as_bytes());
        let hex: String = tag.as_ref()[..3]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("‹{}-{hex}›", kind.word())
    }

    /// A folder of LinXTerm's own whose files may be named: its data or its program folder.
    pub fn keep_folder(&mut self, folder: &str, label: &'static str) {
        let folder = folder.trim_end_matches(['/', '\\']);
        if folder.len() < 4 {
            return;
        }
        for written in [folder.to_string(), folder.replace('\\', "/")] {
            if !self.folders.iter().any(|(f, _)| *f == written) {
                self.folders.push((written, label));
            }
        }
        self.folders
            .sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
    }

    /// Notes a private value, to be replaced wherever it appears.
    pub fn know(&mut self, kind: Kind, value: &str) {
        let value = value.trim();
        if value.chars().count() < SHORTEST_KNOWN
            || VOCABULARY.contains(&value.to_lowercase().as_str())
            || value.chars().all(|c| c.is_ascii_digit())
        {
            return;
        }
        let lower = value.to_lowercase();
        if self.known.iter().any(|(k, _)| *k == lower) {
            return;
        }
        self.known.push((lower, kind));
        self.known
            .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        self.finder = None;
    }

    /// Notes every private value of saved data: each string, apart from LinXTerm's own choices.
    pub fn know_json(&mut self, value: &Value) {
        self.walk(None, value);
    }

    fn walk(&mut self, key: Option<&str>, value: &Value) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    if !CHOICE_KEYS.contains(&k.as_str()) {
                        self.walk(Some(k), v);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|v| self.walk(key, v)),
            Value::String(s) => {
                let kind = kind_of(key.unwrap_or(""));
                self.know(kind, s);
                // A command line or list of hosts: its words too.
                if s.contains([' ', ',', ';']) {
                    for word in s.split([' ', ',', ';']) {
                        if word.contains(['.', '@', '/', '\\']) {
                            self.know(kind, word.trim_matches(['"', '\'']));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// A text with nothing private left in it.
    pub fn text(&mut self, text: &str) -> String {
        let mut text: String = if text.chars().count() > MOST_TEXT {
            text.chars().take(MOST_TEXT).collect::<String>() + "…"
        } else {
            text.to_string()
        };
        for (folder, label) in &self.folders {
            text = replace_case_insensitive(&text, folder, label);
        }
        text = self.replace_known(&text);
        let p = patterns();
        text = p
            .email
            .replace_all(&text, |c: &regex::Captures| self.label(Kind::User, &c[0]))
            .into_owned();
        text = p
            .url
            .replace_all(&text, |c: &regex::Captures| {
                let scheme = &c[1];
                if scheme.eq_ignore_ascii_case("qrc") {
                    c[0].to_string()
                } else {
                    format!("{scheme}://{}", self.label(Kind::Address, &c[2]))
                }
            })
            .into_owned();
        text = p
            .user_at_host
            .replace_all(&text, |c: &regex::Captures| {
                format!(
                    "{}@{}",
                    self.label(Kind::User, &c[1]),
                    self.label(Kind::Host, &c[2])
                )
            })
            .into_owned();
        text = p
            .windows_path
            .replace_all(&text, |c: &regex::Captures| path_label(&c[0]))
            .into_owned();
        text = p
            .unix_path
            .replace_all(&text, |c: &regex::Captures| {
                let path = &c[2];
                let kept = [
                    "/usr/", "/lib/", "/lib64/", "/proc/", "/sys/", "/dev/", "/etc/", "/opt/",
                ];
                if kept.iter().any(|k| path.starts_with(k)) || path == "/" {
                    c[0].to_string()
                } else {
                    format!("{}{}", &c[1], path_label(path))
                }
            })
            .into_owned();
        text = p
            .ipv4
            .replace_all(&text, |c: &regex::Captures| {
                let address = &c[0];
                if matches!(address, "127.0.0.1" | "0.0.0.0" | "255.255.255.255") {
                    address.to_string()
                } else {
                    self.label(Kind::Address, address)
                }
            })
            .into_owned();
        text = p
            .ipv6
            .replace_all(&text, |c: &regex::Captures| {
                let address = &c[0];
                let colons = address.matches(':').count();
                let hex_letter = address.chars().any(|ch| ch.is_ascii_alphabetic());
                if address == "::1"
                    || address == "::"
                    || !(address.contains("::") || colons >= 5 || hex_letter && colons >= 2)
                {
                    address.to_string()
                } else {
                    self.label(Kind::Address, address)
                }
            })
            .into_owned();
        text = p
            .domain
            .replace_all(&text, |c: &regex::Captures| {
                let name = &c[0];
                let last = name.rsplit('.').next().unwrap_or("");
                let labels = name.split('.').count();
                let lower_tail = last.chars().all(|ch| ch.is_ascii_lowercase());
                if FILE_ENDINGS.contains(&last.to_ascii_lowercase().as_str())
                    || !lower_tail
                    || (labels < 3 && !COMMON_ENDINGS.contains(&last))
                {
                    name.to_string()
                } else {
                    self.label(Kind::Host, name)
                }
            })
            .into_owned();
        text = p
            .token
            .replace_all(&text, |c: &regex::Captures| {
                let token = &c[0];
                // Words of letters only, as in a long identifier, stay.
                if token.chars().any(|ch| ch.is_ascii_digit()) {
                    "‹token›".to_string()
                } else {
                    token.to_string()
                }
            })
            .into_owned();
        text
    }

    /// A JSON value with every text in it made safe; keys are LinXTerm's own and stay.
    pub fn value(&mut self, value: &Value) -> Value {
        match value {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(items) => Value::Array(items.iter().map(|v| self.value(v)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Settings as a trace keeps them: on or off, numbers, and LinXTerm's own choices by name;
    /// anything the person wrote is only said to be set.
    pub fn settings(&mut self, value: &Value) -> Value {
        match value {
            Value::String(s) if s.is_empty() => Value::String(String::new()),
            Value::String(s) => {
                let choice = s.len() <= 24
                    && s.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c))
                    || (s.len() == 7
                        && s.starts_with('#')
                        && s[1..].chars().all(|c| c.is_ascii_hexdigit()));
                let kept = self.text(s);
                if choice && kept == *s {
                    Value::String(kept)
                } else {
                    Value::String("‹set›".into())
                }
            }
            Value::Array(items) => Value::Array(items.iter().map(|v| self.settings(v)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.settings(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn replace_known(&mut self, text: &str) -> String {
        if self.known.is_empty() {
            return text.to_string();
        }
        if self.finder.is_none() {
            let alternatives: Vec<String> =
                self.known.iter().map(|(k, _)| regex::escape(k)).collect();
            self.finder = Regex::new(&format!("(?i)(?:{})", alternatives.join("|"))).ok();
        }
        let Some(finder) = self.finder.as_ref() else {
            return text.to_string();
        };
        let kinds: BTreeMap<&str, Kind> = self
            .known
            .iter()
            .map(|(k, kind)| (k.as_str(), *kind))
            .collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        let mut from = 0;
        while let Some(found) = finder.find_at(text, from) {
            let before = text[..found.start()].chars().next_back();
            let after = text[found.end()..].chars().next();
            let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if edge(before) && edge(after) {
                let lower = found.as_str().to_lowercase();
                let kind = kinds.get(lower.as_str()).copied().unwrap_or(Kind::Text);
                out.push_str(&text[at..found.start()]);
                out.push_str(&self.label(kind, found.as_str()));
                at = found.end();
                from = found.end();
            } else {
                from = found.start()
                    + text[found.start()..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
            }
            if from >= text.len() {
                break;
            }
        }
        out.push_str(&text[at..]);
        out
    }
}

/// The kind of a saved value, from its key.
fn kind_of(key: &str) -> Kind {
    let key = key.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| key.contains(w));
    if has(&[
        "host", "server", "gateway", "portal", "address", "proxy", "jump", "domain", "url",
    ]) {
        Kind::Host
    } else if has(&["user", "login", "account", "owner"]) {
        Kind::User
    } else if has(&["path", "folder", "directory", "file", "dir"]) {
        Kind::Path
    } else if has(&[
        "name",
        "label",
        "title",
        "group",
        "description",
        "note",
        "comment",
    ]) {
        Kind::Name
    } else {
        Kind::Text
    }
}

/// A path's label: only its file ending stays, which says what kind of file it was.
fn path_label(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    match name.rsplit_once('.') {
        Some((stem, ending))
            if !stem.is_empty()
                && (1..=5).contains(&ending.len())
                && ending.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            format!("‹path›.{ending}")
        }
        _ => "‹path›".to_string(),
    }
}

fn replace_case_insensitive(text: &str, find: &str, with: &str) -> String {
    if find.is_empty() {
        return text.to_string();
    }
    match Regex::new(&format!("(?i){}", regex::escape(find))) {
        Ok(re) => re.replace_all(text, regex::NoExpand(with)).into_owned(),
        Err(_) => text.to_string(),
    }
}

/// Endings of file names, which a host name pattern must leave alone.
const FILE_ENDINGS: &[&str] = &[
    "qml", "js", "mjs", "rs", "cpp", "cc", "c", "h", "hpp", "dll", "so", "exe", "json", "jsonl",
    "svg", "png", "jpg", "jpeg", "gif", "ico", "txt", "log", "zip", "toml", "md", "ini", "conf",
    "cfg", "xml", "html", "htm", "css", "py", "sh", "ps1", "deb", "appimage", "msi", "pak", "bin",
    "dat", "qm", "qmlc", "ttf", "otf", "pem", "crt", "key", "pub", "ppk", "csv", "sql", "db",
    "sqlite", "yaml", "yml", "lock", "tmp", "bak", "old", "core", "pdf", "wav",
];

/// Endings that make even a two-part name a host's.
const COMMON_ENDINGS: &[&str] = &[
    "com",
    "net",
    "org",
    "io",
    "dev",
    "app",
    "local",
    "lan",
    "internal",
    "corp",
    "home",
    "arpa",
    "edu",
    "gov",
    "mil",
    "int",
    "co",
    "uk",
    "de",
    "nl",
    "za",
    "au",
    "ca",
    "fr",
    "jp",
    "cn",
    "ru",
    "us",
    "info",
    "biz",
    "me",
    "cloud",
    "tech",
    "online",
    "site",
    "xyz",
    "be",
    "ch",
    "at",
    "se",
    "no",
    "dk",
    "fi",
    "es",
    "it",
    "pl",
    "br",
    "in",
    "nz",
    "ie",
    "eu",
    "test",
    "example",
    "localdomain",
    "intra",
    "priv",
    "private",
];

struct Patterns {
    email: Regex,
    url: Regex,
    user_at_host: Regex,
    windows_path: Regex,
    unix_path: Regex,
    ipv4: Regex,
    ipv6: Regex,
    domain: Regex,
    token: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| Patterns {
        email: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
            .unwrap(),
        url: Regex::new(r#"\b([A-Za-z][A-Za-z0-9+.-]{1,15})://([^\s"'<>]+)"#).unwrap(),
        user_at_host: Regex::new(r"\b([A-Za-z0-9._-]+)@([A-Za-z0-9._-]+|\[[0-9A-Fa-f:.]+\])")
            .unwrap(),
        windows_path: Regex::new(r#"(?:\b[A-Za-z]:[\\/]|\\\\[^\s\\/"']+[\\/])[^\s"'<>|*?]*"#)
            .unwrap(),
        unix_path: Regex::new(r#"(^|[\s"'(\[=,])(/[^\s"'<>:,;)\]]*)"#).unwrap(),
        ipv4: Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").unwrap(),
        ipv6: Regex::new(r"(?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4}").unwrap(),
        domain: Regex::new(
            r"\b(?:[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?\.)+[A-Za-z]{2,24}\b",
        )
        .unwrap(),
        token: Regex::new(r"\b[A-Za-z0-9+/_=-]{32,}").unwrap(),
    })
}
