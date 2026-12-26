//! Workspaces: Work, Home, DEV, TEST and the like, each with its own saved
//! sessions, folders, open tabs, layout, settings and sign-in. Each runs as a LinXTerm of its own
//! in a data folder of its own, so that one can be locked, or closed, while another goes on.
//!
//! The default workspace is LinXTerm's data folder as it always was, so nothing moves. Others are
//! in `workspaces/<id>` beside it, and `workspaces.json` there names them all. Sessions copied or
//! moved to another workspace wait in its `incoming` folder until it takes them, at once if it is
//! open, or when it next opens.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "workspaces.json";
pub const FORMAT: &str = "linxterm-workspaces";
pub const DEFAULT: &str = "default";
pub const MOST: usize = 32;
pub const INCOMING: &str = "incoming";
/// Held open by a running LinXTerm in its data folder, so that a workspace is opened once.
pub const OPEN_MARK: &str = ".workspace-open";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// As #rrggbb, shown beside its name so that a window tells at once which it is.
    pub colour: String,
    /// A shortcut that brings this workspace's window to the front, opening it if need be
    ///; empty for none. Saved only when set, so older versions read the file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hotkey: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    format: String,
    pub workspaces: Vec<Workspace>,
    /// The lock and workspace-switching shortcuts, the same in every workspace.
    #[serde(
        default,
        skip_serializing_if = "crate::shortcuts::Shortcuts::is_default"
    )]
    pub shortcuts: crate::shortcuts::Shortcuts,
}

/// Colours offered in turn to new workspaces.
const COLOURS: [&str; 8] = [
    "#4f8fd6", "#3fa66b", "#d08a2c", "#a865c9", "#d05a5a", "#2aa7a7", "#8f9b3a", "#c25d97",
];

fn colour_ok(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn name_ok(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Name the workspace in 1 to 40 characters.".into());
    }
    Ok(name.to_string())
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            workspaces: vec![Workspace {
                id: DEFAULT.into(),
                name: "Default".into(),
                colour: COLOURS[0].into(),
                hotkey: String::new(),
            }],
            shortcuts: Default::default(),
        }
    }
}

