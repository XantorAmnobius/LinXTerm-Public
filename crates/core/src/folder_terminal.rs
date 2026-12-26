//! Terminal settings a session folder gives the sessions in it.
//!
//! A folder may set a font size, colours, highlighting and a macro to run on connecting. Each is
//! set or left to the folder above it, and from the top to Configuration. A session follows its
//! folder for whatever it does not set itself: a font that follows Configuration, no colours of
//! its own, no highlighting of its own and no macro of its own. Kept by folder path in the
//! workspace file beside the folders' tab colours, so the session file does not change.
use crate::session_tree::{canonical, parent_of, SEPARATOR};
use crate::TerminalOptions;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MOST_FOLDERS: usize = 10_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FolderTerminal {
    /// A fixed font size in pixels; none leaves it to the folder above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight_sets: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_macro: Option<String>,
}

impl FolderTerminal {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self, macros: &[String]) -> Result<(), String> {
        if self.font_size.is_some_and(|size| !(9..=28).contains(&size)) {
            return Err("A folder's terminal font size must be between 9 and 28 pixels.".into());
        }
        if self
            .color_scheme
            .as_deref()
            .is_some_and(|s| crate::terminal_colors::scheme(s).is_none())
        {
            return Err("Choose a supported colour scheme for this folder.".into());
        }
        if self.highlight_sets.as_ref().is_some_and(|sets| {
            sets.len() > crate::highlight::MOST_SETS
                || sets.iter().any(|id| !crate::highlight::set_id(id))
                || (1..sets.len()).any(|i| sets[..i].contains(&sets[i]))
        }) {
            return Err("Choose this folder's highlighting sets from those in Settings.".into());
        }
        if self
            .startup_macro
            .as_ref()
            .is_some_and(|id| !macros.contains(id))
        {
            return Err("Choose a saved macro to run when this folder's sessions start.".into());
        }
        Ok(())
    }
}

/// Where one setting comes from: the folder that sets it, or none for Configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Sources {
    pub font_size: Option<(String, u8)>,
    pub color_scheme: Option<(String, String)>,
    pub highlight_sets: Option<(String, Vec<String>)>,
    pub startup_macro: Option<(String, String)>,
}

/// What the folders give a session in `folder`: the nearest folder's value for each setting.
pub fn sources(folders: &BTreeMap<String, FolderTerminal>, folder: &str) -> Sources {
    let mut found = Sources::default();
    let mut path = canonical(folder);
    loop {
        if let Some(own) = folders.get(&path) {
            if found.font_size.is_none() {
                found.font_size = own.font_size.map(|size| (path.clone(), size));
            }
            if found.color_scheme.is_none() {
                found.color_scheme = own.color_scheme.clone().map(|s| (path.clone(), s));
            }
            if found.highlight_sets.is_none() {
                found.highlight_sets = own.highlight_sets.clone().map(|s| (path.clone(), s));
            }
            if found.startup_macro.is_none() {
                found.startup_macro = own.startup_macro.clone().map(|s| (path.clone(), s));
            }
        }
        if path.is_empty() {
            return found;
        }
        path = parent_of(&path).to_string();
    }
}

/// A session's terminal settings once its folders are taken into account.
pub fn effective(
    folders: &BTreeMap<String, FolderTerminal>,
    folder: &str,
    own: &TerminalOptions,
) -> TerminalOptions {
    let from = sources(folders, folder);
    let mut terminal = own.clone();
    if own.inherit_font_size {
        if let Some((_, size)) = from.font_size {
            terminal.inherit_font_size = false;
            terminal.font_size = size;
        }
    }
    if own.color_scheme.is_none() {
        terminal.color_scheme = from.color_scheme.map(|(_, s)| s);
    }
    if own.highlight_sets.is_none() {
        terminal.highlight_sets = from.highlight_sets.map(|(_, s)| s);
    }
    if own.startup_macro.is_none() {
        terminal.startup_macro = from.startup_macro.map(|(_, s)| s);
    }
    terminal
}

/// The session's own settings with those the folder sets handed back to it: the font follows,
/// and its own colours, highlighting and macro go where the folder has one.
pub fn follow(own: &TerminalOptions, folder: &FolderTerminal) -> TerminalOptions {
    let mut terminal = own.clone();
    if folder.font_size.is_some() {
        terminal.inherit_font_size = true;
    }
    if folder.color_scheme.is_some() {
        terminal.color_scheme = None;
    }
    if folder.highlight_sets.is_some() {
        terminal.highlight_sets = None;
    }
    if folder.startup_macro.is_some() {
        terminal.startup_macro = None;
    }
    terminal
}

/// Moves the settings of `from` and the folders inside it to `to`, as a rename or move does.
pub fn rekey<T>(map: &mut BTreeMap<String, T>, from: &str, to: &str) {
    let from = canonical(from);
    let to = canonical(to);
    if from.is_empty() || from == to {
        return;
    }
    let moved: Vec<String> = map
        .keys()
        .filter(|key| {
            *key == &from
                || key
                    .strip_prefix(&from)
                    .is_some_and(|rest| rest.starts_with(SEPARATOR))
        })
        .cloned()
        .collect();
    for key in moved {
        if let Some(value) = map.remove(&key) {
            map.insert(format!("{to}{}", &key[from.len()..]), value);
        }
    }
}

/// Forgets the settings of `path` and the folders inside it, as removing the folder does.
pub fn forget<T>(map: &mut BTreeMap<String, T>, path: &str) {
    let path = canonical(path);
    if path.is_empty() {
        return;
    }
    map.retain(|key, _| {
        key != &path
            && !key
                .strip_prefix(&path)
                .is_some_and(|rest| rest.starts_with(SEPARATOR))
    });
}

pub fn validate(
    folders: &BTreeMap<String, FolderTerminal>,
    macros: &[String],
) -> Result<(), String> {
    if folders.len() > MOST_FOLDERS {
        return Err("Too many folders have terminal settings.".into());
    }
    for (path, settings) in folders {
        if path.is_empty() || path.len() > 4096 || canonical(path) != *path || settings.is_empty() {
            return Err(
                "A folder's terminal settings are saved under a name that is not a folder.".into(),
            );
        }
        settings.validate(macros)?;
    }
    Ok(())
}
