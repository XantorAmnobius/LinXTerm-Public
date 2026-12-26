//! Nested session folders. A folder is a path such as `Work / Lab`, stored in the fields that
//! already hold folder names, so older versions read the same file and show it as one flat name.
use crate::workspace::{read_text, write_text, SessionFolder};
use crate::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

pub const SEPARATOR: &str = " / ";
pub const MOST_DEPTH: usize = 16;
/// Older versions refuse a longer folder name, so this keeps the file readable by them.
pub const MOST_PATH_CHARS: usize = 120;
const MOST_STATE_BYTES: u64 = 1_048_576;
const MOST_RECENT: usize = 32;

fn parts(path: &str) -> Vec<&str> {
    path.split(SEPARATOR)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// The form used for comparing. Tolerant, because saved files may hold anything printable.
pub fn canonical(path: &str) -> String {
    parts(path).join(SEPARATOR)
}

pub fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.into()
    } else {
        format!("{parent}{SEPARATOR}{name}")
    }
}

pub fn parent_of(path: &str) -> &str {
    path.rfind(SEPARATOR).map_or("", |at| &path[..at])
}

pub fn name_of(path: &str) -> &str {
    path.rfind(SEPARATOR)
        .map_or(path, |at| &path[at + SEPARATOR.len()..])
}

fn is_under(path: &str, ancestor: &str) -> bool {
    path.strip_prefix(ancestor)
        .is_some_and(|rest| rest.starts_with(SEPARATOR))
}

/// What a person typed. Empty means no folder.
pub fn normalize(value: &str) -> Result<String, String> {
    let segments: Vec<&str> = value.split(SEPARATOR).map(str::trim).collect();
    if segments.len() == 1 && segments[0].is_empty() {
        return Ok(String::new());
    }
    if segments.iter().any(|part| part.is_empty()) {
        return Err("A folder path cannot have an empty level.".into());
    }
    if segments.len() > MOST_DEPTH {
        return Err(format!("Folders can nest up to {MOST_DEPTH} levels."));
    }
    let path = segments.join(SEPARATOR);
    check_length(&path)?;
    if path.chars().any(char::is_control) {
        return Err("A folder path cannot contain control characters.".into());
    }
    Ok(path)
}

fn check_length(path: &str) -> Result<(), String> {
    if path.chars().count() > MOST_PATH_CHARS {
        return Err(format!(
            "A folder path can have up to {MOST_PATH_CHARS} characters, including its parents."
        ));
    }
    Ok(())
}

/// Every folder, including parents that exist only because something is inside them.
pub fn all_folders(sessions: &[Session], folders: &[SessionFolder]) -> Vec<String> {
    let mut found = BTreeSet::new();
    let named = sessions
        .iter()
        .map(|session| session.folder.as_str())
        .chain(folders.iter().map(|folder| folder.name.as_str()));
    for path in named {
        let segments = parts(path);
        for end in 1..=segments.len() {
            found.insert(segments[..end].join(SEPARATOR));
        }
    }
    let mut list: Vec<String> = found.into_iter().collect();
    list.sort_by_key(|path| sort_key(path));
    list
}

fn sort_key(path: &str) -> Vec<Vec<Piece>> {
    parts(path).iter().map(|part| natural_key(part)).collect()
}

/// One run of a name for ordering: letters compared without regard to case, numbers by value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    /// Digits without their leading zeros, ordered by count and then as written, so any length works.
    Number(usize, String),
    Text(String),
}

/// A name as people order it: "server2" before "server10", "Web" beside "web".
pub fn natural_key(name: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(&c) = chars.peek() {
        let digit = c.is_ascii_digit();
        let mut run = String::new();
        while let Some(&next) = chars.peek() {
            if next.is_ascii_digit() != digit {
                break;
            }
            run.push(next);
            chars.next();
        }
        pieces.push(if digit {
            let value = run.trim_start_matches('0').to_string();
            Piece::Number(value.len(), value)
        } else {
            Piece::Text(run.to_lowercase())
        });
    }
    pieces
}

/// What sessions are put in order by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Host,
}