impl Registry {
    pub fn load(base: &Path) -> Result<Self, String> {
        let path = base.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("The workspaces could not be read: {e}")),
        };
        let mut registry: Self = serde_json::from_str(&text)
            .map_err(|_| "The workspaces file is damaged.".to_string())?;
        if registry.format != FORMAT {
            return Err("The workspaces file is not LinXTerm's.".into());
        }
        if !registry.workspaces.iter().any(|w| w.id == DEFAULT) {
            registry
                .workspaces
                .insert(0, Self::default().workspaces.remove(0));
        }
        registry.validate()?;
        Ok(registry)
    }
    pub fn save(&self, base: &Path) -> Result<(), String> {
        self.validate()?;
        crate::create_private_folder(base).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&base.join(FILE), &text)
    }
    fn validate(&self) -> Result<(), String> {
        if self.workspaces.is_empty() || self.workspaces.len() > MOST {
            return Err(format!("Keep 1 to {MOST} workspaces."));
        }
        for (i, w) in self.workspaces.iter().enumerate() {
            if !id_ok(&w.id) || !colour_ok(&w.colour) {
                return Err("A workspace is not as LinXTerm writes them.".into());
            }
            name_ok(&w.name)?;
            if self.workspaces[..i]
                .iter()
                .any(|o| o.id == w.id || o.name.to_lowercase() == w.name.to_lowercase())
            {
                return Err(format!("There is already a workspace named {}.", w.name));
            }
        }
        let named = self
            .shortcuts
            .all()
            .into_iter()
            .map(|(name, s)| (name.to_string(), s))
            .chain(
                self.workspaces
                    .iter()
                    .map(|w| (format!("the workspace {}", w.name), w.hotkey.as_str())),
            );
        crate::shortcuts::check_unique(named)
    }
    /// The lock and switching shortcuts, written as LinXTerm writes them, each used once.
    pub fn set_shortcuts(
        &mut self,
        base: &Path,
        shortcuts: &crate::shortcuts::Shortcuts,
    ) -> Result<(), String> {
        let before = self.clone();
        self.shortcuts = shortcuts.normalized()?;
        if let Err(e) = self.validate() {
            *self = before;
            return Err(e);
        }
        self.save(base)
    }
    /// The shortcut that brings one workspace to the front; empty for none.
    pub fn set_hotkey(&mut self, base: &Path, id: &str, hotkey: &str) -> Result<(), String> {
        let hotkey = crate::shortcuts::normalize(hotkey)?;
        let before = self.clone();
        self.workspaces
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("There is no such workspace.")?
            .hotkey = hotkey;
        if let Err(e) = self.validate() {
            *self = before;
            return Err(e);
        }
        self.save(base)
    }
    pub fn get(&self, id: &str) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }
    /// A new workspace, its folder made, starting with the settings of the one it is made from
    /// but none of its sessions.
    pub fn create(&mut self, base: &Path, name: &str, from: &Path) -> Result<Workspace, String> {
        let name = name_ok(name)?;
        let mut stem: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(24)
            .collect();
        if stem.is_empty() || stem == DEFAULT {
            stem = "workspace".into();
        }
        let id = (1..)
            .map(|n| {
                if n == 1 {
                    stem.clone()
                } else {
                    format!("{stem}-{n}")
                }
            })
            .find(|id| self.get(id).is_none() && !folder(base, id).exists())
            .unwrap();
        let workspace = Workspace {
            id,
            name,
            colour: COLOURS[self.workspaces.len() % COLOURS.len()].into(),
            hotkey: String::new(),
        };
        self.workspaces.push(workspace.clone());
        self.validate().inspect_err(|_| {
            self.workspaces.pop();
        })?;
        let dir = folder(base, &workspace.id);
        crate::create_private_folder(&dir).map_err(|e| e.to_string())?;
        // The look and behaviour carry over; sessions, folders and layouts do not.
        if let Ok(old) = crate::workspace::WorkspaceStore::load(&from.join("workspace.json")) {
            let fresh = crate::workspace::WorkspaceStore {
                preferences: old.preferences,
                ..Default::default()
            };
            fresh.save(&dir.join("workspace.json"))?;
        }
        self.save(base)?;
        Ok(workspace)
    }
    pub fn rename(
        &mut self,
        base: &Path,
        id: &str,
        name: &str,
        colour: Option<&str>,
    ) -> Result<(), String> {
        let name = name_ok(name)?;
        if colour.is_some_and(|c| !colour_ok(c)) {
            return Err("Choose a colour as #rrggbb.".into());
        }
        let before = self.clone();
        let w = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("There is no such workspace.")?;
        w.name = name;
        if let Some(c) = colour {
            w.colour = c.into();
        }
        if let Err(e) = self.validate() {
            *self = before;
            return Err(e);
        }
        self.save(base)
    }
    /// Takes a workspace out of the list. Its folder is kept, renamed, so that nothing in it is
    /// lost; the default workspace stays.
    pub fn remove(&mut self, base: &Path, id: &str, now: u64) -> Result<PathBuf, String> {
        if id == DEFAULT {
            return Err("The default workspace stays.".into());
        }
        if is_open(&folder(base, id)) {
            return Err("Close that workspace's window first.".into());
        }
        let at = self
            .workspaces
            .iter()
            .position(|w| w.id == id)
            .ok_or("There is no such workspace.")?;
        let from = folder(base, id);
        let kept = base.join("workspaces").join(format!(".removed-{id}-{now}"));
        if from.exists() {
            std::fs::rename(&from, &kept).map_err(|e| e.to_string())?;
        }
        self.workspaces.remove(at);
        self.save(base)?;
        Ok(kept)
    }
}

