use super::*;
use linxterm_core::vnc::{Input, VncConnection};
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock, Mutex};

pub(super) struct VncTab {
    _log: std::sync::mpsc::SyncSender<Vec<u8>>,
    actual_size: bool,
    /// What agents were shown of this desktop, and where they point.
    agent: linxterm_core::vnc::AgentView,
    /// Files of an X desktop LinXTerm runs for this tab, removed when the tab goes.
    _files: OwnFiles,
}

/// What a tab's own X desktop leaves: its display, and its files (the password file first).
#[derive(Default)]
pub(super) struct OwnFiles(Option<u32>, Vec<PathBuf>);
impl Drop for OwnFiles {
    fn drop(&mut self) {
        if let (Some(display), Some(marker)) = (self.0, self.1.first()) {
            linxterm_core::x11::stop_in_tab(display, marker);
        }
        for file in &self.1 {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// By tab, so that the image provider can reach a picture without going through the window's owner.
static CONNECTIONS: LazyLock<Mutex<BTreeMap<String, Arc<VncConnection>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// Whether an X desktop of LinXTerm's own is drawn: connected, with its first picture here.
pub(super) fn drawn(key: &str) -> bool {
    connection(key).is_some_and(|c| {
        let snapshot = c.snapshot();
        snapshot.phase == "connected" && snapshot.frame_serial > 0
    })
}

/// Asks an X desktop of LinXTerm's own for another size. False until it is connected.
pub(super) fn resize(key: &str, width: u16, height: u16) -> bool {
    connection(key).is_some_and(|c| {
        c.snapshot().phase == "connected" && c.send(Input::Size(width, height)).is_ok()
    })
}

/// Presses and releases keys on a VNC tab's desktop, for a macro.
pub(super) fn send_keys(id: &str, keys: &[(u32, bool)]) -> Result<(), String> {
    let connection = connection(id).ok_or("Macro stopped because its VNC tab was disconnected.")?;
    for (keysym, down) in keys {
        connection.send(Input::Key(*keysym, *down))?;
    }
    Ok(())
}

pub(super) fn is_connected(id: &str) -> bool {
    connection(id).is_some()
}

pub(super) fn snapshot_of(id: &str) -> Option<linxterm_core::vnc::Snapshot> {
    connection(id).map(|connection| connection.snapshot())
}

fn connection(id: &str) -> Option<Arc<VncConnection>> {
    CONNECTIONS.lock().ok()?.get(id).cloned()
}

fn tab(id: *const std::os::raw::c_char, length: usize) -> Option<Arc<VncConnection>> {
    if id.is_null() {
        return None;
    }
    // Safety: the caller passes a pointer and length it owns for this call.
    let bytes = unsafe { std::slice::from_raw_parts(id.cast::<u8>(), length) };
    connection(std::str::from_utf8(bytes).ok()?)
}

#[unsafe(no_mangle)]
pub extern "C" fn linxterm_vnc_frame_size(
    id: *const std::os::raw::c_char,
    length: usize,
    width: *mut i32,
    height: *mut i32,
) -> i32 {
    let Some(connection) = tab(id, length) else {
        return 0;
    };
    let Some((w, h)) = connection.with_frame(|frame| (frame.width, frame.height)) else {
        return 0;
    };
    // Safety: the caller passes two valid places for these.
    unsafe {
        *width = i32::from(w);
        *height = i32::from(h);
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn linxterm_vnc_frame_copy(
    id: *const std::os::raw::c_char,
    length: usize,
    out: *mut u8,
    capacity: usize,
    width: i32,
    height: i32,
) -> i32 {
    let Some(connection) = tab(id, length) else {
        return 0;
    };
    connection
        .with_frame(|frame| {
            // The desktop can change size between asking and copying.
            if i32::from(frame.width) != width
                || i32::from(frame.height) != height
                || frame.pixels.len() != capacity
            {
                return 0;
            }
            // Safety: the caller's buffer holds `capacity` bytes, checked equal to the picture's.
            let target = unsafe {
                std::ptr::copy_nonoverlapping(frame.pixels.as_ptr(), out, capacity);
                std::slice::from_raw_parts_mut(out, capacity)
            };
            // The fourth byte is unused on the wire and usually zero, but Qt's format wants it set:
            // a graphics card draws a pixel with zero there as fully transparent.
            for opaque in target.iter_mut().skip(3).step_by(4) {
                *opaque = 255;
            }
            1
        })
        .unwrap_or(0)
}

impl qobject::SessionManager {
    pub(super) fn start_vnc(
        self: Pin<&mut Self>,
        key: &str,
        session: &Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
    ) -> Result<(), String> {
        self.start_vnc_with(key, session, log, None, OwnFiles::default())
    }
    /// An X desktop in a tab: LinXTerm's own Xvnc, reached with the password LinXTerm made.
    pub(super) fn start_own_vnc(
        self: Pin<&mut Self>,
        key: &str,
        plan: linxterm_core::x11::InTab,
        clipboard: bool,
    ) -> Result<(), String> {
        let session = Session {
            id: format!("x-desktop-{}", plan.display),
            name: format!("X desktop :{}", plan.display),
            folder: String::new(),
            host: "127.0.0.1".into(),
            port: plan.vnc_port,
            settings: Settings::Vnc {
                view_only: false,
                clipboard,
                pointer: String::new(),
                proxy: None,
            },
            reconnect: Default::default(),
            tunnels: Vec::new(),
            vpn: None,
            terminal: Default::default(),
        };
        let (log, _unused) = std::sync::mpsc::sync_channel(1);
        let files = OwnFiles(Some(plan.display), plan.files);
        self.start_vnc_with(key, &session, log, Some(plan.password), files)
    }
    fn start_vnc_with(
        mut self: Pin<&mut Self>,
        key: &str,
        session: &Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
        own: Option<zeroize::Zeroizing<String>>,
        files: OwnFiles,
    ) -> Result<(), String> {
        let opened = Arc::new(match own {
            Some(password) => VncConnection::connect_own(session, password)?,
            None => VncConnection::connect(session)?,
        });
        if let Ok(mut connections) = CONNECTIONS.lock() {
            connections.insert(key.to_string(), opened);
        }
        // Held so that the tab stays open as long as the connection's owner does.
        self.as_mut().rust_mut().vnc_tabs.insert(
            key.to_string(),
            VncTab {
                _log: log,
                actual_size: false,
                agent: Default::default(),
                _files: files,
            },
        );
        Ok(())
    }
    /// VNC tabs for agents: a picture any time, and input with the same grants as an RDP tab.
    pub(super) fn vnc_agent(
        mut self: Pin<&mut Self>,
        operation: &str,
        a: &Value,
        input: bool,
    ) -> Result<Value, String> {
        let id = a["tab_id"].as_str().ok_or("Choose a VNC tab.")?.to_string();
        // Chrome's own screen is not a tab: agents use Chrome through its browser tab.
        if !self.rust().vnc_tabs.contains_key(&id) || !self.rust().terminals.contains_key(&id) {
            return Err("That VNC tab has closed.".into());
        }
        let connection = connection(&id).ok_or("This VNC tab is not connected.")?;
        let snapshot = connection.snapshot();
        if snapshot.phase != "connected" {
            return Err("This VNC tab is not connected. Sign-in happens in the window.".into());
        }
        if operation == "desktop_vnc_capture" {
            let mut owner = self.as_mut().rust_mut();
            let tab = owner
                .vnc_tabs
                .get_mut(&id)
                .ok_or("That VNC tab has closed.")?;
            return tab.agent.capture(&connection, a);
        }
        if !input {
            return Err(
                "VNC input is read-only in the GUI. Enable global input explicitly.".into(),
            );
        }
        if self
            .rust()
            .origins
            .get(&id)
            .and_then(|s| s.as_ref())
            .is_some_and(|s| {
                matches!(
                    s.settings,
                    Settings::Vnc {
                        view_only: true,
                        ..
                    }
                )
            })
        {
            return Err("This session is view only.".into());
        }
        if self.rust().live.input_blocked.contains(&id) {
            return Err("Stop macro activity before agent input.".into());
        }
        if self
            .rust()
            .live
            .approvals
            .policy()
            .map_or(true, |p| p.block_desktop_input)
        {
            return Err(
                "Agents' mouse and keyboard on remote desktops are blocked in the approval rules."
                    .into(),
            );
        }
        let action = format!("Desktop input: {}", a["action"].as_str().unwrap_or(""));
        self.as_mut()
            .rust_mut()
            .live
            .approvals
            .note("VNC", &id, &action, "A rule cannot judge desktop input.")
            .map_err(|error| format!("{error} So this was not run."))?;
        let mut owner = self.as_mut().rust_mut();
        let tab = owner
            .vnc_tabs
            .get_mut(&id)
            .ok_or("That VNC tab has closed.")?;
        tab.agent.act(&connection, a)?;
        Ok(json!({"sent":true,"untrusted":true}))
    }
    pub(super) fn stop_vnc(mut self: Pin<&mut Self>, key: &str) {
        self.as_mut().rust_mut().vnc_tabs.remove(key);
        let removed = CONNECTIONS.lock().ok().and_then(|mut c| c.remove(key));
        drop(removed);
    }
    pub(super) fn stop_all_vnc(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().vnc_tabs.clear();
        let removed = CONNECTIONS.lock().map(|mut c| std::mem::take(&mut *c));
        drop(removed);
    }
    pub fn vnc_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
        secret: &QString,
    ) -> QString {
        let result = (|| -> Result<Value, String> {
            let value: Value =
                serde_json::from_str(&payload.to_string()).map_err(|e| e.to_string())?;
            let id = value["id"].as_str().ok_or("Choose a VNC tab.")?;
            let connection = connection(id).ok_or("This VNC tab is not connected.")?;
            let view_only = self
                .rust()
                .origins
                .get(id)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    matches!(
                        s.settings,
                        Settings::Vnc {
                            view_only: true,
                            ..
                        }
                    )
                });
            let shares_clipboard = self
                .rust()
                .origins
                .get(id)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    matches!(
                        s.settings,
                        Settings::Vnc {
                            clipboard: true,
                            ..
                        }
                    )
                });
            // Its own choice of local pointer; empty follows Preferences.
            let pointer = self
                .rust()
                .origins
                .get(id)
                .and_then(|s| s.as_ref())
                .and_then(|s| match &s.settings {
                    Settings::Vnc { pointer, .. } => Some(pointer.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            match command.to_string().as_str() {
                "status" => {
                    let mut snapshot =
                        serde_json::to_value(connection.snapshot()).map_err(|e| e.to_string())?;
                    snapshot["ok"] = json!(true);
                    snapshot["view_only"] = json!(view_only);
                    snapshot["clipboard"] = json!(shares_clipboard);
                    snapshot["pointer"] = json!(pointer);
                    if let Some(text) = connection.take_clipboard() {
                        snapshot["clipboard_text"] = json!(text);
                    }
                    if let Some(pointer) = self
                        .rust()
                        .vnc_tabs
                        .get(id)
                        .and_then(|tab| tab.agent.pointer.shown())
                    {
                        snapshot["agent_pointer"] = pointer;
                    }
                    snapshot["actual_size"] = json!(self
                        .rust()
                        .vnc_tabs
                        .get(id)
                        .is_some_and(|tab| tab.actual_size));
                    return Ok(snapshot);
                }
                "send_clipboard" => {
                    if !shares_clipboard || view_only {
                        return Err("This session does not share the clipboard.".into());
                    }
                    let text = value["text"].as_str().ok_or("Nothing to send.")?;
                    connection.send(linxterm_core::vnc::Input::Clipboard(text.to_string()))?;
                }
                "actual_size" => {
                    let actual_size = value["enabled"]
                        .as_bool()
                        .ok_or("Choose fit or actual size.")?;
                    let mut owner = self.as_mut().rust_mut();
                    owner
                        .vnc_tabs
                        .get_mut(id)
                        .ok_or("This VNC tab was closed.")?
                        .actual_size = actual_size;
                }
                "respond" => connection.respond(
                    value["request_id"]
                        .as_u64()
                        .ok_or("Invalid sign-in request.")?,
                    secret.to_string(),
                )?,
                "key" => {
                    let keysym = match value["keysym"].as_u64() {
                        Some(keysym) => keysym as u32,
                        None => keysym_for(&value).ok_or("That key has no equivalent.")?,
                    };
                    if !view_only {
                        connection.send(Input::Key(keysym, value["down"] == true))?;
                    }
                    return Ok(json!({"ok":true,"keysym":keysym}));
                }
                "pointer" => {
                    if !view_only {
                        connection.send(Input::Pointer(
                            value["buttons"].as_u64().unwrap_or(0) as u8,
                            value["x"].as_u64().unwrap_or(0).min(65535) as u16,
                            value["y"].as_u64().unwrap_or(0).min(65535) as u16,
                        ))?;
                    }
                }
                _ => return Err("Unknown VNC action.".into()),
            }
            Ok(json!({"ok":true}))
        })();
        QString::from(
            match result {
                Ok(value) => value.to_string(),
                Err(error) => json!({"ok":false,"error":error}).to_string(),
            }
            .as_str(),
        )
    }
}

/// Text goes as its character, unless Control or Alt makes it a shortcut, and other keys by name.
fn keysym_for(value: &Value) -> Option<u32> {
    use linxterm_core::vnc::wire::{keysym_of_char, keysym_of_qt_key};
    let text = value["text"].as_str().unwrap_or("");
    let held = value["control"] == true || value["alt"] == true;
    let mut characters = text.chars();
    if let (Some(character), None, false) = (characters.next(), characters.next(), held) {
        if !character.is_control() {
            return Some(keysym_of_char(character));
        }
    }
    let key = value["key"].as_i64()? as i32;
    if let Some(keysym) = keysym_of_qt_key(key) {
        return Some(keysym);
    }
    if (0x20..=0x7e).contains(&key) {
        let character = key as u8 as char;
        return Some(u32::from(if value["shift"] == true {
            character as u8
        } else {
            character.to_ascii_lowercase() as u8
        }));
    }
    None
}