/// Puts the sessions of a folder, with those in its subfolders, or of every folder when `folder` is
/// empty, in order by name or host, ascending or descending. Each folder's sessions keep their own
/// folder; only their order changes, which a person may change again by dragging. Ties keep the
/// order they had. Answers how many sessions were put in order.
pub fn sort_sessions(
    sessions: &mut [Session],
    folder: &str,
    by: SortBy,
    descending: bool,
) -> usize {
    let folder = canonical(folder);
    let slots: Vec<usize> = sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let path = canonical(&s.folder);
            folder.is_empty() || path == folder || is_under(&path, &folder)
        })
        .map(|(i, _)| i)
        .collect();
    let mut chosen: Vec<Session> = slots.iter().map(|&i| sessions[i].clone()).collect();
    let key = |s: &Session| {
        let (first, second) = match by {
            SortBy::Name => (&s.name, &s.host),
            SortBy::Host => (&s.host, &s.name),
        };
        (natural_key(first), natural_key(second))
    };
    chosen.sort_by(|a, b| {
        let order = key(a).cmp(&key(b));
        if descending {
            order.reverse()
        } else {
            order
        }
    });
    for (&slot, session) in slots.iter().zip(chosen) {
        sessions[slot] = session;
    }
    slots.len()
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Row<'a> {
    Folder {
        #[serde(rename = "folderHeader")]
        folder_header: bool,
        id: String,
        name: String,
        folder: String,
        depth: usize,
        sessions: usize,
    },
    Session {
        #[serde(flatten)]
        session: &'a Session,
        depth: usize,
    },
}

fn matches(session: &Session, query: &str) -> bool {
    format!("{} {} {}", session.name, session.host, session.folder)
        .to_lowercase()
        .contains(query)
}

/// The sidebar, top to bottom. While searching, folders open to show what matched.
pub fn rows<'a>(
    sessions: &'a [Session],
    folders: &[SessionFolder],
    collapsed: &[String],
    query: &str,
) -> Vec<Row<'a>> {
    let query = query.trim().to_lowercase();
    let searching = !query.is_empty();
    let every = all_folders(sessions, folders);
    let mut shown: BTreeSet<&str> = BTreeSet::new();
    if searching {
        let mut include = |path: &str| {
            for candidate in &every {
                if candidate == path || is_under(path, candidate) {
                    shown.insert(candidate.as_str());
                }
            }
        };
        for path in &every {
            if path.to_lowercase().contains(&query) {
                include(path);
            }
        }
        for session in sessions.iter().filter(|s| matches(s, &query)) {
            include(&canonical(&session.folder));
        }
    } else {
        shown.extend(every.iter().map(String::as_str));
    }
    let mut output = Vec::new();
    add_level(
        "",
        sessions,
        &every,
        &shown,
        collapsed,
        &query,
        searching,
        &mut output,
    );
    output
}

#[allow(clippy::too_many_arguments)]
fn add_level<'a>(
    parent: &str,
    sessions: &'a [Session],
    every: &[String],
    shown: &BTreeSet<&str>,
    collapsed: &[String],
    query: &str,
    searching: bool,
    output: &mut Vec<Row<'a>>,
) {
    let depth = if parent.is_empty() {
        0
    } else {
        parts(parent).len()
    };
    for path in every
        .iter()
        .filter(|path| parent_of(path) == parent && shown.contains(path.as_str()))
    {
        output.push(Row::Folder {
            folder_header: true,
            id: format!("folder-{path}"),
            name: name_of(path).into(),
            folder: path.clone(),
            depth,
            sessions: sessions_under(sessions, path).len(),
        });
        if searching || !collapsed.contains(path) {
            add_level(
                path, sessions, every, shown, collapsed, query, searching, output,
            );
        }
    }
    for session in sessions
        .iter()
        .filter(|s| canonical(&s.folder) == parent && (!searching || matches(s, query)))
    {
        output.push(Row::Session { session, depth });
    }
}

/// Session ids in a folder and everything below it, in the sidebar's order.
pub fn sessions_under(sessions: &[Session], path: &str) -> Vec<String> {
    sessions
        .iter()
        .filter(|session| {
            let folder = canonical(&session.folder);
            folder == path || is_under(&folder, path)
        })
        .map(|session| session.id.clone())
        .collect()
}

