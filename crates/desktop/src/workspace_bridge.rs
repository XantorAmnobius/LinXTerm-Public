use super::*;
use linxterm_core::layout::{NamedLayouts, SavedLayout};
use linxterm_core::workspace::{
    read_text, recorded_steps, write_text, DesktopEvent, DesktopPlayback, MacroStep, Playback,
    PlaybackEvent, Preferences, RdpEvent, RdpPlayback, TerminalMacro,
};
use serde_json::{json, Value};
use std::time::Instant;

fn layout_list(named: &NamedLayouts) -> Vec<Value> {
    named.layouts.iter().map(|entry| json!({
        "name":entry.name,
        "tabs":entry.layout.tab_count(),
        "windows":entry.layout.windows.iter().filter(|window| !window.tabs.is_empty()).count()
    })).collect()
}

fn layout_shape(layout: &SavedLayout) -> Vec<Value> {
    layout
        .windows
        .iter()
        .map(|window| {
            json!({
                "layout":window.layout, "tab_count":window.tabs.len(), "panes":window.panes,
                "focused_pane":window.focused, "active_tab":window.active,
                "split_x":window.split_x, "split_y":window.split_y,
            })
        })
        .collect()
}

fn read_foreign(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let limit = linxterm_core::import::MAX_IMPORT_BYTES as u64;
    let metadata = std::fs::metadata(path).map_err(|e| format!("Cannot read this file: {e}"))?;
    if metadata.len() > limit {
        return Err("The import file is limited to 4 MiB.".into());
    }
    std::fs::read(path).map_err(|e| format!("Cannot read this file: {e}"))
}

pub(super) struct Recording {
    target: String,
    steps: Vec<MacroStep>,
    last: Instant,
    bytes: usize,
}
pub(super) struct RunningMacro {
    target: String,
    macro_id: String,
    name: String,
    player: Player,
    started: Instant,
}
impl RunningMacro {
    pub(super) fn macro_id(&self) -> &str {
        &self.macro_id
    }
}

/// A terminal is sent text and escape sequences; a remote desktop is sent key presses.
enum Player {
    Terminal(Playback),
    Desktop(DesktopPlayback),
    Rdp(RdpPlayback),
}

