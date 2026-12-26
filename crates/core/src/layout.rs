//! The last workspace: which tabs were open, in which windows and panes. No Qt dependency.
//!
//! Kept in its own file so older versions, which refuse unknown workspace fields, are not affected.
//! It holds session ids and tab titles only, and loading it never connects anything.
use crate::workspace::{read_text, write_text};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

pub const LAYOUT_VERSION: u32 = 1;
pub const MAX_LAYOUT_WINDOWS: usize = 16;
pub const MAX_LAYOUT_TABS: usize = 256;
const MAX_LAYOUT_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedLayout {
    pub version: u32,
    /// The first window is the primary window, which always exists.
    pub windows: Vec<SavedWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedWindow {
    pub layout: String,
    pub split_x: f64,
    pub split_y: f64,
    /// Only for detached windows: the primary window keeps its own placement.
    pub geometry: Option<SavedGeometry>,
    pub tabs: Vec<SavedTab>,
    /// One entry per pane: an index into `tabs`, or -1 for an empty pane.
    pub panes: Vec<i32>,
    pub focused: usize,
    /// An index into `tabs`, or -1 when none was current.
    pub active: i32,
    /// Tab groups: tabs shown as one, by their indices into `tabs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<SavedGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedGroup {
    pub name: String,
    /// Indices into the window's `tabs`, two or more.
    pub members: Vec<i32>,
    /// The member the group's tab shows: an index into `tabs`.
    pub shown: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedTab {
    /// Absent for a local shell.
    pub session_id: Option<String>,
    pub title: String,
}

fn pane_count(layout: &str) -> Option<usize> {
    match layout {
        "single" => Some(1),
        "side" | "stacked" => Some(2),
        "grid" => Some(4),
        _ => None,
    }
}

impl SavedWindow {
    fn validate(&self) -> Result<(), String> {
        let count = pane_count(&self.layout).ok_or("Unknown pane layout.")?;
        if self.panes.len() != count || self.focused >= count {
            return Err("The panes do not match their layout.".into());
        }
        for split in [self.split_x, self.split_y] {
            if !(0.15..=0.85).contains(&split) {
                return Err("A pane divider is out of range.".into());
            }
        }
        if let Some(g) = &self.geometry {
            let inside = |value: i32| (-100_000..=100_000).contains(&value);
            if !inside(g.x)
                || !inside(g.y)
                || !(1..=100_000).contains(&g.width)
                || !(1..=100_000).contains(&g.height)
            {
                return Err("A window position is out of range.".into());
            }
        }
        let valid = |index: i32| index >= -1 && index < self.tabs.len() as i32;
        let mut seen = HashSet::new();
        for pane in &self.panes {
            if !valid(*pane) || (*pane >= 0 && !seen.insert(*pane)) {
                return Err("A pane refers to the wrong tab.".into());
            }
        }
        if !valid(self.active) {
            return Err("The current tab does not exist.".into());
        }
        let mut grouped = HashSet::new();
        for group in &self.groups {
            let name = group.name.trim();
            if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
                return Err("A tab group's name is not valid.".into());
            }
            if group.members.len() < 2
                || group
                    .members
                    .iter()
                    .any(|m| *m < 0 || !valid(*m) || !grouped.insert(*m))
                || !group.members.contains(&group.shown)
            {
                return Err("A tab group refers to the wrong tabs.".into());
            }
        }
        for tab in &self.tabs {
            if tab.title.trim().is_empty()
                || tab.title.len() > 256
                || tab.title.chars().any(char::is_control)
            {
                return Err("A tab title is not valid.".into());
            }
            if let Some(id) = &tab.session_id {
                if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
                    return Err("A tab's session is not valid.".into());
                }
            }
        }
        Ok(())
    }
    /// Removes the tabs whose saved session no longer exists, keeping every index right.
    fn prune(&mut self, sessions: &HashSet<&str>) -> usize {
        let keep: Vec<bool> = self
            .tabs
            .iter()
            .map(|t| {
                t.session_id
                    .as_deref()
                    .is_none_or(|id| sessions.contains(id))
            })
            .collect();
        let moved = |index: i32| -> i32 {
            match usize::try_from(index) {
                Ok(at) if keep[at] => keep[..at].iter().filter(|k| **k).count() as i32,
                _ => -1,
            }
        };
        self.panes = self.panes.iter().map(|p| moved(*p)).collect();
        self.active = moved(self.active);
        // Groups keep the tabs that stay; a group left with one tab is no group.
        for group in &mut self.groups {
            group.members = group
                .members
                .iter()
                .map(|m| moved(*m))
                .filter(|m| *m >= 0)
                .collect();
            group.shown = moved(group.shown);
            if group.shown < 0 {
                group.shown = group.members.first().copied().unwrap_or(-1);
            }
        }
        self.groups.retain(|g| g.members.len() >= 2);
        let before = self.tabs.len();
        let mut flags = keep.iter();
        self.tabs.retain(|_| *flags.next().unwrap());
        before - self.tabs.len()
    }
}

