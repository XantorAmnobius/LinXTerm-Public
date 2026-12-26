//! Shared session lists: a team keeps its saved sessions in one file on a shared
//! folder, a network drive or a synchronised one, as LinXTerm exports them (Sessions › Export), and
//! each person names that file or folder in Settings. LinXTerm reads it, never writes it, and shows its
//! sessions under "Shared/<name>" in the sidebar beside the person's own. A session file holds no
//! passwords, so neither does a shared list; each person signs in as themself. Editing a shared
//! session saves the person's own copy.
use crate::{Session, SessionStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MOST_SOURCES: usize = 16;
/// A shared list is read up to this size.
pub const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// The file looked for when a folder is named.
pub const FILE_NAME: &str = "linxterm-sessions.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Shown as the folder the list's sessions sit in.
    pub name: String,
    /// The file, or a folder holding linxterm-sessions.json.
    pub path: String,
}

impl Source {
    pub fn validate(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty()
            || name.chars().count() > 60
            || name.contains('/')
            || name.chars().any(char::is_control)
        {
            return Err(
                "Give each shared list a name of up to 60 characters, without a slash.".into(),
            );
        }
        if self.path.trim().is_empty()
            || self.path.len() > 4096
            || self.path.chars().any(char::is_control)
        {
            return Err(format!(
                "Choose the file or folder of the shared list {name}."
            ));
        }
        Ok(())
    }
    /// The file read: the path itself, or the session file in the folder it names.
    pub fn file(&self) -> PathBuf {
        let path = PathBuf::from(self.path.trim());
        if path.is_dir() {
            path.join(FILE_NAME)
        } else {
            path
        }
    }
}

pub fn validate_all(sources: &[Source]) -> Result<(), String> {
    if sources.len() > MOST_SOURCES {
        return Err(format!("At most {MOST_SOURCES} shared lists."));
    }
    for (i, source) in sources.iter().enumerate() {
        source.validate()?;
        if sources[..i]
            .iter()
            .any(|s| s.name.trim().eq_ignore_ascii_case(source.name.trim()))
        {
            return Err(format!(
                "Two shared lists are called {}.",
                source.name.trim()
            ));
        }
    }
    Ok(())
}

/// A short, stable mark for a list, from its name, so that its sessions' ids stay the same each
/// time it is read and never meet the person's own.
fn mark(name: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for b in name.trim().to_lowercase().bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// Whether a session id is one of a shared list's.
pub fn is_shared(id: &str) -> bool {
    id.starts_with("shared-")
}

/// A shared list's sessions, ready for the sidebar: each id marked as the list's, each under
/// "Shared/<name>", and each checked as a saved session is.
pub fn read(source: &Source) -> Result<Vec<Session>, String> {
    source.validate()?;
    read_from(source, &source.file())
}

fn read_from(source: &Source, file: &Path) -> Result<Vec<Session>, String> {
    let meta =
        std::fs::metadata(file).map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
    if meta.len() > MOST_BYTES {
        return Err(format!("{} is larger than 4 MiB.", file.display()));
    }
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
    let store = SessionStore::from_json(&text)
        .map_err(|e| format!("{} is not a LinXTerm session file: {e}", file.display()))?;
    let mark = mark(&source.name);
    let name = source.name.trim();
    let mut out = Vec::with_capacity(store.sessions.len());
    let ids = store
        .sessions
        .iter()
        .map(|s| (s.id.clone(), format!("shared-{mark}-{}", s.id)))
        .collect();
    for mut session in store.sessions {
        // Saved tunnels, a VPN, a startup macro and a shared login are each person's own to choose: a
        // shared list does not bring them, since their ids name things on the computer that saved
        // them. A gateway in the list is found there; another has to be chosen.
        session.tunnels.clear();
        session.vpn = None;
        session.settle_here(&ids, &Default::default());
        session.id = format!("shared-{mark}-{}", session.id);
        session.folder = if session.folder.trim().is_empty() {
            format!("Shared/{name}")
        } else {
            format!("Shared/{name}/{}", session.folder.trim_matches('/'))
        };
        session.validate()?;
        out.push(session);
    }
    Ok(out)
}

/// What each list gave: its name, and how many sessions or why it could not be read.
pub type Said = Vec<(String, Result<usize, String>)>;

/// Every list's sessions, and what could not be read, by list. Sessions of lists read first come
/// first; a session already in the person's own list (a copy they saved) is left out.
pub fn read_all(sources: &[Source], own: &[Session]) -> (Vec<Session>, Said) {
    let mut sessions = Vec::new();
    let mut said = Vec::new();
    for source in sources {
        match read(source) {
            Ok(found) => {
                let kept: Vec<Session> = found
                    .into_iter()
                    .filter(|s| !own.iter().any(|o| o.id == s.id))
                    .collect();
                said.push((source.name.trim().to_string(), Ok(kept.len())));
                sessions.extend(kept);
            }
            Err(e) => said.push((source.name.trim().to_string(), Err(e))),
        }
    }
    (sessions, said)
}