/// Ids are LinXTerm's own: lowercase letters, digits and hyphens.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// A workspace's data folder: the default one is LinXTerm's data folder itself.
pub fn folder(base: &Path, id: &str) -> PathBuf {
    if id == DEFAULT {
        base.to_path_buf()
    } else {
        base.join("workspaces").join(id)
    }
}

/// Whether a LinXTerm holds this data folder open now.
pub fn is_open(dir: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(OPEN_MARK))
    else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(_) => true,
    }
}

/// Held for as long as this LinXTerm runs in a data folder: what `is_open` sees.
pub struct OpenMark(#[allow(dead_code)] std::fs::File);

pub fn hold_open(dir: &Path) -> Option<OpenMark> {
    crate::create_private_folder(dir).ok()?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(OPEN_MARK))
        .ok()?;
    file.try_lock().ok()?;
    Some(OpenMark(file))
}

// Switching in the same window. The workspace being left asks the one being
// switched to, through files in its `incoming` folder, to take over its window: where it is, how
// big, and a picture of it to slide away from. The one switched to answers when it shows, and the
// one left then hides, keeping its tabs and connections, until it is switched to again or the
// workspace it is hidden for closes.

/// Asks a workspace to show itself in the window of the one being left.
pub const SWITCH: &str = ".switch";
/// The answer: the workspace switched to shows now, so the one left can hide.
pub const SWITCHED: &str = ".switched";
/// Asks a hidden workspace to close, because the one it is hidden for closes.
pub const CLOSE: &str = ".close";
/// Whether a running workspace is hidden, for which workspace, and how many tabs it keeps.
pub const PRESENCE: &str = "presence.json";

/// A request to show in the window of the workspace being left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchRequest {
    /// The workspace being left.
    pub from: String,
    /// 1 going forward (the new one comes in from the right), -1 going back.
    pub direction: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// "maximized", "fullscreen" or "windowed".
    pub mode: String,
    /// The picture of the window being left, a file in the incoming folder; empty for none.
    #[serde(default)]
    pub picture: String,
    /// Matches the answer to the request.
    pub nonce: String,
}

impl SwitchRequest {
    pub fn validate(&self) -> Result<(), String> {
        let nonce_ok = !self.nonce.is_empty()
            && self.nonce.len() <= 40
            && self
                .nonce
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !id_ok(&self.from) || !nonce_ok {
            return Err("The switch request is not as LinXTerm writes them.".into());
        }
        if self.direction != 1 && self.direction != -1 {
            return Err("A switch goes forward or back.".into());
        }
        if !(100..=20000).contains(&self.width)
            || !(100..=20000).contains(&self.height)
            || self.x.abs() > 100_000
            || self.y.abs() > 100_000
        {
            return Err("The window's place is out of bounds.".into());
        }
        if !["maximized", "fullscreen", "windowed"].contains(&self.mode.as_str()) {
            return Err("The window's state is not known.".into());
        }
        // Only a picture LinXTerm names, in the incoming folder itself.
        if !self.picture.is_empty() && self.picture != picture_name(&self.nonce) {
            return Err("The picture is not where LinXTerm puts it.".into());
        }
        Ok(())
    }
}

/// The name of the picture sent with a switch request, in the incoming folder.
pub fn picture_name(nonce: &str) -> String {
    format!(".switch-{nonce}.png")
}

fn incoming(dir: &Path) -> PathBuf {
    dir.join(INCOMING)
}

/// Leaves a switch request in a workspace's incoming folder (`dir` is its data folder).
pub fn send_switch(dir: &Path, request: &SwitchRequest) -> Result<(), String> {
    request.validate()?;
    let inbox = incoming(dir);
    crate::create_private_folder(&inbox).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(request).map_err(|e| e.to_string())?;
    crate::workspace::write_text(&inbox.join(SWITCH), &text)
}