impl SavedLayout {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != LAYOUT_VERSION {
            return Err("This saved workspace comes from another version.".into());
        }
        if self.windows.is_empty() || self.windows.len() > MAX_LAYOUT_WINDOWS {
            return Err("The saved workspace has the wrong number of windows.".into());
        }
        if self.tab_count() > MAX_LAYOUT_TABS {
            return Err("The saved workspace has too many tabs.".into());
        }
        if self.windows[0].geometry.is_some() {
            return Err("The primary window keeps its own placement.".into());
        }
        self.windows.iter().try_for_each(SavedWindow::validate)
    }
    pub fn tab_count(&self) -> usize {
        self.windows.iter().map(|w| w.tabs.len()).sum()
    }
    /// Removes tabs of deleted sessions and detached windows left without tabs. Returns the tabs removed.
    pub fn prune(&mut self, sessions: &HashSet<&str>) -> usize {
        let removed = self.windows.iter_mut().map(|w| w.prune(sessions)).sum();
        let mut first = true;
        self.windows
            .retain(|w| std::mem::take(&mut first) || !w.tabs.is_empty());
        removed
    }
    /// `None` when nothing has been saved yet.
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        if !path.exists() {
            return Ok(None);
        }
        let layout: Self =
            serde_json::from_str(&read_text(path, MAX_LAYOUT_BYTES)?).map_err(|e| e.to_string())?;
        layout.validate()?;
        Ok(Some(layout))
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        write_text(
            path,
            &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
    }
}

pub const MAX_NAMED_LAYOUTS: usize = 32;
const MAX_NAMED_BYTES: u64 = 8 * 1_048_576;

/// A workspace saved under a name, to open again when asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedLayout {
    pub name: String,
    pub layout: SavedLayout,
}

/// Layouts saved by name, kept apart from the last workspace in `layouts.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NamedLayouts {
    pub version: u32,
    pub layouts: Vec<NamedLayout>,
}

fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the layout a name.".into());
    }
    if name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err("A layout name is up to 80 characters, with no control characters.".into());
    }
    Ok(name.to_string())
}

impl NamedLayouts {
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self {
                version: LAYOUT_VERSION,
                layouts: Vec::new(),
            });
        }
        let named: Self = serde_json::from_str(&read_text(path, MAX_NAMED_BYTES)?)
            .map_err(|e| format!("The saved layouts could not be read: {e}"))?;
        if named.version != LAYOUT_VERSION {
            return Err("The saved layouts are from a newer LinXTerm.".into());
        }
        if named.layouts.len() > MAX_NAMED_LAYOUTS {
            return Err("The saved layouts exceed the workspace limit.".into());
        }
        for entry in &named.layouts {
            clean_name(&entry.name)?;
            entry.layout.validate()?;
        }
        Ok(named)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        write_text(
            path,
            &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
    }
    fn find(&self, name: &str) -> Option<usize> {
        self.layouts
            .iter()
            .position(|e| e.name.to_lowercase() == name.to_lowercase())
    }
    /// Saves under this name, replacing a layout of the same name.
    pub fn put(&mut self, name: &str, layout: SavedLayout) -> Result<(), String> {
        let name = clean_name(name)?;
        layout.validate()?;
        if layout.tab_count() == 0 {
            return Err("There are no tabs to save as a layout.".into());
        }
        match self.find(&name) {
            Some(at) => self.layouts[at] = NamedLayout { name, layout },
            None => {
                if self.layouts.len() >= MAX_NAMED_LAYOUTS {
                    return Err(format!(
                        "Delete a layout first (limit: {MAX_NAMED_LAYOUTS})."
                    ));
                }
                self.layouts.push(NamedLayout { name, layout });
            }
        }
        self.version = LAYOUT_VERSION;
        Ok(())
    }
    pub fn get(&self, name: &str) -> Result<SavedLayout, String> {
        self.find(name)
            .map(|at| self.layouts[at].layout.clone())
            .ok_or_else(|| "There is no layout by that name.".to_string())
    }
    pub fn rename(&mut self, name: &str, new_name: &str) -> Result<(), String> {
        let new_name = clean_name(new_name)?;
        let at = self.find(name).ok_or("There is no layout by that name.")?;
        if self.find(&new_name).is_some_and(|other| other != at) {
            return Err("Another layout already has that name.".into());
        }
        self.layouts[at].name = new_name;
        Ok(())
    }
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let at = self.find(name).ok_or("There is no layout by that name.")?;
        self.layouts.remove(at);
        Ok(())
    }
}
