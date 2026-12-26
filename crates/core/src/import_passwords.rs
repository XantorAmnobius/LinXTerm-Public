//! MobaXterm's exported passwords: lines of `key = password`, where the key is
//! `user@host` (SSH), `ssh22:user@host`, `sftp22:user@host` or `rdp:domain\user@host`. Each is
//! kept in the system vault under the key LinXTerm itself uses for that sign-in, and for the
//! ports of saved sessions that sign in there as the same user. A key that already has a password
//! keeps it: an import only adds. Passwords are held only while they are written, never shown,
//! logged or kept anywhere else.
use crate::credentials::{password_key, rdp_password_key};
use crate::{Session, Settings};
use serde::Serialize;
use std::collections::BTreeMap;
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ssh,
    Rdp,
}

pub struct Entry {
    pub kind: Kind,
    pub user: String,
    pub host: String,
    pub port: u16,
    pub password: Zeroizing<String>,
}

#[derive(Default)]
pub struct Parsed {
    pub entries: Vec<Entry>,
    /// Lines for kinds LinXTerm keeps no password for, by kind.
    pub others: BTreeMap<String, usize>,
    /// Lines that are not `key = password`.
    pub unreadable: usize,
}

/// Reads the export. Blank lines, `[section]` lines and `#` comments are passed over.
pub fn parse(text: &str) -> Parsed {
    let mut parsed = Parsed::default();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('[') || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, password)) = line.split_once(" = ") else {
            parsed.unreadable += 1;
            continue;
        };
        let key = key.trim();
        // A kind and a port before a colon, as ssh22: or rdp:; none before an address is SSH.
        let (kind, port, account) = match key.split_once(':') {
            Some((prefix, rest))
                if !prefix.contains('@')
                    && prefix
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic())
                    && prefix.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                let name: String = prefix
                    .chars()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect();
                let digits = &prefix[name.len()..];
                (name.to_ascii_lowercase(), digits.parse::<u16>().ok(), rest)
            }
            _ => (String::new(), None, key),
        };
        let Some((user, host)) = account.rsplit_once('@') else {
            parsed.unreadable += 1;
            continue;
        };
        let (user, host) = (user.trim(), host.trim());
        if user.is_empty() || host.is_empty() || password.is_empty() || port == Some(0) {
            parsed.unreadable += 1;
            continue;
        }
        let (kind, port) = match kind.as_str() {
            "" | "ssh" | "sftp" => (Kind::Ssh, port.unwrap_or(22)),
            "rdp" => (Kind::Rdp, port.unwrap_or(3389)),
            other => {
                *parsed.others.entry(other.to_string()).or_default() += 1;
                continue;
            }
        };
        parsed.entries.push(Entry {
            kind,
            user: user.to_string(),
            host: host.to_string(),
            port,
            password: Zeroizing::new(password.to_string()),
        });
    }
    parsed
}

/// Where one password goes: its vault key, what it reads as, and a saved session that uses it.
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    pub key: String,
    pub kind: Kind,
    /// user@host:port, as a person reads it.
    pub label: String,
    /// The names of saved sessions that sign in there.
    pub sessions: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    /// Passwords to add, with the index of their entry.
    pub new: Vec<(Target, usize)>,
    /// Keys that already have a password, which stays.
    pub kept: Vec<Target>,
    /// Keys named twice in the file: the first line's password is used.
    pub repeated: usize,
}

fn same_host(a: &str, b: &str) -> bool {
    let plain = |h: &str| {
        h.trim()
            .trim_matches(['[', ']'])
            .trim_end_matches('.')
            .to_lowercase()
    };
    plain(a) == plain(b)
}

