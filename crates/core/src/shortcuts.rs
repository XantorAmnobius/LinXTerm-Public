//! Keyboard shortcuts a person chooses: locking LinXTerm, and switching between
//! workspaces. They are kept with the workspace list, so every workspace's window uses the same ones.
use serde::{Deserialize, Serialize};

pub const LOCK_DEFAULT: &str = "Ctrl+Shift+L";
pub const NEXT_WORKSPACE_DEFAULT: &str = "Ctrl+Alt+PgDown";
pub const PREVIOUS_WORKSPACE_DEFAULT: &str = "Ctrl+Alt+PgUp";

/// Taken by LinXTerm itself, so a person cannot give them to something else.
const TAKEN: [&str; 16] = [
    "Ctrl+Shift+P",
    "Ctrl+Shift+PgUp",
    "Ctrl+Shift+PgDown",
    "Alt+Shift+Left",
    "Alt+Shift+Right",
    "Ctrl+Space",
    "Ctrl+Shift+C",
    "Ctrl+Shift+V",
    "Ctrl+Shift+T",
    "Ctrl+Shift+N",
    "Ctrl+Shift+W",
    "Ctrl+Shift+F",
    "F3",
    "F11",
    "Ctrl+S",
    "Ctrl+Alt+Del",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shortcuts {
    /// Locks LinXTerm, as Windows+L locks the computer; empty for none.
    pub lock: String,
    /// Brings the next open workspace's window to the front; empty for none.
    pub next_workspace: String,
    /// The same, backwards through the list.
    pub previous_workspace: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            lock: LOCK_DEFAULT.into(),
            next_workspace: NEXT_WORKSPACE_DEFAULT.into(),
            previous_workspace: PREVIOUS_WORKSPACE_DEFAULT.into(),
        }
    }
}

impl Shortcuts {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// The same shortcuts, each written as LinXTerm writes them, or why one cannot be used.
    pub fn normalized(&self) -> Result<Self, String> {
        Ok(Self {
            lock: normalize(&self.lock)?,
            next_workspace: normalize(&self.next_workspace)?,
            previous_workspace: normalize(&self.previous_workspace)?,
        })
    }
    pub fn all(&self) -> [(&'static str, &str); 3] {
        [
            ("Lock LinXTerm", self.lock.as_str()),
            ("Next workspace", self.next_workspace.as_str()),
            ("Previous workspace", self.previous_workspace.as_str()),
        ]
    }
}

fn key_name(key: &str) -> Option<String> {
    let lower = key.to_ascii_lowercase();
    if key.chars().count() == 1 {
        let c = key.chars().next()?.to_ascii_uppercase();
        return (c.is_ascii_uppercase() || c.is_ascii_digit()).then(|| c.to_string());
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    Some(
        match lower.as_str() {
            "pgup" | "pageup" => "PgUp",
            "pgdown" | "pagedown" | "pgdn" => "PgDown",
            "home" => "Home",
            "end" => "End",
            "ins" | "insert" => "Ins",
            "del" | "delete" => "Del",
            "left" => "Left",
            "right" => "Right",
            "up" => "Up",
            "down" => "Down",
            "space" => "Space",
            _ => return None,
        }
        .to_string(),
    )
}

/// A shortcut as LinXTerm writes it, such as `Ctrl+Alt+PgDown`: modifiers in the order Ctrl, Alt,
/// Shift, Meta, then one key. Empty stays empty (no shortcut). Each needs Ctrl, Alt or Meta, or is a
/// function key, so that it never takes a character from typing.
pub fn normalize(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let bad = || format!("{text} is not a shortcut LinXTerm can use, such as Ctrl+Alt+PgDown.");
    let parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let (key, modifiers) = parts.split_last().ok_or_else(bad)?;
    let key = key_name(key).ok_or_else(bad)?;
    let mut held = [false; 4];
    for m in modifiers {
        let at = match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => 0,
            "alt" => 1,
            "shift" => 2,
            "meta" | "win" | "super" => 3,
            _ => return Err(bad()),
        };
        if held[at] {
            return Err(bad());
        }
        held[at] = true;
    }
    let function_key = key.starts_with('F') && key.len() > 1;
    if !(held[0] || held[1] || held[3] || function_key) {
        return Err(format!(
            "{text} would take a key from typing: add Ctrl, Alt or Meta."
        ));
    }
    let mut out: Vec<&str> = ["Ctrl", "Alt", "Shift", "Meta"]
        .iter()
        .zip(held)
        .filter_map(|(name, on)| on.then_some(*name))
        .collect();
    out.push(&key);
    let joined = out.join("+");
    if TAKEN.contains(&joined.as_str()) {
        return Err(format!("{joined} is LinXTerm's own shortcut already."));
    }
    if (1..=12).any(|n| joined == format!("Ctrl+Shift+F{n}")) {
        return Err(format!("{joined} is kept for terminal macros."));
    }
    Ok(joined)
}

/// Each named shortcut as LinXTerm writes it, and none used twice.
pub fn check_unique<'a>(named: impl IntoIterator<Item = (String, &'a str)>) -> Result<(), String> {
    let mut seen: Vec<(String, String)> = Vec::new();
    for (name, text) in named {
        let written = normalize(text)?;
        if written != text {
            return Err(format!(
                "{name}'s shortcut is not written as LinXTerm writes it."
            ));
        }
        if written.is_empty() {
            continue;
        }
        if let Some((other, _)) = seen.iter().find(|(_, s)| *s == written) {
            return Err(format!("{written} is already the shortcut for {other}."));
        }
        seen.push((name, written));
    }
    Ok(())
}
