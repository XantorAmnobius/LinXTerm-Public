//! Folders a person keeps for file panes, per place: this computer, or a server by its kind,
//! account, host and port. Kept in `file-bookmarks.json` beside the sessions. Only paths and names
//! are kept, never anything secret.
use serde::{Deserialize, Serialize};
use std::path::Path;

const FORMAT: u32 = 1;
pub const MOST_BOOKMARKS: usize = 500;
const MOST_TEXT: usize = 4096;
const MOST_FILE: u64 = 32 * 1024 * 1024;
/// The place of this computer's own files.
pub const THIS_COMPUTER: &str = "this-computer";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub place: String,
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmarks {
    pub version: u32,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
}

/// The place of a server: its kind, account, host and port, in lower case where case does not
/// count. The account counts, because two accounts see different folders.
pub fn place(kind: &str, user: &str, host: &str, port: u16) -> String {
    format!(
        "{}://{}@{}:{port}",
        kind.to_ascii_lowercase(),
        user,
        host.to_ascii_lowercase()
    )
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MOST_TEXT)
        .collect::<String>()
        .trim()
        .to_string()
}

/// The last part of a path, for a bookmark's first name.
pub fn default_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if last.is_empty() {
        path.to_string()
    } else {
        last.to_string()
    }
}

impl Bookmarks {
    pub fn load(path: &Path) -> Self {
        crate::workspace::read_saved(path, MOST_FILE, |b: &Bookmarks| b.version == FORMAT)
            .map(|mut b| {
                b.bookmarks.retain(|m| {
                    !m.place.is_empty() && !m.path.is_empty() && !m.path.contains('\0')
                });
                b.bookmarks.truncate(MOST_BOOKMARKS);
                b
            })
            .unwrap_or(Bookmarks {
                version: FORMAT,
                bookmarks: Vec::new(),
            })
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        crate::workspace::write_text(path, &text)
            .map_err(|e| format!("Cannot keep the bookmarks: {e}"))
    }
    pub fn of(&self, place: &str) -> Vec<Bookmark> {
        self.bookmarks
            .iter()
            .filter(|b| b.place == place)
            .cloned()
            .collect()
    }
    /// Adds a folder, or renames it when it is there already.
    pub fn add(&mut self, place: &str, path: &str, name: &str) -> Result<(), String> {
        let (place, path) = (clean(place), clean(path));
        if place.is_empty() || path.is_empty() {
            return Err("Open a folder to keep it.".into());
        }
        let name = match clean(name) {
            n if n.is_empty() => default_name(&path),
            n => n,
        };
        if let Some(found) = self
            .bookmarks
            .iter_mut()
            .find(|b| b.place == place && b.path == path)
        {
            found.name = name;
            return Ok(());
        }
        if self.bookmarks.len() >= MOST_BOOKMARKS {
            return Err(format!(
                "LinXTerm keeps up to {MOST_BOOKMARKS} bookmarks. Remove one first."
            ));
        }
        self.bookmarks.push(Bookmark { place, path, name });
        Ok(())
    }
    pub fn remove(&mut self, place: &str, path: &str) -> bool {
        let before = self.bookmarks.len();
        self.bookmarks
            .retain(|b| !(b.place == place && b.path == path));
        before != self.bookmarks.len()
    }
    /// Moves a place's bookmark up or down among that place's bookmarks.
    pub fn shift(&mut self, place: &str, path: &str, up: bool) -> bool {
        let indexes: Vec<usize> = self
            .bookmarks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.place == place)
            .map(|(i, _)| i)
            .collect();
        let Some(at) = indexes.iter().position(|&i| self.bookmarks[i].path == path) else {
            return false;
        };
        let other = if up {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|&n| n < indexes.len())
        };
        match other {
            Some(o) => {
                self.bookmarks.swap(indexes[at], indexes[o]);
                true
            }
            None => false,
        }
    }
}