/// The keys each entry fills: its own (with MobaXterm's port), and those of saved sessions that
/// sign in to the same host as the same user on another port.
pub fn plan(entries: &[Entry], sessions: &[Session], saved: impl Fn(&str) -> bool) -> Plan {
    let mut plan = Plan::default();
    let mut seen: Vec<String> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let mut targets: Vec<Target> = Vec::new();
        let mut add = |key: String, label: String, session: Option<&str>| match targets
            .iter_mut()
            .find(|t| t.key == key)
        {
            Some(target) => target.sessions.extend(session.map(str::to_string)),
            None => targets.push(Target {
                key,
                kind: entry.kind,
                label,
                sessions: session.map(str::to_string).into_iter().collect(),
            }),
        };
        match entry.kind {
            Kind::Ssh => add(
                password_key(&entry.host, entry.port, &entry.user),
                format!("{}@{}:{}", entry.user, entry.host, entry.port),
                None,
            ),
            Kind::Rdp => add(
                rdp_password_key(&entry.host, entry.port, &entry.user, ""),
                format!("{}@{}:{}", entry.user, entry.host, entry.port),
                None,
            ),
        }
        for session in sessions {
            if !same_host(&session.host, &entry.host) {
                continue;
            }
            match (&session.settings, entry.kind) {
                (Settings::Ssh { username, .. } | Settings::Sftp { username, .. }, Kind::Ssh)
                    if username.eq_ignore_ascii_case(&entry.user) =>
                {
                    add(
                        password_key(&session.host, session.port, username),
                        format!("{username}@{}:{}", session.host, session.port),
                        Some(&session.name),
                    );
                }
                (
                    Settings::Rdp {
                        username, domain, ..
                    },
                    Kind::Rdp,
                ) => {
                    let account = if username.contains('\\') || domain.is_empty() {
                        username.clone()
                    } else {
                        format!("{domain}\\{username}")
                    };
                    if account.eq_ignore_ascii_case(&entry.user) {
                        add(
                            rdp_password_key(&session.host, session.port, username, domain),
                            format!("{account}@{}:{}", session.host, session.port),
                            Some(&session.name),
                        );
                    }
                }
                _ => {}
            }
        }
        // A line whose own key an earlier line named is counted once, and adds nothing.
        if seen.contains(&targets[0].key) {
            plan.repeated += 1;
            continue;
        }
        for target in targets {
            if seen.contains(&target.key) {
                continue;
            }
            seen.push(target.key.clone());
            if saved(&target.key) {
                plan.kept.push(target);
            } else {
                plan.new.push((target, index));
            }
        }
    }
    plan
}

/// Where passwords are kept: the system vault.
pub trait Vault {
    fn has(&self, key: &str) -> bool;
    fn save(&mut self, key: &str, value: &str) -> Result<(), String>;
}

pub struct SystemVault;
impl Vault for SystemVault {
    fn has(&self, key: &str) -> bool {
        crate::credentials::saved_secret(key)
            .ok()
            .flatten()
            .is_some_and(|v| !v.is_empty())
    }
    fn save(&mut self, key: &str, value: &str) -> Result<(), String> {
        crate::credentials::save_secret(key, value)
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    pub added: Vec<Target>,
    pub kept: Vec<Target>,
    pub repeated: usize,
    pub others: BTreeMap<String, usize>,
    pub unreadable: usize,
    /// Keys the vault refused, with its reason; nothing else was changed for them.
    pub failed: Vec<(String, String)>,
}

/// What an import would do, read again just before it is run.
pub fn preview(text: &str, sessions: &[Session], vault: &impl Vault) -> Outcome {
    let parsed = parse(text);
    let plan = plan(&parsed.entries, sessions, |key| vault.has(key));
    Outcome {
        added: plan.new.into_iter().map(|(t, _)| t).collect(),
        kept: plan.kept,
        repeated: plan.repeated,
        others: parsed.others,
        unreadable: parsed.unreadable,
        failed: Vec::new(),
    }
}

/// Adds the passwords that are not saved yet; one already saved is never written over.
pub fn import(text: &str, sessions: &[Session], vault: &mut impl Vault) -> Outcome {
    let parsed = parse(text);
    let plan = plan(&parsed.entries, sessions, |key| vault.has(key));
    let mut outcome = Outcome {
        kept: plan.kept,
        repeated: plan.repeated,
        others: parsed.others,
        unreadable: parsed.unreadable,
        ..Default::default()
    };
    for (target, index) in plan.new {
        // Checked again at the moment of writing: something saved meanwhile is kept.
        if vault.has(&target.key) {
            outcome.kept.push(target);
            continue;
        }
        match vault.save(&target.key, &parsed.entries[index].password) {
            Ok(()) => outcome.added.push(target),
            Err(error) => outcome.failed.push((target.label, error)),
        }
    }
    outcome
}