/// Takes the switch request waiting in a workspace's incoming folder, if any. One that cannot be
/// read is removed, with its picture, and reported as an error.
pub fn take_switch(dir: &Path) -> Result<Option<SwitchRequest>, String> {
    let path = incoming(dir).join(SWITCH);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("The switch request could not be read: {e}")),
    };
    let _ = std::fs::remove_file(&path);
    let request: SwitchRequest =
        serde_json::from_str(&text).map_err(|_| "The switch request is damaged.".to_string())?;
    if let Err(e) = request.validate() {
        if request.picture == picture_name(&request.nonce) {
            let _ = std::fs::remove_file(incoming(dir).join(&request.picture));
        }
        return Err(e);
    }
    Ok(Some(request))
}

/// Tells the workspace that was left (`dir`, its data folder) that the switch is done.
pub fn send_switched(dir: &Path, nonce: &str) -> Result<(), String> {
    let inbox = incoming(dir);
    crate::create_private_folder(&inbox).map_err(|e| e.to_string())?;
    crate::workspace::write_text(&inbox.join(SWITCHED), nonce)
}

/// Whether the answer to the switch request with this nonce has come; taken if so. An answer to
/// another request is left alone.
pub fn take_switched(dir: &Path, nonce: &str) -> bool {
    let path = incoming(dir).join(SWITCHED);
    match std::fs::read_to_string(&path) {
        Ok(text) if text.trim() == nonce => std::fs::remove_file(&path).is_ok(),
        _ => false,
    }
}

/// Asks a hidden workspace to close.
pub fn send_close(dir: &Path) -> Result<(), String> {
    let inbox = incoming(dir);
    crate::create_private_folder(&inbox).map_err(|e| e.to_string())?;
    std::fs::write(inbox.join(CLOSE), b"").map_err(|e| e.to_string())
}

/// Whether this workspace was asked to close; taken if so.
pub fn take_close(dir: &Path) -> bool {
    let path = incoming(dir).join(CLOSE);
    path.exists() && std::fs::remove_file(&path).is_ok()
}

/// A running workspace's state, in its data folder, for the others to read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presence {
    pub hidden: bool,
    /// The workspace showing in the window this one was switched away from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hidden_for: String,
    pub tabs: u32,
    pub pid: u32,
}

impl Presence {
    /// What the workspace with this data folder last said; as shown when it said nothing, or what
    /// it said cannot be read.
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(PRESENCE))
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|p| p.hidden_for.is_empty() || id_ok(&p.hidden_for))
            .unwrap_or_default()
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        if !self.hidden_for.is_empty() && !id_ok(&self.hidden_for) {
            return Err("There is no such workspace.".into());
        }
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&dir.join(PRESENCE), &text)
    }
    pub fn clear(dir: &Path) {
        let _ = std::fs::remove_file(dir.join(PRESENCE));
    }
}

/// The open workspaces hidden for `id`, each with its presence.
pub fn hidden_for(base: &Path, registry: &Registry, id: &str) -> Vec<(Workspace, Presence)> {
    registry
        .workspaces
        .iter()
        .filter(|w| w.id != id)
        .filter_map(|w| {
            let dir = folder(base, &w.id);
            let presence = Presence::load(&dir);
            (presence.hidden && presence.hidden_for == id && is_open(&dir))
                .then(|| (w.clone(), presence))
        })
        .collect()
}

/// Hands the workspaces hidden for `from` over to `to`, so that they close with it.
pub fn hand_over(base: &Path, registry: &Registry, from: &str, to: &str) {
    for (w, mut presence) in hidden_for(base, registry, from) {
        if w.id == to {
            continue;
        }
        presence.hidden_for = to.into();
        let _ = presence.save(&folder(base, &w.id));
    }
}

/// Whether a workspace can be switched to in this window: closed, or open but hidden. One shown
/// in a window of its own stays there.
pub fn switchable(base: &Path, id: &str) -> bool {
    let dir = folder(base, id);
    !is_open(&dir) || Presence::load(&dir).hidden
}