impl qobject::SessionManager {
    pub(super) fn load_workspace(mut self: Pin<&mut Self>) {
        let result = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .ok_or_else(|| "Data directory is unavailable.".to_string())
            .and_then(|p| {
                std::fs::create_dir_all(p)
                    .map_err(|e| format!("Cannot create application data directory: {e}"))?;
                WorkspaceStore::load(&p.join("workspace.json"))
            });
        match result {
            Ok(store) => {
                linxterm_core::terminal::set_scrollback_lines(store.preferences.scrollback_lines);
                linxterm_core::listing::set(store.preferences.listed_items);
                self.as_mut().rust_mut().workspace = store;
                self.as_mut().rust_mut().workspace_loaded = true;
                self.as_mut().refresh_workspace();
            }
            Err(error) => {
                self.as_mut().rust_mut().workspace_loaded = false;
                self.as_mut()
                    .set_macro_status(QString::from(&format!("Workspace could not load: {error}")));
            }
        }
    }
    fn refresh_workspace(mut self: Pin<&mut Self>) {
        // The tab colours are left out of the file while they are the ones offered at first, but
        // the window always needs them.
        let mut value = serde_json::to_value(&self.rust().workspace).unwrap();
        value["tab_colors"] = serde_json::to_value(&self.rust().workspace.tab_colors).unwrap();
        let json = value.to_string();
        self.as_mut().set_workspace_json(QString::from(&json));
    }
    pub(super) fn persist_workspace(
        mut self: Pin<&mut Self>,
        candidate: WorkspaceStore,
    ) -> Result<(), String> {
        if !self.rust().workspace_loaded {
            return Err(
                "Resolve the workspace file error before saving preferences or macros.".into(),
            );
        }
        let path = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .ok_or("Data directory is unavailable.")?
            .join("workspace.json");
        if candidate == self.rust().workspace {
            return Ok(());
        }
        if path.exists() {
            let previous = read_text(&path, 4_194_304)?;
            write_text(&path.with_file_name("workspace.previous.json"), &previous)?;
        }
        candidate.save(&path)?;
        linxterm_core::terminal::set_scrollback_lines(candidate.preferences.scrollback_lines);
        linxterm_core::listing::set(candidate.preferences.listed_items);
        let lists_changed = candidate.preferences.shared_sessions
            != self.rust().workspace.preferences.shared_sessions;
        self.as_mut().rust_mut().workspace = candidate;
        self.as_mut().refresh_workspace();
        if lists_changed {
            self.as_mut().read_shared_lists();
        }
        Ok(())
    }
    /// A macro starting, ending, stopped or failing, for agents watching the workspace.
    fn note_macro(mut self: Pin<&mut Self>, running: &RunningMacro, state: &str, message: &str) {
        let desktop = matches!(running.player, Player::Desktop(_) | Player::Rdp(_));
        self.as_mut().rust_mut().live.note_workspace_event(json!({
            "event": "macro",
            "macro_id": running.macro_id,
            "name": running.name,
            "tab_id": running.target,
            "on": if desktop { "desktop" } else { "terminal" },
            "state": state,
            "message": message,
        }));
    }
    pub(super) fn cancel_macro(mut self: Pin<&mut Self>) {
        if let Some(running) = self.as_mut().rust_mut().playback.take() {
            self.as_mut()
                .note_macro(&running, "stopped", "Stopped in the window.");
        }
        self.as_mut().set_playing_target(QString::default());
        self.as_mut()
            .set_macro_status(QString::from("Macro playback stopped."));
    }
    pub(super) fn record_input(mut self: Pin<&mut Self>, target: &str, text: &str, paste: bool) {
        let pinned = self.as_mut();
        let mut state = pinned.rust_mut();
        let Some(recording) = &mut state.recording else {
            return;
        };
        if recording.target != target {
            return;
        }
        let gap = recording.last.elapsed().as_millis().min(3_600_000) as u32;
        recording.last = Instant::now();
        if recording.steps.len() >= 4000 || recording.bytes + text.len() > 1_048_576 {
            recording.bytes = 1_048_577; // Latch the limit; never append a partial later command.
            self.as_mut().set_macro_status(QString::from(
                "Recording limit reached. Press STOP to save the captured input.",
            ));
            return;
        }
        let captured = if paste {
            vec![MacroStep::Paste { text: text.into() }]
        } else {
            recorded_steps(text)
        };
        if captured.iter().any(|s|matches!(s,MacroStep::Text {text,..} if text.chars().any(|c| c.is_control() && !matches!(c,'\t'|'\r'|'\n')))) {
            recording.bytes = 1_048_577;
            self.as_mut().set_macro_status(QString::from("Recording skipped unsupported control input. Press STOP to review."));
            return;
        }
        recording.bytes += text.len();
        if !recording.steps.is_empty() && gap >= 500 {
            recording.steps.push(MacroStep::Sleep { ms: gap });
        }
        for step in captured {
            if let (
                Some(MacroStep::Text {
                    text: previous,
                    delay_ms: 0,
                }),
                MacroStep::Text {
                    text: value,
                    delay_ms: 0,
                },
            ) = (recording.steps.last_mut(), &step)
            {
                if previous.len() + value.len() <= 65536 {
                    previous.push_str(value);
                    continue;
                }
            }
            recording.steps.push(step);
        }
    }
    /// Starts a session's startup macro once its tab is ready: signed in, for SSH, and showing
    /// something, so the program is there to receive it. One at a time, as macros play.
    pub(super) fn start_startup_macros(mut self: Pin<&mut Self>) {
        if self.rust().startup_macros.is_empty()
            || self.rust().playback.is_some()
            || self.rust().recording.is_some()
        {
            return;
        }
        let pending: Vec<(String, String)> = self
            .rust()
            .startup_macros
            .iter()
            .map(|(tab, id)| (tab.clone(), id.clone()))
            .collect();
        for (tab, id) in pending {
            let signed_in = self
                .rust()
                .ssh_auth
                .get(&tab)
                .is_none_or(|broker| broker.status().authenticated);
            let ready = match self.as_mut().rust_mut().terminals.get_mut(&tab) {
                Some((_, _, terminal)) if !terminal.ended => {
                    signed_in && !terminal.live_text().trim().is_empty()
                }
                _ => {
                    self.as_mut().rust_mut().startup_macros.remove(&tab);
                    continue;
                }
            };
            if !ready {
                continue;
            }
            self.as_mut().rust_mut().startup_macros.remove(&tab);
            if let Err(error) = self.as_mut().start_macro(&tab, &id) {
                self.as_mut().set_notice(QString::from(&format!(
                    "This session's startup macro did not run: {error}"
                )));
            }
            return;
        }
    }
    fn start_macro(mut self: Pin<&mut Self>, target: &str, id: &str) -> Result<(), String> {
        if self.rust().recording.is_some() || self.rust().playback.is_some() {
            return Err("Stop recording or playback first.".into());
        }
        let desktop = self.rust().vnc_tabs.contains_key(target);
        let rdp = self.rust().desktops.contains_key(target);
        if rdp {
            let status = self.native_desktop("status", target, json!({}))?;
            if ![Some("connected"), Some("logged_on")].contains(&status["state"].as_str()) {
                return Err("This RDP tab is not connected.".into());
            }
        } else if desktop {
            if !super::vnc_bridge::is_connected(target) {
                return Err("This VNC tab is not connected.".into());
            }
            let view_only = self
                .rust()
                .origins
                .get(target)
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
            if view_only {
                return Err("This VNC session is view only, so a macro cannot type in it.".into());
            }
        } else if self
            .rust()
            .terminals
            .get(target)
            .is_none_or(|(_, protocol, t)| t.ended || protocol == "rdp")
        {
            return Err("Select a running terminal, or a connected VNC or RDP desktop.".into());
        }
        let item = self
            .rust()
            .workspace
            .macros
            .iter()
            .find(|m| m.id == id)
            .ok_or("That macro is no longer saved.")?;
        let player = if rdp {
            Player::Rdp(RdpPlayback::new(item)?)
        } else if desktop {
            Player::Desktop(DesktopPlayback::new(item)?)
        } else {
            Player::Terminal(Playback::new(item)?)
        };
        let name = item.name.clone();
        let running = RunningMacro {
            target: target.to_string(),
            macro_id: id.to_string(),
            name: name.clone(),
            player,
            started: Instant::now(),
        };
        self.as_mut().note_macro(&running, "started", "");
        self.as_mut().rust_mut().playback = Some(running);
        self.as_mut().set_playing_target(QString::from(target));
        self.as_mut()
            .set_macro_status(QString::from(&format!("Playing macro: {name}")));
        Ok(())
    }
    pub fn macro_tick(mut self: Pin<&mut Self>) {
        let Some(mut running) = self.as_mut().rust_mut().playback.take() else {
            return;
        };
        let now = running.started.elapsed().as_millis() as u64;
        let result = if let Player::Rdp(player) = &mut running.player {
            let target = running.target.clone();
            player.tick(now).and_then(|event| {
                let events: Vec<Value> = match event {
                    RdpEvent::Pending => return Ok(PlaybackEvent::Pending),
                    RdpEvent::Finished => return Ok(PlaybackEvent::Finished),
                    RdpEvent::Text(text) => vec![json!({"op":"text","text":text})],
                    RdpEvent::Keys(codes) => codes
                        .iter()
                        .map(|c| json!({"op":"scan","code":c,"down":true}))
                        .chain(
                            codes
                                .iter()
                                .rev()
                                .map(|c| json!({"op":"scan","code":c,"down":false})),
                        )
                        .collect(),
                };
                let status = self.native_desktop("status", &target, json!({}))?;
                if ![Some("connected"), Some("logged_on")].contains(&status["state"].as_str()) {
                    return Err("Macro stopped because its RDP tab disconnected.".to_string());
                }
                self.native_desktop(
                    "agent_input",
                    &target,
                    // A macro types and presses keys; it points at nothing, so it names no size and
                    // goes on through a change of the desktop's size.
                    json!({"events":events,"validate_only":false,
                        "expected_generation":status["generation"],
                        "expected_width":0,"expected_height":0}),
                )
                .map_err(|error| format!("Macro stopped: {error}"))?;
                Ok(PlaybackEvent::Pending)
            })
        } else if let Player::Desktop(player) = &mut running.player {
            player.tick(now).and_then(|event| match event {
                DesktopEvent::Keys(keys) => {
                    super::vnc_bridge::send_keys(&running.target, &keys)?;
                    Ok(PlaybackEvent::Pending)
                }
                DesktopEvent::Pending => Ok(PlaybackEvent::Pending),
                DesktopEvent::Finished => Ok(PlaybackEvent::Finished),
            })
        } else {
            let pinned = self.as_mut();
            let mut state = pinned.rust_mut();
            let Player::Terminal(player) = &mut running.player else {
                unreachable!()
            };
            match state.terminals.get_mut(&running.target) {
                Some((_, _, terminal)) if !terminal.ended => {
                    let output = terminal.live_text();
                    player
                        .tick(now, &output, terminal.application_cursor())
                        .and_then(|event| {
                            if let PlaybackEvent::Send(text) = &event {
                                terminal.send(text, false)?;
                            }
                            if let PlaybackEvent::Paste(text) = &event {
                                terminal.send(text, true)?;
                            }
                            Ok(event)
                        })
                }
                _ => Err("Macro stopped because its target terminal closed or exited.".into()),
            }
        };
        match result {
            Ok(PlaybackEvent::Finished) => {
                self.as_mut().note_macro(&running, "completed", "");
                self.as_mut().set_playing_target(QString::default());
                self.as_mut()
                    .set_macro_status(QString::from("Macro playback completed."));
            }
            Ok(_) => {
                self.as_mut().rust_mut().playback = Some(running);
            }
            Err(error) => {
                self.as_mut().note_macro(&running, "failed", &error);
                self.as_mut().set_playing_target(QString::default());
                self.as_mut().set_macro_status(QString::from(&error));
                self.as_mut().set_notice(QString::from(&error));
            }
        }
    }
    pub fn action(mut self: Pin<&mut Self>, name: &QString, payload: &QString) -> QString {
        let name = name.to_string();
        let started = std::time::Instant::now();
        let result = serde_json::from_str::<Value>(&payload.to_string())
            .map_err(|e| e.to_string())
            .and_then(|value| self.as_mut().perform(&name, value));
        // Each action, how long it took and how it failed, while a trace records.
        if linxterm_core::trace::enabled() && !name.starts_with("trace_") {
            linxterm_core::trace::action(
                &name,
                started.elapsed().as_millis() as u64,
                result.as_ref().err().map(String::as_str),
            );
        }
        let response = match result {
            Ok(value) => json!({"ok":true,"value":value}),
            Err(error) => {
                self.as_mut().set_notice(QString::from(&error));
                json!({"ok":false,"error":error})
            }
        };
        QString::from(&response.to_string())
    }
    pub(super) fn layout_path(self: Pin<&Self>) -> Result<PathBuf, String> {
        Ok(self
            .rust()
            .path
            .as_ref()
            .ok_or("Application data is unavailable.")?
            .with_file_name("layout.json"))
    }
    pub(super) fn inspect_layouts(self: Pin<&Self>, arguments: &Value) -> Result<Value, String> {
        if self.rust().live.desktop_permission().is_none() {
            return Err("Enable global agent read access in the window to inspect layouts.".into());
        }
        if !arguments
            .as_object()
            .is_some_and(|object| object.keys().all(|key| key == "name"))
        {
            return Err("Pass only the optional saved layout name.".into());
        }
        let path = self.layout_path()?;
        let named = NamedLayouts::load(&path.with_file_name("layouts.json"))?;
        if let Some(name) = arguments.get("name") {
            let name = name
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.chars().count() <= 80)
                .ok_or("Choose a saved layout name.")?;
            let layout = named.get(name.trim())?;
            return Ok(json!({"windows":layout_shape(&layout),"untrusted":true}));
        }
        let last = SavedLayout::load(&path)?;
        Ok(
            json!({"layouts":layout_list(&named),"last_saved_workspace":last.as_ref().map(layout_shape),"untrusted":true}),
        )
    }
    /// Every new terminal: the current settings, and a log if they ask for one. Logging is never a
    /// reason not to connect, so a problem here is only reported.
    pub(super) fn prepare_terminal(
        mut self: Pin<&mut Self>,
        terminal: &mut Terminal,
        name: &str,
        session: Option<&linxterm_core::TerminalOptions>,
    ) {
        let prefs = self.as_ref().terminal_preferences();
        terminal.apply_session_preferences(&prefs, session);
        if prefs.log_all_terminals {
            let stamp = qobject::local_time_stamp().to_string();
            if let Err(error) =
                terminal.start_log(std::path::Path::new(&prefs.log_folder), &stamp, name)
            {
                self.as_mut().set_notice(QString::from(&format!(
                    "This terminal is not being logged. {error}"
                )));
            }
        }
    }
    fn tree_state_path(self: Pin<&Self>) -> Result<PathBuf, String> {
        Ok(self
            .rust()
            .path
            .as_ref()
            .ok_or("Application data is unavailable.")?
            .with_file_name("session_tree.json"))
    }
    pub(crate) fn save_grouping(
        mut self: Pin<&mut Self>,
        store: SessionStore,
        workspace: WorkspaceStore,
    ) -> Result<(), String> {
        store.validate()?;
        workspace.validate()?;
        let path = self
            .rust()
            .path
            .clone()
            .ok_or("Application data is unavailable.")?;
        // As every save: the shared lists' sessions are not the person's own, and one changed is
        // saved as their own copy.
        let (previous, _) = self.as_ref().own_sessions(self.rust().store.clone());
        let (store, copies) = self.as_ref().own_sessions(store);
        store.save(&path)?;
        if let Err(error) = self.as_mut().persist_workspace(workspace) {
            return match previous.save(&path) {
                Ok(()) => Err(error),
                Err(rollback) => Err(format!("{error}; session rollback also failed: {rollback}")),
            };
        }
        let store = self.as_ref().with_shared(store);
        self.as_mut().rust_mut().store = store;
        self.as_mut().refresh();
        if copies > 0 {
            self.as_mut().set_notice(QString::from(
                "Saved as your own copy: a shared list is only read here.",
            ));
        }
        Ok(())
    }
    pub(super) fn perform(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: Value,
    ) -> Result<Value, String> {
        if action.starts_with("vault_") {
            return self.as_mut().vault_action(action, &payload);
        }
        if action.starts_with("theme_") {
            return self.as_mut().theme_action(action, &payload);
        }
        if action.starts_with("agent_guide_") {
            return self.as_mut().agent_guide_action(action, &payload);
        }
        if action.starts_with("editor_help") {
            return self.as_mut().editor_help_action(action, &payload);
        }
        if action.starts_with("editor_") {
            return self.editor_action(action, &payload);
        }
        if action.starts_with("folder_terminal_") {
            return self.as_mut().folder_terminal_action(action, &payload);
        }
        if action.starts_with("reports_") {
            return self.as_mut().reports_action(action, &payload);
        }
        if action.starts_with("fun_") {
            return self.as_mut().fun_action(action, &payload);
        }
        if action.starts_with("dbview_") {
            return self.as_mut().dbview_action(action, &payload);
        }
        if action.starts_with("audit_") {
            return self.as_mut().audit_action(action, &payload);
        }
        if action.starts_with("workspaces_") {
            return self.as_mut().workspaces_action(action, &payload);
        }
        if action.starts_with("lock_") {
            return self.as_mut().lock_action(action, &payload);
        }
        let text = |key: &str| {
            payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let id = text("id");
        if action.starts_with("installer_") {
            return self.installer(action, &payload);
        }
        if action.starts_with("tunnels_") {
            return self.tunnels(action, &payload);
        }
        if action.starts_with("localtool_") {
            return self.local_tools(action, &payload);
        }
        if action.starts_with("vpn_") {
            return self.vpn_action(action, &payload);
        }
        if action.starts_with("trace_") {
            return self.trace_action(action, &payload);
        }
        if action.starts_with("update_") {
            return self.update_action(action, &payload);
        }
        if action.starts_with("unixtools_") {
            return self.unix_tools_action(action, &payload);
        }
        if action.starts_with("share_") || action.starts_with("shared_") {
            return self.share_action(action, &payload);
        }
        if action.starts_with("x11_") {
            return self.x11_action(action, &payload);
        }
        match action {
            "folder_save" | "folder_delete" => {
                use linxterm_core::session_tree as tree;
                let previous = text("previous");
                let mut workspace = self.rust().workspace.clone();
                let mut store = self.rust().store.clone();
                if action == "folder_save" {
                    let name = tree::normalize(&text("name"))?;
                    let folder = linxterm_core::workspace::SessionFolder {
                        name: name.clone(),
                        icon: text("icon"),
                        color: text("color"),
                    };
                    folder.validate()?;
                    if previous.is_empty() {
                        if tree::all_folders(&store.sessions, &workspace.folders).contains(&name) {
                            return Err("A session folder with this name already exists.".into());
                        }
                    } else {
                        tree::rename_folder(
                            &mut store.sessions,
                            &mut workspace.folders,
                            &previous,
                            &name,
                        )?;
                        linxterm_core::folder_terminal::rekey(
                            &mut workspace.folder_terminals,
                            &previous,
                            &name,
                        );
                        linxterm_core::folder_terminal::rekey(
                            &mut workspace.folder_environments,
                            &previous,
                            &name,
                        );
                    }
                    workspace.folders.retain(|f| f.name != name);
                    workspace.folders.push(folder);
                } else {
                    tree::remove_folder(&mut store.sessions, &mut workspace.folders, &previous)?;
                    linxterm_core::folder_terminal::forget(
                        &mut workspace.folder_terminals,
                        &previous,
                    );
                    linxterm_core::folder_terminal::forget(
                        &mut workspace.folder_environments,
                        &previous,
                    );
                }
                self.as_mut().save_grouping(store, workspace)?;
            }
            "folder_move" => {
                let mut workspace = self.rust().workspace.clone();
                let mut store = self.rust().store.clone();
                linxterm_core::session_tree::move_folder(
                    &mut store.sessions,
                    &mut workspace.folders,
                    &text("from"),
                    &text("parent"),
                )?;
                let from = linxterm_core::session_tree::canonical(&text("from"));
                let to = linxterm_core::session_tree::join(
                    &linxterm_core::session_tree::canonical(&text("parent")),
                    linxterm_core::session_tree::name_of(&from),
                );
                linxterm_core::folder_terminal::rekey(&mut workspace.folder_terminals, &from, &to);
                linxterm_core::folder_terminal::rekey(
                    &mut workspace.folder_environments,
                    &from,
                    &to,
                );
                self.as_mut().save_grouping(store, workspace)?;
            }
            // A desktop shortcut that opens this saved session, through the installation's stable
            // launcher when LinXTerm runs from one, so that it keeps working after upgrades.
            "session_shortcut" => {
                let session = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or("Choose a saved session.")?;
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let launcher = linxterm_core::install::launcher_for(&exe);
                let file = linxterm_core::install::integration::session_entry(
                    &launcher,
                    &session.name,
                    &session.id,
                )?;
                self.as_mut().set_notice(QString::from(&format!(
                    "A shortcut to {} is on the desktop.",
                    session.name
                )));
                return Ok(json!(file.to_string_lossy()));
            }
            // The session a shortcut named when LinXTerm started, if it is still saved.
            "startup_session" => {
                let named = std::env::args()
                    .find_map(|a| a.strip_prefix("--open-session=").map(String::from))
                    .unwrap_or_default();
                let saved = self.rust().store.sessions.iter().any(|s| s.id == named);
                return Ok(json!(if saved { named } else { String::new() }));
            }
            // A session's own sidebar icon; an empty icon gives back its protocol's.
            "session_icon" => {
                let id = text("id");
                if !self.rust().store.sessions.iter().any(|s| s.id == id) {
                    return Err("Choose a saved session.".into());
                }
                let mut candidate = self.rust().workspace.clone();
                match text("icon").as_str() {
                    "" => {
                        candidate.session_icons.remove(&id);
                    }
                    icon => {
                        candidate.session_icons.insert(id, icon.to_string());
                    }
                }
                candidate.validate()?;
                self.as_mut().persist_workspace(candidate)?;
                self.as_mut().refresh();
            }
            "tab_colors" => {
                let colors: Vec<linxterm_core::workspace::TabColor> =
                    serde_json::from_value(payload["colors"].clone())
                        .map_err(|_| "Each tab colour needs a name and a colour.".to_string())?;
                let mut candidate = self.rust().workspace.clone();
                candidate.set_tab_colors(colors)?;
                self.as_mut().persist_workspace(candidate)?;
                self.as_mut().refresh();
                self.as_mut().refresh_terminals();
            }
            "session_environment" | "folder_environment" => {
                let kind = text("environment");
                let mut candidate = self.rust().workspace.clone();
                let (map, key) = if action == "session_environment" {
                    let id = text("id");
                    if !self.rust().store.sessions.iter().any(|s| s.id == id) {
                        return Err("Choose a saved session.".into());
                    }
                    (&mut candidate.session_environments, id)
                } else {
                    let folder = text("folder");
                    if folder.is_empty() {
                        return Err("Choose a folder.".into());
                    }
                    (&mut candidate.folder_environments, folder)
                };
                if kind.is_empty() {
                    map.remove(&key);
                } else {
                    map.insert(key, kind);
                }
                candidate.validate()?;
                self.as_mut().persist_workspace(candidate)?;
                self.as_mut().refresh();
                self.as_mut().refresh_terminals();
            }
            // Several sessions at once: moved into one folder, or removed.
            // The saved session the last save found to be the same connection.
            "last_duplicate" => {
                return Ok(match &self.rust().last_duplicate {
                    Some((id, name)) => json!({"id":id,"name":name}),
                    None => json!(null),
                });
            }
            // Saved sessions that are the same connection, in groups.
            "duplicate_groups" => {
                let sessions = &self.rust().store.sessions;
                let groups: Vec<serde_json::Value> = linxterm_core::duplicate_groups(sessions)
                    .into_iter()
                    .map(|members| {
                        json!({"label":sessions[members[0]].identity().unwrap_or_default(),
                            "sessions":members.iter().map(|&i| json!({"id":sessions[i].id,"name":sessions[i].name,"folder":sessions[i].folder})).collect::<Vec<_>>()})
                    })
                    .collect();
                return Ok(json!(groups));
            }
            // MobaXterm's exported passwords, previewed or added to the system
            // vault. Only names and addresses come back; passwords never leave this function.
            "mobaxterm_passwords" => {
                let path = std::path::PathBuf::from(text("path"));
                if !path.is_absolute() {
                    return Err("Choose the exported passwords file.".into());
                }
                let size = std::fs::metadata(&path)
                    .map_err(|e| format!("The file could not be read: {e}"))?
                    .len();
                if size as usize > linxterm_core::import::MAX_IMPORT_BYTES {
                    return Err("The file is limited to 4 MiB.".into());
                }
                let bytes = zeroize::Zeroizing::new(
                    std::fs::read(&path).map_err(|e| format!("The file could not be read: {e}"))?,
                );
                let content = zeroize::Zeroizing::new(linxterm_core::import::decode(&bytes)?);
                let sessions = self.rust().store.sessions.clone();
                let mut vault = linxterm_core::import_passwords::SystemVault;
                let outcome = if payload["run"].as_bool() == Some(true) {
                    linxterm_core::import_passwords::import(&content, &sessions, &mut vault)
                } else {
                    linxterm_core::import_passwords::preview(&content, &sessions, &vault)
                };
                return serde_json::to_value(outcome).map_err(|e| e.to_string());
            }
            "move_sessions" | "remove_sessions" => {
                let ids: Vec<String> = payload["ids"]
                    .as_array()
                    .map(|ids| {
                        ids.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.is_empty() || ids.len() > 10_000 {
                    return Err("Choose saved sessions.".into());
                }
                let mut store = self.rust().store.clone();
                let mut workspace = self.rust().workspace.clone();
                if action == "move_sessions" {
                    for id in &ids {
                        linxterm_core::session_tree::place_session(
                            &mut store.sessions,
                            &workspace.folders,
                            id,
                            &text("folder"),
                            None,
                        )?;
                    }
                } else {
                    store.sessions.retain(|s| !ids.contains(&s.id));
                    workspace.session_icons.retain(|id, _| !ids.contains(id));
                    workspace
                        .session_environments
                        .retain(|id, _| !ids.contains(id));
                }
                self.as_mut().save_grouping(store, workspace)?;
            }
            // A folder's sessions, with its subfolders', or every session, put in order.
            "sort_sessions" => {
                let mut store = self.rust().store.clone();
                let workspace = self.rust().workspace.clone();
                let by = match text("by").as_str() {
                    "host" => linxterm_core::session_tree::SortBy::Host,
                    "name" | "" => linxterm_core::session_tree::SortBy::Name,
                    _ => return Err("Sort by name or by host.".into()),
                };
                let count = linxterm_core::session_tree::sort_sessions(
                    &mut store.sessions,
                    &text("folder"),
                    by,
                    payload["descending"].as_bool().unwrap_or(false),
                );
                self.as_mut().save_grouping(store, workspace)?;
                return Ok(json!({ "sorted": count }));
            }
            "move_session" | "session_place" => {
                let mut store = self.rust().store.clone();
                let workspace = self.rust().workspace.clone();
                let before = text("before");
                linxterm_core::session_tree::place_session(
                    &mut store.sessions,
                    &workspace.folders,
                    &id,
                    &text("folder"),
                    (!before.is_empty()).then_some(before.as_str()),
                )?;
                self.as_mut().save_grouping(store, workspace)?;
            }
            "color_schemes" => {
                return Ok(json!(linxterm_core::terminal_colors::SCHEMES));
            }
            "log_start" => {
                let folder = text("folder");
                let stamp = qobject::local_time_stamp().to_string();
                {
                    let mut state = self.as_mut().rust_mut();
                    let (name, _, terminal) = state
                        .terminals
                        .get_mut(&id)
                        .ok_or("Choose a terminal tab.")?;
                    let name = name.clone();
                    terminal.start_log(std::path::Path::new(&folder), &stamp, &name)?;
                }
                self.as_mut().refresh_terminals();
            }
            "log_stop" => {
                let state = self
                    .as_mut()
                    .rust_mut()
                    .terminals
                    .get_mut(&id)
                    .ok_or("Choose a terminal tab.")?
                    .2
                    .stop_log();
                self.as_mut().refresh_terminals();
                return Ok(json!(state));
            }
            "log_state" => {
                let state = self
                    .rust()
                    .terminals
                    .get(&id)
                    .and_then(|(_, _, t)| t.log_state());
                if state.as_ref().is_some_and(|s| s.problem.is_some()) {
                    self.as_mut().refresh_terminals();
                }
                return Ok(json!(state));
            }
            // A certificate remembered for an RDP session on Linux is in FreeRDP's store in the data
            // folder, one file per host and port. Forgetting it makes the next connection ask again.
            "rdp_forget_certificate" => {
                if cfg!(windows) {
                    return Err(
                        "On Windows, the Microsoft RDP control keeps its own certificate choices."
                            .into(),
                    );
                }
                let host = text("host").trim().trim_matches(['[', ']']).to_lowercase();
                let port = payload["port"].as_u64().unwrap_or(3389);
                if host.is_empty() || host.contains(['/', '\\']) || host.starts_with('.') {
                    return Err("Choose an RDP session.".into());
                }
                let folder = linxterm_core::default_store_path()
                    .ok()
                    .and_then(|path| {
                        path.parent()
                            .map(|folder| folder.join("rdp").join("server"))
                    })
                    .ok_or("The data folder is not known.")?;
                let mut forgot = false;
                for name in [
                    format!("{host}_{port}.pem"),
                    format!("{}_{port}.pem", host.replace(':', ".")),
                ] {
                    let path = folder.join(name);
                    if path.is_file() {
                        std::fs::remove_file(&path).map_err(|error| error.to_string())?;
                        forgot = true;
                    }
                }
                return Ok(json!({ "forgot": forgot }));
            }
            "tree_state_load" => {
                let path = self.as_ref().tree_state_path()?;
                return Ok(json!(linxterm_core::session_tree::TreeState::load(&path)));
            }
            "tree_state_save" => {
                // Only what this call changes: another window may have changed the rest.
                let path = self.as_ref().tree_state_path()?;
                let mut state = linxterm_core::session_tree::TreeState::load(&path);
                if let Some(collapsed) = payload.get("collapsed") {
                    state.collapsed =
                        serde_json::from_value(collapsed.clone()).map_err(|e| e.to_string())?;
                }
                if payload.get("opened").is_some() {
                    state.opened(&text("opened"));
                }
                state.save(&path)?;
                return Ok(json!(state));
            }
            "folder_sessions" => {
                return Ok(json!(linxterm_core::session_tree::sessions_under(
                    &self.rust().store.sessions,
                    &text("folder")
                )));
            }
            "preference_defaults" => {
                return Ok(serde_json::to_value(Preferences::default()).unwrap())
            }
            "export_configuration" => {
                write_text(
                    &PathBuf::from(text("path")),
                    &self.rust().workspace.preferences.export_json()?,
                )?;
                self.as_mut().set_notice(QString::from(
                    "Applied configuration exported; sessions and macros are separate.",
                ));
            }
            "read_configuration" => {
                let prefs =
                    Preferences::import_json(&read_text(&PathBuf::from(text("path")), 65_536)?)?;
                return Ok(serde_json::to_value(prefs).unwrap());
            }
            "layout_save" => {
                let layout: SavedLayout =
                    serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
                layout.save(&self.as_ref().layout_path()?)?;
            }
            "layouts_list" | "layouts_save" | "layouts_open" | "layouts_rename"
            | "layouts_delete" => {
                let path = self.as_ref().layout_path()?.with_file_name("layouts.json");
                let mut named = NamedLayouts::load(&path)?;
                match action {
                    "layouts_save" => {
                        let layout: SavedLayout = serde_json::from_value(payload["layout"].clone())
                            .map_err(|e| e.to_string())?;
                        named.put(&text("name"), layout)?;
                        named.save(&path)?;
                    }
                    "layouts_rename" => {
                        named.rename(&text("name"), &text("new_name"))?;
                        named.save(&path)?;
                    }
                    "layouts_delete" => {
                        named.remove(&text("name"))?;
                        named.save(&path)?;
                    }
                    "layouts_open" => {
                        // Sessions deleted since are left out, as for the last workspace.
                        let mut layout = named.get(&text("name"))?;
                        let skipped = {
                            let store = &self.rust().store;
                            let sessions = store.sessions.iter().map(|s| s.id.as_str()).collect();
                            layout.prune(&sessions)
                        };
                        return Ok(json!({"layout":layout,"skipped":skipped}));
                    }
                    _ => {}
                }
                return Ok(json!({"layouts":layout_list(&named)}));
            }
            "layout_load" => {
                let Some(mut layout) = SavedLayout::load(&self.as_ref().layout_path()?)
                    .map_err(|e| format!("The last workspace could not be read: {e}"))?
                else {
                    return Ok(json!({"layout":null,"skipped":0}));
                };
                let skipped = {
                    let store = &self.rust().store;
                    let sessions = store.sessions.iter().map(|s| s.id.as_str()).collect();
                    layout.prune(&sessions)
                };
                return Ok(json!({"layout":layout,"skipped":skipped}));
            }
            "outside_browsers" => {
                use linxterm_core::outside_browser::{find, Here, Kind};
                let here = Here::this_computer();
                return Ok(json!(Kind::ALL
                    .iter()
                    .map(|k| json!({"key":k.key(),"name":k.name(),"installed":find(*k, &here).is_some()}))
                    .collect::<Vec<_>>()));
            }
            "data_directory" => {
                return Ok(json!(self
                    .rust()
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .ok_or("Application data is unavailable.")?
                    .to_string_lossy()
                    .into_owned()))
            }
            "drawing" => {
                return serde_json::from_str(&qobject::drawing_status().to_string())
                    .map_err(|e| e.to_string());
            }
            "ui_fonts" => {
                return serde_json::from_str(&qobject::ui_font_catalog().to_string())
                    .map_err(|e| e.to_string());
            }
            "window_layout" => {
                let window: linxterm_core::workspace::WindowPlacement =
                    serde_json::from_value(payload).map_err(|e| e.to_string())?;
                window.validate()?;
                let mut candidate = self.rust().workspace.clone();
                candidate.window = Some(window);
                self.as_mut().persist_workspace(candidate)?;
            }
            "preferences" | "apply_configuration" => {
                let prefs: Preferences =
                    serde_json::from_value(payload).map_err(|e| e.to_string())?;
                let old = &self.rust().workspace.preferences;
                let ui_font_changed = old.ui_font_family != prefs.ui_font_family
                    || old.ui_font_size != prefs.ui_font_size
                    || old.ui_font_weight != prefs.ui_font_weight
                    || old.ui_font_italic != prefs.ui_font_italic
                    || old.ui_text_rendering != prefs.ui_text_rendering;
                let mut candidate = self.rust().workspace.clone();
                if action == "apply_configuration" {
                    candidate.apply_configuration(prefs.clone())?;
                } else {
                    prefs.validate()?;
                    candidate.preferences = prefs.clone();
                }
                self.as_mut().persist_workspace(candidate)?;
                if ui_font_changed {
                    qobject::apply_ui_font(&QString::from(
                        serde_json::to_string(&prefs).unwrap().as_str(),
                    ));
                }
                let sessions: std::collections::BTreeMap<String, linxterm_core::TerminalOptions> =
                    self.rust()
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
            "rename_session" | "duplicate_session" => {
                let mut candidate = self.rust().store.clone();
                let session = candidate
                    .sessions
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or("Choose a saved session.")?;
                if action == "duplicate_session" {
                    let mut copy = session;
                    copy.id = candidate.next_id();
                    copy.name =
                        format!("{} (copy)", copy.name.chars().take(110).collect::<String>());
                    let new_id = copy.id.clone();
                    candidate.sessions.push(copy);
                    if !self.as_mut().persist(candidate) {
                        return Err(self.rust().notice.to_string());
                    }
                    return Ok(json!(new_id));
                }
                let row = candidate.sessions.iter_mut().find(|s| s.id == id).unwrap();
                row.name = text("name");
                row.validate()?;
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
            }
            "export_sessions" | "session_json" => {
                // One session, several chosen ones, or all of them, with the shared logins they follow.
                let ids: Option<Vec<&str>> = payload["ids"]
                    .as_array()
                    .map(|ids| ids.iter().filter_map(|v| v.as_str()).collect());
                let mut store = self.rust().store.portion(|s| {
                    (id.is_empty() || s.id == id)
                        && ids.as_ref().is_none_or(|ids| ids.contains(&s.id.as_str()))
                });
                if store.sessions.is_empty() && (!id.is_empty() || ids.is_some()) {
                    return Err("Choose a saved session.".into());
                }
                let folder = text("folder");
                if !folder.is_empty() {
                    use linxterm_core::session_tree as tree;
                    let folder = tree::canonical(&folder);
                    let under = tree::sessions_under(&store.sessions, &folder);
                    store = store.portion(|s| under.contains(&s.id));
                    if store.sessions.is_empty() {
                        return Err("This folder holds no saved sessions.".into());
                    }
                    // Kept with the folder's own name, as it sits, without the folders above it.
                    let above = folder
                        .rsplit_once('/')
                        .map(|(parent, _)| parent.len() + 1)
                        .unwrap_or(0);
                    for session in &mut store.sessions {
                        session.folder = tree::canonical(&session.folder)[above..].to_string();
                    }
                }
                let json = store.to_json()?;
                if action == "session_json" {
                    return Ok(json!(json));
                }
                write_text(&PathBuf::from(text("path")), &json)?;
                self.as_mut()
                    .set_notice(QString::from("Session settings exported."));
            }
            "session_tunnels" | "save_tunnel" | "remove_tunnel" => {
                // Tunnels belong to the saved session behind this tab, when there is one.
                let origin = self
                    .rust()
                    .origins
                    .get(&id)
                    .and_then(|s| s.as_ref())
                    .map(|s| s.id.clone())
                    .filter(|saved| self.rust().store.sessions.iter().any(|s| &s.id == saved));
                if action == "session_tunnels" {
                    let session = origin.as_ref().and_then(|saved| {
                        self.rust().store.sessions.iter().find(|s| &s.id == saved)
                    });
                    return Ok(
                        json!({"saved":session.is_some(),"tunnels":session.map_or(&[][..],|s|s.tunnels.as_slice())}),
                    );
                }
                let origin = origin.ok_or("Save this session first to keep its tunnels.")?;
                let mut candidate = self.rust().store.clone();
                let session = candidate
                    .sessions
                    .iter_mut()
                    .find(|s| s.id == origin)
                    .ok_or("The saved session no longer exists.")?;
                let name = text("name");
                if action == "save_tunnel" {
                    let forward = serde_json::from_value(payload["forward"].clone())
                        .map_err(|e| format!("Check the tunnel settings: {e}"))?;
                    session.tunnels.push(linxterm_core::SavedTunnel {
                        name,
                        forward,
                        start: Default::default(),
                        reconnect: false,
                    });
                } else {
                    session.tunnels.retain(|t| t.name != name);
                }
                session.validate()?;
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
            }
            "import_foreign_preview" => {
                let bytes = read_foreign(&PathBuf::from(text("path")))?;
                let preview = linxterm_core::import::preview(&bytes, &self.rust().store.sessions)?;
                return serde_json::to_value(preview).map_err(|e| e.to_string());
            }
            "import_foreign_apply" => {
                let bytes = read_foreign(&PathBuf::from(text("path")))?;
                let preview = linxterm_core::import::preview(&bytes, &self.rust().store.sessions)?;
                let indices: Vec<usize> = serde_json::from_value(payload["indices"].clone())
                    .map_err(|_| "Choose the sessions to import.".to_string())?;
                let names: Vec<String> = serde_json::from_value(payload["names"].clone())
                    .map_err(|_| "Choose the sessions to import.".to_string())?;
                let mut candidate = self.rust().store.clone();
                if candidate.sessions.len() + indices.len() > 10000 {
                    return Err("Import would exceed 10000 saved sessions.".into());
                }
                if indices.len() != names.len() {
                    return Err("Choose the sessions to import.".into());
                }
                for (index, name) in indices.iter().zip(&names) {
                    // The file is read again here, so what was shown must still be what is saved.
                    let proposed = preview
                        .sessions
                        .get(*index)
                        .filter(|p| &p.session.name == name)
                        .ok_or("The file changed after it was opened. Open it again.")?;
                    let mut session = proposed.session.clone();
                    session.id = candidate.next_id();
                    candidate.sessions.push(session);
                }
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
                self.as_mut().set_notice(QString::from(&format!(
                    "Imported {} sessions. Existing sessions were retained.",
                    indices.len()
                )));
                return Ok(json!(indices.len()));
            }
            "identities_list" => {
                return Ok(json!({"identities":self.rust().store.identities}));
            }
            "identities_save" | "identities_remove" => {
                let mut candidate = self.rust().store.clone();
                if action == "identities_remove" {
                    candidate.remove_identity(&text("id"))?;
                } else {
                    let id = text("id");
                    let key = text("identity_file");
                    candidate.put_identity(linxterm_core::Identity {
                        id: if id.is_empty() {
                            candidate.next_identity_id()
                        } else {
                            id
                        },
                        name: text("name").trim().to_string(),
                        username: text("username").trim().to_string(),
                        identity_file: (!key.trim().is_empty()).then(|| key.trim().to_string()),
                    })?;
                }
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
                return Ok(json!({"identities":self.rust().store.identities}));
            }
            "import_sessions" => {
                let incoming =
                    SessionStore::from_json(&read_text(&PathBuf::from(text("path")), 16 << 20)?)?;
                let mut candidate = self.rust().store.clone();
                // Into a chosen folder: each session's own folder goes below it.
                let into = linxterm_core::session_tree::canonical(&text("folder"));
                let (count, unmet) = candidate.take_in(incoming, &into)?;
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
                let mut said =
                    format!("Imported {count} sessions. Existing sessions were retained.");
                if unmet > 0 {
                    said.push_str(&format!(
                        " {unmet} of them go through a VPN or an SSH session that did not come with them: choose one in their settings before connecting."
                    ));
                }
                self.as_mut().set_notice(QString::from(&said));
                return Ok(json!(count));
            }
            "rename_tab" => {
                let name = text("name");
                if name.trim().is_empty() || name.len() > 120 || name.chars().any(char::is_control)
                {
                    return Err("Enter a tab title of 1-120 printable characters.".into());
                }
                let pinned = self.as_mut();
                let mut state = pinned.rust_mut();
                if let Some(tab) = state.desktops.get_mut(&id) {
                    tab.0 = name;
                } else {
                    state
                        .terminals
                        .get_mut(&id)
                        .ok_or("Choose an open terminal.")?
                        .0 = name;
                }
                self.as_mut().refresh_terminals();
            }
            "duplicate_tab" | "reconnect_tab" | "connect_as" => {
                let origin = if action == "connect_as" {
                    let mut session = self
                        .rust()
                        .store
                        .sessions
                        .iter()
                        .find(|s| s.id == id)
                        .cloned()
                        .ok_or("Choose a saved session.")?;
                    if let Settings::Ssh { username, .. } = &mut session.settings {
                        *username = text("username");
                    } else {
                        return Err("Connect as is available for SSH sessions.".into());
                    }
                    session.validate()?;
                    Some(session)
                } else {
                    self.rust()
                        .origins
                        .get(&id)
                        .cloned()
                        .ok_or("Choose an open terminal.")?
                };
                // Its file connection makes way for the new one, which would otherwise be one too many.
                if action == "reconnect_tab" {
                    self.as_mut().rust_mut().files.remove(&id);
                }
                let key = self.as_mut().open_tab(origin, false)?;
                if action == "reconnect_tab" {
                    self.as_mut().close_terminal(&QString::from(&id));
                }
                return Ok(json!(key));
            }
            "serial_break" => {
                self.rust()
                    .terminals
                    .get(&text("id"))
                    .ok_or("Choose an open serial terminal.")?
                    .2
                    .send_serial_break()?;
            }
            // What has happened in each terminal, for marking tabs out of view.
            "terminal_activity" => {
                let activity: serde_json::Map<String, Value> = self
                    .rust()
                    .terminals
                    .iter()
                    .map(|(id, (_, _, terminal))| (id.clone(), json!(terminal.activity())))
                    .collect();
                return Ok(Value::Object(activity));
            }
            "serial_ports" => return Ok(json!(linxterm_core::serial::available_ports())),
            // LinXTerm's own file picker: a folder on this computer, and the places to start from. An
            // unreadable folder is an answer, not an error, so the window does not report it twice.
            "local_list" => {
                return Ok(
                    match linxterm_core::local_files::list(std::path::Path::new(&text("path"))) {
                        Ok(listing) => json!(listing),
                        Err(problem) => json!({"problem":problem}),
                    },
                )
            }
            "local_places" => return Ok(json!(linxterm_core::local_files::places())),
            "local_exists" => return Ok(json!(std::path::Path::new(&text("path")).exists())),
            "wsl_distributions" => return Ok(json!(linxterm_core::wsl_distributions())),
            "save_text" => {
                let content = text("text");
                if content.len() > 4_194_304 {
                    return Err("Text export is limited to 4 MiB.".into());
                }
                write_text(&PathBuf::from(text("path")), &content)?;
                self.as_mut().set_notice(QString::from("Text saved."));
            }
            "export_terminal" => {
                let content = self
                    .as_mut()
                    .rust_mut()
                    .terminals
                    .get_mut(&id)
                    .ok_or("Choose an open terminal.")?
                    .2
                    .transcript();
                write_text(&PathBuf::from(text("path")), &content)?;
                self.as_mut().set_notice(QString::from(
                    "Terminal text and available scrollback saved.",
                ));
            }
            "record_start" => {
                if self.rust().playback.is_some() || self.rust().recording.is_some() {
                    return Err("Stop the current recording or playback first.".into());
                }
                if self
                    .rust()
                    .terminals
                    .get(&id)
                    .is_none_or(|(_, protocol, t)| t.ended || protocol == "rdp")
                {
                    return Err("Select a local or SSH terminal before recording.".into());
                }
                self.as_mut().rust_mut().recording = Some(Recording {
                    target: id.clone(),
                    steps: vec![],
                    last: Instant::now(),
                    bytes: 0,
                });
                self.as_mut().set_recording_target(QString::from(&id));
                self.as_mut()
                    .set_macro_status(QString::from("Recording input in the selected terminal."));
            }
            "record_stop" => {
                let recording = self
                    .as_mut()
                    .rust_mut()
                    .recording
                    .take()
                    .ok_or("No macro recording is active.")?;
                self.as_mut().set_recording_target(QString::default());
                if recording.steps.is_empty() {
                    return Err("Nothing was recorded.".into());
                }
                let item = TerminalMacro {
                    id: self.rust().workspace.next_macro_id(),
                    name: "Recorded macro".into(),
                    hotkey: String::new(),
                    steps: recording.steps,
                };
                item.validate()?;
                return Ok(serde_json::to_value(item).unwrap());
            }
            "macro_save" => {
                let mut item: TerminalMacro =
                    serde_json::from_value(payload).map_err(|e| e.to_string())?;
                if item.id.is_empty() {
                    item.id = self.rust().workspace.next_macro_id();
                }
                item.validate()?;
                let mut candidate = self.rust().workspace.clone();
                if let Some(previous) = candidate.macros.iter_mut().find(|m| m.id == item.id) {
                    *previous = item;
                } else {
                    candidate.macros.push(item);
                }
                self.as_mut().persist_workspace(candidate)?;
                self.as_mut()
                    .set_macro_status(QString::from("Macro saved."));
            }
            "macro_delete" | "macro_duplicate" => {
                let mut candidate = self.rust().workspace.clone();
                let item = candidate
                    .macros
                    .iter()
                    .find(|m| m.id == id)
                    .cloned()
                    .ok_or("Choose a saved macro.")?;
                if action == "macro_duplicate" {
                    let mut copy = item;
                    copy.id = candidate.next_macro_id();
                    copy.name =
                        format!("{} (copy)", copy.name.chars().take(110).collect::<String>());
                    copy.hotkey.clear();
                    candidate.macros.push(copy);
                } else {
                    candidate.macros.retain(|m| m.id != id);
                }
                self.as_mut().persist_workspace(candidate)?;
            }
            "macro_run" => {
                let target = text("terminal");
                self.as_mut().start_macro(&target, &id)?;
            }
            "macro_export" => {
                let ids: Vec<String> =
                    serde_json::from_value(payload["ids"].clone()).unwrap_or_default();
                let file = self.rust().workspace.macro_file(&ids)?;
                write_text(&PathBuf::from(text("path")), &file)?;
                self.as_mut()
                    .set_macro_status(QString::from("Macros exported."));
            }
            "macro_import" => {
                let path = PathBuf::from(text("path"));
                let size = std::fs::metadata(&path)
                    .map_err(|e| format!("Cannot read the macro file: {e}"))?
                    .len();
                if size > 8 * 1024 * 1024 {
                    return Err("A macro file is limited to 8 MiB.".into());
                }
                let content = std::fs::read_to_string(&path)
                    .map_err(|e| format!("Cannot read the macro file: {e}"))?;
                let mut candidate = self.rust().workspace.clone();
                let done = candidate.import_macros(&content)?;
                self.as_mut().persist_workspace(candidate)?;
                let mut status = format!("Imported {} macros", done.added);
                if done.unchanged > 0 {
                    status.push_str(&format!("; {} were already saved", done.unchanged));
                }
                if done.hotkeys_dropped > 0 {
                    status.push_str(&format!(
                        "; {} came without a hotkey another macro uses",
                        done.hotkeys_dropped
                    ));
                }
                status.push('.');
                self.as_mut().set_macro_status(QString::from(&status));
                return Ok(serde_json::to_value(done).unwrap());
            }
            "macro_cancel" => self.as_mut().cancel_macro(),
            "tool" => {
                let (title, windows, linux) = match id.as_str() {
                    "processes" => ("Running processes", "Get-Process | Sort-Object CPU -Descending | Select-Object -First 40", "ps aux"),
                    "hardware" => ("System information", "Get-CimInstance Win32_ComputerSystem | Format-List; Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,OSArchitecture | Format-List", "uname -a; command -v lscpu >/dev/null && lscpu"),
                    "ports" => ("Open network ports", "Get-NetTCPConnection | Sort-Object LocalPort | Format-Table -AutoSize", "ss -tunap"),
                    "network" => ("Network information", "Get-NetIPConfiguration | Format-List", "ip address"),
                    "keygen" => ("SSH key generator", "ssh-keygen -t ed25519", "ssh-keygen -t ed25519"),
                    _ => return Err("This utility is not available yet.".into()),
                };
                let mut terminal = Terminal::local(30, 100)?;
                terminal.send(
                    &format!("{}\r", if cfg!(windows) { windows } else { linux }),
                    false,
                )?;
                return Ok(json!(self.as_mut().insert_terminal(
                    title.into(),
                    "local".into(),
                    terminal,
                    None
                )));
            }
            // Highlighting in terminals: LinXTerm's starter sets, and the tester's matches and
            // explanation of a pattern. Saving goes with the other preferences.
            "highlight_defaults" => {
                return Ok(json!(linxterm_core::highlight::Highlighting::default()));
            }
            // Sets shared as a file of their own, apart from the configuration: the chosen set,
            // or every set, written; a file's sets added to those being edited, which are saved
            // with Save as before.
            "highlight_export" => {
                let settings: linxterm_core::highlight::Highlighting =
                    serde_json::from_value(payload["highlighting"].clone())
                        .map_err(|_| "The highlighting could not be read.".to_string())?;
                let ids: Vec<String> = payload["ids"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let path = payload["path"].as_str().unwrap_or("").trim();
                if path.is_empty() {
                    return Err("Choose where to export the highlighting.".into());
                }
                linxterm_core::workspace::write_text(
                    std::path::Path::new(path),
                    &settings.export_sets(&ids)?,
                )?;
                return Ok(json!({"path":path}));
            }
            "highlight_import" => {
                let mut settings: linxterm_core::highlight::Highlighting =
                    serde_json::from_value(payload["highlighting"].clone())
                        .map_err(|_| "The highlighting could not be read.".to_string())?;
                let path = payload["path"].as_str().unwrap_or("").trim();
                let text = linxterm_core::workspace::read_text(std::path::Path::new(path), 1 << 20)
                    .map_err(|e| format!("Cannot read the highlighting file: {e}"))?;
                let added = settings.import_sets(&text)?;
                return Ok(json!({"highlighting":settings,"added":added}));
            }
            "highlight_test" => {
                let rule: linxterm_core::highlight::Rule =
                    serde_json::from_value(payload["rule"].clone())
                        .map_err(|_| "The rule could not be read.".to_string())?;
                let sample = payload["sample"].as_str().unwrap_or("");
                let explained: Vec<Value> = linxterm_core::highlight::explain(&rule.pattern)
                    .into_iter()
                    .map(|(token, meaning)| json!({"token":token,"meaning":meaning}))
                    .collect();
                return Ok(match linxterm_core::highlight::try_rule(&rule, sample) {
                    Ok(found) => json!({"matches":found,"explained":explained,"error":""}),
                    Err(error) => json!({"matches":[],"explained":explained,"error":error}),
                });
            }
            "ping" => {
                let session = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .find(|s| s.id == id)
                    .ok_or("Choose a saved session.")?;
                let host = session.host.trim_matches(['[', ']']).to_string();
                let terminal = Terminal::command(
                    if cfg!(windows) { "ping.exe" } else { "ping" },
                    &[if cfg!(windows) { "-n" } else { "-c" }, "4", &host],
                    30,
                    100,
                )?;
                return Ok(json!(self.as_mut().insert_terminal(
                    format!("Ping {host}"),
                    "local".into(),
                    terminal,
                    None
                )));
            }
            _ => return Err("Unknown workspace action.".into()),
        }
        Ok(Value::Null)
    }
    pub(super) fn insert_terminal(
        mut self: Pin<&mut Self>,
        name: String,
        protocol: String,
        mut terminal: Terminal,
        origin: Option<Session>,
    ) -> String {
        let own = origin.as_ref().map(|s| self.session_terminal(s));
        self.as_mut()
            .prepare_terminal(&mut terminal, &name, own.as_ref());
        self.as_mut().rust_mut().next_terminal += 1;
        let key = format!("terminal-{}", self.rust().next_terminal);
        self.as_mut()
            .rust_mut()
            .terminals
            .insert(key.clone(), (name, protocol, terminal));
        self.as_mut().rust_mut().origins.insert(key.clone(), origin);
        self.as_mut().refresh_terminals();
        key
    }
}
