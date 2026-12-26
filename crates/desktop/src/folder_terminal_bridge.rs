//! The window's side of a folder's terminal settings: reading and saving them,
//! handing a folder's sessions back to it with an undo, and what each session ends up with.
use super::*;
use linxterm_core::folder_terminal::{self, FolderTerminal};
use linxterm_core::{session_tree, Settings, TerminalOptions};
use serde_json::{json, Value};

/// Sessions whose tabs are terminals, which are the ones terminal settings reach.
pub(super) fn has_terminal(settings: &Settings) -> bool {
    matches!(
        settings,
        Settings::Ssh { .. }
            | Settings::Telnet { .. }
            | Settings::Rlogin { .. }
            | Settings::Rsh { .. }
            | Settings::Serial { .. }
            | Settings::Mosh { .. }
            | Settings::Wsl { .. }
            | Settings::Shell { .. }
    )
}

impl qobject::SessionManager {
    /// A saved session's terminal settings with its folders' taken into account.
    pub(super) fn session_terminal(&self, session: &linxterm_core::Session) -> TerminalOptions {
        folder_terminal::effective(
            &self.rust().workspace.folder_terminals,
            &session.folder,
            &session.terminal,
        )
    }

    /// Applies the current settings to every open terminal, after a folder's changed.
    pub(super) fn reapply_terminal_settings(mut self: Pin<&mut Self>) {
        let sessions: std::collections::BTreeMap<String, TerminalOptions> = self
            .rust()
            .origins
            .iter()
            .filter_map(|(tab, origin)| {
                Some((tab.clone(), self.session_terminal(origin.as_ref()?)))
            })
            .collect();
        let prefs = self.as_ref().terminal_preferences();
        for (tab, (_, _, term)) in self.as_mut().rust_mut().terminals.iter_mut() {
            term.apply_session_preferences(&prefs, sessions.get(tab));
        }
        self.as_mut().refresh_terminals();
    }

    pub(super) fn folder_terminal_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let folder = session_tree::canonical(payload["folder"].as_str().unwrap_or(""));
        match action {
            // The folder's own settings, what it would take from the folders above, and its sessions.
            "folder_terminal_get" => {
                if folder.is_empty() {
                    return Err("Choose a folder.".into());
                }
                let own = self
                    .rust()
                    .workspace
                    .folder_terminals
                    .get(&folder)
                    .cloned()
                    .unwrap_or_default();
                let above = folder_terminal::sources(
                    &self.rust().workspace.folder_terminals,
                    session_tree::parent_of(&folder),
                );
                let ids = session_tree::sessions_under(&self.rust().store.sessions, &folder);
                let sessions: Vec<Value> = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .filter(|s| ids.contains(&s.id) && has_terminal(&s.settings))
                    .map(|s| json!({"id":s.id,"name":s.name,"folder":s.folder,"terminal":s.terminal}))
                    .collect();
                Ok(json!({"folder":folder,"own":own,"above":above,"sessions":sessions}))
            }
            // What the folders give a session in `folder`, for the session's own dialog.
            "folder_terminal_sources" => Ok(json!(folder_terminal::sources(
                &self.rust().workspace.folder_terminals,
                &folder
            ))),
            // Saves the folder's settings; with `follow`, its sessions give back what it sets, and
            // what they had comes back for an undo.
            "folder_terminal_save" => {
                if folder.is_empty() {
                    return Err("Choose a folder.".into());
                }
                let settings: FolderTerminal = serde_json::from_value(payload["terminal"].clone())
                    .map_err(|e| format!("Check the folder's terminal settings: {e}"))?;
                let mut workspace = self.rust().workspace.clone();
                if settings.is_empty() {
                    workspace.folder_terminals.remove(&folder);
                } else {
                    workspace
                        .folder_terminals
                        .insert(folder.clone(), settings.clone());
                }
                let mut store = self.rust().store.clone();
                let mut undo = Vec::new();
                if payload["follow"].as_bool().unwrap_or(false) && !settings.is_empty() {
                    let ids = session_tree::sessions_under(&store.sessions, &folder);
                    for session in store
                        .sessions
                        .iter_mut()
                        .filter(|s| ids.contains(&s.id) && has_terminal(&s.settings))
                    {
                        let after = folder_terminal::follow(&session.terminal, &settings);
                        if after != session.terminal {
                            undo.push(json!({"id":session.id,"terminal":session.terminal}));
                            session.terminal = after;
                        }
                    }
                }
                self.as_mut().save_grouping(store, workspace)?;
                self.as_mut().reapply_terminal_settings();
                Ok(json!({"changed":undo.len(),"undo":undo}))
            }
            // Puts back what sessions had before they were handed to a folder.
            "folder_terminal_undo" => {
                let entries = payload["sessions"].as_array().ok_or("Nothing to undo.")?;
                let mut store = self.rust().store.clone();
                let mut restored = 0;
                for entry in entries {
                    let id = entry["id"].as_str().unwrap_or("");
                    let terminal: TerminalOptions =
                        serde_json::from_value(entry["terminal"].clone())
                            .map_err(|e| format!("Check what to undo: {e}"))?;
                    terminal.validate()?;
                    if let Some(session) = store.sessions.iter_mut().find(|s| s.id == id) {
                        session.terminal = terminal;
                        restored += 1;
                    }
                }
                let workspace = self.rust().workspace.clone();
                self.as_mut().save_grouping(store, workspace)?;
                self.as_mut().reapply_terminal_settings();
                Ok(json!({"restored":restored}))
            }
            _ => Err(format!("Unknown action {action}")),
        }
    }
}