/// Applies one change of place to every session and folder style it touches.
fn relocate(
    sessions: &mut [Session],
    folders: &mut Vec<SessionFolder>,
    map: impl Fn(&str) -> Option<String>,
) -> Result<(), String> {
    for path in sessions
        .iter()
        .map(|session| canonical(&session.folder))
        .chain(folders.iter().map(|folder| canonical(&folder.name)))
    {
        if let Some(mapped) = map(&path) {
            check_length(&mapped)?;
            if parts(&mapped).len() > MOST_DEPTH {
                return Err(format!("Folders can nest up to {MOST_DEPTH} levels."));
            }
        }
    }
    for session in sessions.iter_mut() {
        if let Some(mapped) = map(&canonical(&session.folder)) {
            session.folder = mapped;
        }
    }
    let mut kept: Vec<SessionFolder> = Vec::with_capacity(folders.len());
    for mut folder in folders.drain(..) {
        if let Some(mapped) = map(&canonical(&folder.name)) {
            folder.name = mapped;
        }
        // Two folders can become one when a level is removed. The first style stays.
        if !folder.name.is_empty() && !kept.iter().any(|other| other.name == folder.name) {
            kept.push(folder);
        }
    }
    *folders = kept;
    Ok(())
}

/// A new name or place for a folder and everything in it.
pub fn rename_folder(
    sessions: &mut [Session],
    folders: &mut Vec<SessionFolder>,
    from: &str,
    to: &str,
) -> Result<(), String> {
    let from = canonical(from);
    let to = normalize(to)?;
    if to.is_empty() {
        return Err("Folder name must contain 1–120 printable characters.".into());
    }
    if from == to {
        return Ok(());
    }
    if is_under(&to, &from) {
        return Err("A folder cannot move into itself.".into());
    }
    let every = all_folders(sessions, folders);
    if !every.contains(&from) {
        return Err("Choose an existing session folder.".into());
    }
    if every.contains(&to) {
        return Err("A session folder with this name already exists.".into());
    }
    relocate(sessions, folders, |path| {
        if path == from {
            Some(to.clone())
        } else if is_under(path, &from) {
            Some(format!("{to}{}", &path[from.len()..]))
        } else {
            None
        }
    })
}

/// Moves a folder under a new parent, keeping its name. An empty parent means the top level.
pub fn move_folder(
    sessions: &mut [Session],
    folders: &mut Vec<SessionFolder>,
    from: &str,
    parent: &str,
) -> Result<(), String> {
    let from = canonical(from);
    let parent = canonical(parent);
    if parent == from {
        return Err("A folder cannot move into itself.".into());
    }
    rename_folder(sessions, folders, &from, &join(&parent, name_of(&from)))
}

/// Removes one level: what was inside moves up to the parent, so no session is lost.
pub fn remove_folder(
    sessions: &mut [Session],
    folders: &mut Vec<SessionFolder>,
    path: &str,
) -> Result<(), String> {
    let path = canonical(path);
    if path.is_empty() {
        return Err("Choose a session folder.".into());
    }
    let parent = parent_of(&path).to_string();
    folders.retain(|folder| canonical(&folder.name) != path);
    relocate(sessions, folders, |candidate| {
        if candidate == path {
            Some(parent.clone())
        } else if is_under(candidate, &path) {
            Some(join(&parent, &candidate[path.len() + SEPARATOR.len()..]))
        } else {
            None
        }
    })
}

/// Puts a session in a folder, before another session or else at the end of that folder.
pub fn place_session(
    sessions: &mut Vec<Session>,
    folders: &[SessionFolder],
    id: &str,
    folder: &str,
    before: Option<&str>,
) -> Result<(), String> {
    let folder = canonical(folder);
    if !folder.is_empty() && !all_folders(sessions, folders).contains(&folder) {
        return Err("Choose an existing session folder.".into());
    }
    if before == Some(id) {
        return Ok(());
    }
    let at = sessions
        .iter()
        .position(|session| session.id == id)
        .ok_or("Choose a saved session.")?;
    let mut session = sessions.remove(at);
    session.folder = folder.clone();
    let target = match before {
        Some(other) => sessions.iter().position(|s| s.id == other),
        None => None,
    };
    let at = target.unwrap_or_else(|| {
        sessions
            .iter()
            .rposition(|s| canonical(&s.folder) == folder)
            .map_or(sessions.len(), |last| last + 1)
    });
    sessions.insert(at, session);
    Ok(())
}

/// Which folders are closed and what was opened last. In its own file, since older versions
/// refuse unknown workspace fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TreeState {
    pub collapsed: Vec<String>,
    /// Session ids, most recent first.
    pub recent: Vec<String>,
}

impl TreeState {
    /// A damaged or missing file only means folders start open.
    pub fn load(path: &Path) -> Self {
        read_text(path, MOST_STATE_BYTES)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_text(path, &text)
    }
    pub fn opened(&mut self, id: &str) {
        self.recent.retain(|other| other != id);
        self.recent.insert(0, id.into());
        self.recent.truncate(MOST_RECENT);
    }
}
