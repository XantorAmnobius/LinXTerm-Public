use super::*;
use linxterm_core::live::connections::{Connection, Phase, Retry};
use linxterm_core::reconnect::RetryAction;
use serde_json::{json, Value};
fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}
const QT_SHIFT: i32 = 0x0200_0000;
const QT_CTRL: i32 = 0x0400_0000;
const QT_ALT: i32 = 0x0800_0000;
const QT_META: i32 = 0x1000_0000;
const QT_KEYPAD: i32 = 0x2000_0000;
fn qt_mods(modifiers: i32) -> linxterm_core::terminal_input::Mods {
    linxterm_core::terminal_input::Mods {
        shift: modifiers & QT_SHIFT != 0,
        alt: modifiers & QT_ALT != 0,
        // Qt calls a Mac's Command key Ctrl and its Control key Meta.
        ctrl: modifiers
            & if cfg!(target_os = "macos") {
                QT_META
            } else {
                QT_CTRL
            }
            != 0,
    }
}
/// What a Mac's keyboard types that its terminals never see, or see without Option: Command is for
/// LinXTerm's own shortcuts, and Option makes a character of its own, such as @ on a German keyboard.
fn mac_key(modifiers: i32, text: &str) -> Option<i32> {
    let printable = !text.is_empty() && !text.chars().any(char::is_control);
    match () {
        () if modifiers & QT_CTRL != 0 => None,
        () if modifiers & QT_ALT != 0 && modifiers & QT_META == 0 && printable => {
            Some(modifiers & !QT_ALT)
        }
        () => Some(modifiers),
    }
}
/// Qt's key numbers belong here, not in the core.
fn qt_key(key: i32) -> linxterm_core::terminal_input::Key {
    use linxterm_core::terminal_input::Key;
    match key {
        0x0100_0000 => Key::Escape,
        0x0100_0001 => Key::Tab,
        0x0100_0002 => Key::Backtab,
        0x0100_0003 => Key::Backspace,
        0x0100_0004 | 0x0100_0005 => Key::Return,
        0x0100_0006 => Key::Insert,
        0x0100_0007 => Key::Delete,
        0x0100_0010 => Key::Home,
        0x0100_0011 => Key::End,
        0x0100_0012 => Key::Left,
        0x0100_0013 => Key::Up,
        0x0100_0014 => Key::Right,
        0x0100_0015 => Key::Down,
        0x0100_0016 => Key::PageUp,
        0x0100_0017 => Key::PageDown,
        0x0100_0030..=0x0100_003b => Key::F((key - 0x0100_0030 + 1) as u8),
        0x20..=0x7e => Key::Character(key as u8 as char),
        _ => Key::Other,
    }
}
impl qobject::SessionManager {
    /// Reads only, so that the sidebar can call it from a binding.
    pub fn session_rows(&self, collapsed: &QString, query: &QString) -> QString {
        let collapsed: Vec<String> =
            serde_json::from_str(&collapsed.to_string()).unwrap_or_default();
        let rows = linxterm_core::session_tree::rows(
            &self.rust().store.sessions,
            &self.rust().workspace.folders,
            &collapsed,
            &query.to_string(),
        );
        // A session's own icon, where one was chosen.
        let mut rows = serde_json::to_value(&rows).unwrap_or_else(|_| json!([]));
        let icons = &self.rust().workspace.session_icons;
        if let Some(rows) = rows.as_array_mut() {
            for row in rows {
                if let Some(icon) = row["id"].as_str().and_then(|id| icons.get(id)) {
                    row["icon"] = json!(icon);
                }
            }
        }
        QString::from(rows.to_string().as_str())
    }
    pub fn session_folders(&self) -> QString {
        let folders = linxterm_core::session_tree::all_folders(
            &self.rust().store.sessions,
            &self.rust().workspace.folders,
        );
        QString::from(
            serde_json::to_string(&folders)
                .unwrap_or_else(|_| "[]".into())
                .as_str(),
        )
    }
    /// `modes` is the pane's {application_cursor, application_keypad, backspace_ctrl_h, alt_meta}.
    pub fn terminal_key_sequence(
        &self,
        key: i32,
        modifiers: i32,
        text: &QString,
        modes: &QString,
    ) -> QString {
        let modes: Value = serde_json::from_str(&modes.to_string()).unwrap_or_default();
        let flag = |name: &str| modes[name].as_bool().unwrap_or(false);
        let text = text.to_string();
        let modifiers = if cfg!(target_os = "macos") {
            match mac_key(modifiers, &text) {
                Some(modifiers) => modifiers,
                None => return QString::default(),
            }
        } else {
            modifiers
        };
        // Keypad keys are told apart by Qt's keypad flag; their text says which key it is.
        let key = match (modifiers & QT_KEYPAD != 0, key) {
            (true, 0x0100_0004 | 0x0100_0005) => linxterm_core::terminal_input::Key::Keypad('\r'),
            (true, _) if text.len() == 1 && "0123456789.+-*/".contains(text.as_str()) => {
                linxterm_core::terminal_input::Key::Keypad(text.chars().next().unwrap_or('0'))
            }
            _ => qt_key(key),
        };
        let sequence = linxterm_core::terminal_input::encode_key(
            key,
            &text,
            qt_mods(modifiers),
            linxterm_core::terminal_input::KeyModes {
                application_cursor: flag("application_cursor"),
                backspace_ctrl_h: flag("backspace_ctrl_h"),
                application_keypad: flag("application_keypad"),
                alt_meta: flag("alt_meta"),
            },
        );
        QString::from(sequence.unwrap_or_default().as_str())
    }
    /// The keyboard came to a terminal's pane or left it, for the program in it to hear if it asked.
    pub fn terminal_focus(mut self: Pin<&mut Self>, id: &QString, focused: bool) {
        if let Some((_, _, terminal)) = self.as_mut().rust_mut().terminals.get_mut(&id.to_string())
        {
            // A report that cannot be queued is not worth a message.
            let _ = terminal.focus_event(focused);
        }
    }
    pub fn terminal_mouse(
        mut self: Pin<&mut Self>,
        id: &QString,
        action: i32,
        button: i32,
        column: i32,
        row: i32,
        modifiers: i32,
    ) {
        use linxterm_core::terminal_input::{MouseAction, MouseButton, MouseEvent};
        let event = MouseEvent {
            action: match action {
                0 => MouseAction::Press,
                1 => MouseAction::Release,
                _ => MouseAction::Motion,
            },
            // Qt's values for its left, right and middle buttons.
            button: match button {
                1 => MouseButton::Left,
                2 => MouseButton::Right,
                4 => MouseButton::Middle,
                _ => MouseButton::None,
            },
            column: column.clamp(0, 400) as u16,
            row: row.clamp(0, 250) as u16,
            mods: qt_mods(modifiers),
        };
        let result = self
            .as_mut()
            .rust_mut()
            .terminals
            .get_mut(&id.to_string())
            .map(|(_, _, terminal)| terminal.mouse_event(event));
        if let Some(Err(error)) = result {
            self.as_mut().set_notice(QString::from(&error));
        }
    }
    pub fn terminal_wheel(
        mut self: Pin<&mut Self>,
        id: &QString,
        up: bool,
        column: i32,
        row: i32,
        modifiers: i32,
        report: bool,
    ) {
        let result = self
            .as_mut()
            .rust_mut()
            .terminals
            .get_mut(&id.to_string())
            .map(|(_, _, terminal)| {
                terminal.wheel(
                    up,
                    column.clamp(0, 400) as u16,
                    row.clamp(0, 250) as u16,
                    qt_mods(modifiers),
                    report,
                )
            });
        if let Some(Err(error)) = result {
            self.as_mut().set_notice(QString::from(&error));
        }
    }
    pub fn window_info(&self, name: &QString) -> QString {
        qobject::linxterm_window_info(name)
    }
    pub fn browser_page(&self, window: &QString, request: &QString) -> QString {
        qobject::browser_page_call(window, request)
    }
    pub fn terminal_frame(
        mut self: Pin<&mut Self>,
        id: &QString,
        rows: i32,
        cols: i32,
        force: bool,
    ) -> QString {
        let outcome = (|| -> Result<Option<linxterm_core::terminal::Frame>, String> {
            let mut owner = self.as_mut().rust_mut();
            let Some((_, _, terminal)) = owner.terminals.get_mut(&id.to_string()) else {
                return Ok(None);
            };
            if force {
                terminal.invalidate();
            }
            // A window has no room for a moment while it opens, closes or leaves the full screen. A program told
            // of so few lines draws its prompt over the text above once there is room again.
            if rows < 2 || cols < 10 {
                return terminal.poll(0, 0);
            }
            terminal.poll(rows.min(250) as u16, cols.min(400) as u16)
        })();
        match outcome {
            Ok(Some(frame)) => QString::from(serde_json::to_string(&frame).unwrap().as_str()),
            Ok(None) => QString::default(),
            Err(e) => {
                self.as_mut().set_notice(QString::from(&e));
                QString::default()
            }
        }
    }
    pub fn reconnect_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
    ) -> QString {
        let outcome = (|| -> Result<Value, String> {
            let a: Value = serde_json::from_str(&payload.to_string())
                .map_err(|_| "Invalid reconnect request.")?;
            let id = a["id"].as_str().ok_or("Choose a connection.")?;
            if command.to_string() == "restart" {
                let id = id.to_string();
                self.as_mut().restart_quiet_ssh(&id)?;
                return Ok(json!({"id":id}));
            }
            let action = match command.to_string().as_str() {
                "stop" => RetryAction::Stop,
                "resume" => RetryAction::Resume,
                _ => return Err("Unknown reconnect action.".into()),
            };
            self.as_mut().change_retry(id, action)?;
            Ok(json!({"id":id}))
        })();
        QString::from(
            match outcome {
                Ok(v) => json!({"ok":true,"value":v}),
                Err(e) => json!({"ok":false,"error":e}),
            }
            .to_string()
            .as_str(),
        )
    }
    /// A new connection generation cannot inherit agent input grants or macros.
    fn drop_connection_grants(mut self: Pin<&mut Self>, id: &str) {
        self.as_mut().rust_mut().live.revoke(id);
        if let Some(bridge) = &self.rust().agent_bridge {
            bridge.invalidate_pending();
        }
        if self.rust().playing_target.to_string() == id {
            self.as_mut().cancel_macro();
        }
    }
    /// A new connection in the same tab, signed in with what the last one used.
    fn replace_ssh_terminal(
        mut self: Pin<&mut Self>,
        id: &str,
        session: &linxterm_core::Session,
    ) -> Result<(), String> {
        self.as_mut().drop_connection_grants(id);
        let cache = self
            .rust()
            .ssh_auth
            .get(id)
            .map(|b| b.cache.clone())
            .unwrap_or_default();
        self.as_mut().rust_mut().files.remove(id);
        self.as_mut().rust_mut().files_started.remove(id);
        if let Some(b) = self.rust().ssh_auth.get(id) {
            b.stop();
        }
        // Through a VPN, by its port now: it may have connected again since the tab opened.
        let session = &self.vpn_route(self.with_its_vpn(session.clone()))?;
        let (mut terminal, broker) = self.managed_ssh_cached(session, cache)?;
        let p = self.as_ref().terminal_preferences();
        let own = self.session_terminal(session);
        terminal.apply_session_preferences(&p, Some(&own));
        if let Some((_, _, current)) = self.as_mut().rust_mut().terminals.get_mut(id) {
            // The same tab, so its log carries on in the same file.
            terminal.take_log_from(current);
            *current = terminal;
        }
        self.as_mut().rust_mut().ssh_auth.insert(id.into(), broker);
        Ok(())
    }
    /// The person's Reconnect on an SSH tab that no longer answers: the connection
    /// is ended here, not waited for, and it works with automatic reconnect off too.
    fn restart_quiet_ssh(mut self: Pin<&mut Self>, id: &str) -> Result<(), String> {
        let session = self
            .rust()
            .origins
            .get(id)
            .and_then(Option::as_ref)
            .filter(|session| matches!(session.settings, Settings::Ssh { .. }))
            .cloned()
            .ok_or("Choose an open SSH connection.")?;
        if self.rust().recording_target.to_string() == id {
            return Err("Stop recording the macro on this tab before reconnecting.".into());
        }
        if let Some((_, _, terminal)) = self.as_mut().rust_mut().terminals.get_mut(id) {
            terminal.terminate();
        }
        self.as_mut()
            .rust_mut()
            .reconnects
            .entry(id.into())
            .or_default()
            .state
            .restart();
        self.as_mut().replace_ssh_terminal(id, &session)
    }
    pub(super) fn change_retry(
        mut self: Pin<&mut Self>,
        id: &str,
        action: RetryAction,
    ) -> Result<(), String> {
        let session = self
            .rust()
            .origins
            .get(id)
            .and_then(Option::as_ref)
            .filter(|session| {
                matches!(
                    session.settings,
                    Settings::Ssh { .. } | Settings::Rdp { .. }
                )
            })
            .ok_or("Choose an open SSH or RDP connection.")?;
        session.reconnect.validate()?;
        let mut owner = self.as_mut().rust_mut();
        let retry = owner.reconnects.entry(id.into()).or_default();
        if action == RetryAction::Resume {
            retry.state.resume(now_ms());
            return Ok(());
        }
        let attempting = retry.state.attempting;
        retry.state.stop();
        retry.forget_password();
        if attempting {
            if let Some((_, _, terminal)) = owner.terminals.get_mut(id) {
                terminal.terminate();
            }
            if let Some(broker) = owner.ssh_auth.get(id) {
                broker.stop();
            }
            if owner.desktops.contains_key(id) {
                self.native_desktop("disconnect", id, json!({}))
                    .map_err(|error| format!("Future retries stopped. The current RDP attempt could not be cancelled: {error}"))?;
            }
        }
        Ok(())
    }
    pub fn workspace_tick(mut self: Pin<&mut Self>, visible: &QString) -> QString {
        self.as_ref().refresh_browser_routes();
        if !self.rust().vpn_remember.is_empty() {
            self.as_mut().settle_vpn_passwords();
        }
        self.as_mut().sync_agent_policy(false);
        self.as_mut().start_startup_macros();
        self.as_mut().start_connect_tunnels();
        self.as_mut().pump_tunnels();
        self.as_mut().pump_transfer_queues();
        self.as_mut().rust_mut().live.observe_file_jobs();
        let active: Vec<String> = serde_json::from_str(&visible.to_string()).unwrap_or_default();
        for (_, _, terminal) in self.as_mut().rust_mut().terminals.values_mut() {
            let _ = terminal.drain_output();
        }
        let updates: Vec<_> = self
            .rust()
            .files
            .iter()
            .filter(|(id, _)| {
                self.rust()
                    .terminals
                    .get(*id)
                    .is_some_and(|(_, _, t)| !t.ended)
            })
            .map(|(id, c)| {
                (
                    id.clone(),
                    c.services()["follow_folder"].as_bool().unwrap_or(false),
                    c.monitoring_enabled(),
                )
            })
            .collect();
        for (id, follow, monitoring) in updates {
            let mut owner = self.as_mut().rust_mut();
            let runtime = owner.reconnects.entry(id).or_default();
            runtime.follow_folder = follow;
            runtime.monitoring = monitoring;
        }
        for (id, connection) in &self.rust().files {
            let terminal = self.rust().terminals.get(id).map(|(_, _, t)| t);
            // An RDP tab has no terminal of its own: its files, and so its monitoring, are there
            // while the file helper is connected.
            let desktop = self.rust().desktops.contains_key(id);
            let running = desktop || terminal.is_some_and(|t| !t.ended);
            connection.set_monitoring(
                connection.monitoring_enabled() && running,
                running && active.contains(id),
            );
            if running && !desktop && active.contains(id) {
                connection.observe_directory(terminal.and_then(|t| t.directory_report()));
            }
        }
        let ids: Vec<_> = self
            .rust()
            .origins
            .iter()
            .filter_map(|(id, s)| s.as_ref().map(|s| (id.clone(), s.clone())))
            .collect();
        let now = now_ms();
        let mut states = serde_json::Map::new();
        let mut desktop_connections = BTreeMap::new();
        let observe_desktops = self.rust().agent_bridge.is_some() && self.global_agent_enabled();
        for (id, session) in ids {
            let mut desktop_connection = None;
            // A remote desktop signed out of, idle or taken over there is not connected again.
            let mut ended_there = false;
            let (connected, ended, rejected) = if let Some((_, _, t)) =
                self.rust().terminals.get(&id)
            {
                let auth = self.rust().ssh_auth.get(&id).map(|b| b.status());
                (
                    !t.ended && auth.as_ref().is_some_and(|a| a.authenticated),
                    t.ended
                        && (t.exit_code == Some(255)
                            || t.exit_code.is_none()
                            || self
                                .rust()
                                .reconnects
                                .get(&id)
                                .is_some_and(|r| r.state.due_ms.is_some())),
                    auth.as_ref().is_some_and(|a| a.credential_rejected),
                )
            } else if self.rust().desktops.contains_key(&id) {
                let s: Value = serde_json::from_str(
                    &qobject::native_rdp_action(
                        &QString::from("status"),
                        &QString::from(json!({"id":id}).to_string().as_str()),
                        &QString::default(),
                    )
                    .to_string(),
                )
                .unwrap_or_default();
                let connected = if cfg!(windows) {
                    s["state"] == "logged_on"
                } else {
                    s["state"] == "connected"
                };
                let rejected = s["authentication_failed"] == true || s["disconnect_reason"] == 2055;
                ended_there = s["ended_there"] == true;
                if observe_desktops {
                    let phase = if rejected {
                        Phase::AuthenticationFailed
                    } else if connected {
                        Phase::Connected
                    } else {
                        match s["state"].as_str() {
                            Some("connecting") => Phase::Connecting,
                            Some("connected") => Phase::SigningIn,
                            Some("certificate") => Phase::AwaitingTrust,
                            Some("error") => Phase::Failed,
                            Some("disconnected") => Phase::Disconnected,
                            _ => Phase::Ready,
                        }
                    };
                    let generation = if s["ok"] == true {
                        self.as_mut().observe_desktop(&id, &s).ok()
                    } else {
                        None
                    };
                    desktop_connection = Some((phase, generation));
                }
                (
                    connected,
                    matches!(s["state"].as_str(), Some("error" | "disconnected")),
                    rejected,
                )
            } else {
                continue;
            };
            if self.rust().desktops.contains_key(&id) {
                let mut owner = self.as_mut().rust_mut();
                let runtime = owner.reconnects.entry(id.clone()).or_default();
                runtime.rdp_vault.poll();
                if connected && runtime.save_rdp_password && !runtime.password.is_empty() {
                    runtime.rdp_vault.commit(runtime.password.clone());
                }
                if rejected {
                    runtime.rdp_vault.rejected();
                }
            }
            let recording_ended = ended && self.rust().recording_target.to_string() == id;
            let notify_recording = recording_ended
                && self
                    .rust()
                    .reconnects
                    .get(&id)
                    .is_none_or(|r| !r.state.stopped);
            let retry = {
                let mut owner = self.as_mut().rust_mut();
                let runtime = owner.reconnects.entry(id.clone()).or_default();
                if recording_ended || ended_there {
                    runtime.state.stop();
                }
                if rejected {
                    runtime.state.stop();
                    runtime.forget_password();
                }
                runtime
                    .state
                    .observe(&session.reconnect, now, connected, ended)
            };
            if notify_recording {
                self.as_mut().set_macro_status(QString::from("Connection ended. Stop recording to review captured steps before reconnecting."));
            }
            if retry {
                let result = if matches!(session.settings, Settings::Ssh { .. }) {
                    self.as_mut().replace_ssh_terminal(&id, &session)
                } else {
                    self.as_mut().drop_connection_grants(&id);
                    // Through an SSH gateway, its port this time; a gateway not ready
                    // yet fails this try, and the scheduler tries again.
                    let route = match self.as_mut().rdp_gateway_route(&id) {
                        Ok(None) => Ok(Value::Null),
                        Ok(Some(port)) if cfg!(windows) => {
                            Ok(json!({"host":"127.0.0.1","port":port}))
                        }
                        Ok(Some(port)) => Ok(
                            json!({"proxy":{"kind":"socks5","host":"127.0.0.1","port":port,"username":""}}),
                        ),
                        Err((error, _)) => Err(error),
                    };
                    let runtime = &self.rust().reconnects[&id];
                    if runtime.username.is_empty() || runtime.password.is_empty() {
                        Err("Use Reconnect to enter the account again.".into())
                    } else if let Err(error) = route {
                        Err(error)
                    } else {
                        let mut request = json!({"id":id,"username":runtime.username});
                        if let Ok(route @ Value::Object(_)) = route {
                            request["route"] = route;
                        }
                        let s: Value = serde_json::from_str(
                            &qobject::native_rdp_action(
                                &QString::from("connect"),
                                &QString::from(request.to_string().as_str()),
                                &QString::from(runtime.password.as_str()),
                            )
                            .to_string(),
                        )
                        .unwrap_or_default();
                        if s["ok"] == true {
                            Ok(())
                        } else {
                            Err(s["error"].as_str().unwrap_or("Reconnect failed.").into())
                        }
                    }
                };
                if let Err(e) = result {
                    self.as_mut().set_notice(QString::from(&e));
                    if matches!(session.settings, Settings::Rdp { .. })
                        && self.rust().reconnects[&id].password.is_empty()
                    {
                        self.as_mut()
                            .rust_mut()
                            .reconnects
                            .get_mut(&id)
                            .unwrap()
                            .state
                            .stop();
                    }
                }
            }
            let runtime = &self.rust().reconnects[&id];
            let s = &runtime.state;
            let retry = Retry::new(session.reconnect.enabled, s);
            let mut state = json!(retry);
            state["seconds"] = json!(s.due_ms.map(|due| due.saturating_sub(now).div_ceil(1000)));
            // Milliseconds left, so a check can tell when the next attempt is due however late it looks.
            state["due_in_ms"] = json!(s.due_ms.map(|due| due.saturating_sub(now)));
            // The same steady clock, read now: a check times the wait with it, not with the wall clock,
            // which can jump (WSL's moved by seconds).
            state["clock_ms"] = json!(now);
            state["armed"] = json!(s.armed);
            // Typing in a signed-in SSH tab that nothing came back for.
            state["no_reply"] = json!(self.rust().live.no_reply(&id));
            if let Some((phase, connection_generation)) = desktop_connection {
                desktop_connections.insert(
                    id.clone(),
                    Connection {
                        tab_id: id.clone(),
                        protocol: "rdp".into(),
                        phase,
                        connection_generation,
                        retry: Some(retry),
                    },
                );
            }
            states.insert(id, state);
        }
        if self.rust().agent_bridge.is_some() {
            self.as_mut()
                .rust_mut()
                .live
                .observe_connections(desktop_connections);
        }
        // What audited sessions do, written as their choices ask.
        self.as_mut().observe_audit();
        self.as_mut().pump_agents();
        if !self.global_agent_enabled()
            && self
                .rust()
                .live
                .grants()
                .as_array()
                .is_some_and(|g| g.is_empty())
        {
            self.as_mut().rust_mut().agent_bridge = None;
        }
        QString::from(Value::Object(states).to_string().as_str())
    }
}
