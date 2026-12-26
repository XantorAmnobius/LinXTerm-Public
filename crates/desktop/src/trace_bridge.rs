//! Recording a trace from the window: Help › Record a trace, the status bar's
//! Tracing button, and agents' start_trace and stop_trace. See `linxterm_core::trace` for what a
//! trace holds; this side adds the window's own details and its tabs' states.
use super::*;
use linxterm_core::trace::{self, Kind, Process};
use serde_json::{json, Value};

/// What this run found of a trace as it started, for the window to say once.
static AT_START: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);
const SAVED_AT_EXIT: &str = "saved-at-exit.txt";

/// This run joined a trace that was recording.
pub fn trace_resumed(resumed: trace::Resumed) {
    *AT_START.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(json!({"unclean":resumed.unclean,"keep_after_restart":resumed.keep_after_restart}));
}

/// Closing LinXTerm saved the trace: the next run says where.
pub fn trace_saved_at_exit(data: &std::path::Path, path: &std::path::Path) {
    if let Some(name) = path.file_name() {
        let _ = std::fs::write(
            data.join(trace::FOLDER).join(SAVED_AT_EXIT),
            name.to_string_lossy().as_bytes(),
        );
    }
}

/// How often the saved details are noted again as private, for sessions added while it records.
const KNOW_EVERY: std::time::Duration = std::time::Duration::from_secs(20);
/// The most of each file a review shows.
const REVIEW_BYTES: usize = 512 * 1024;

impl qobject::SessionManager {
    pub(super) fn data_folder(&self) -> Result<std::path::PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
            .ok_or_else(|| "Application data is unavailable.".to_string())
    }

    /// Notes every saved detail as private: sessions, shared lists, VPNs, folders, workspace.
    pub(super) fn trace_know(mut self: Pin<&mut Self>) {
        if !trace::enabled() {
            return;
        }
        trace::know_json(&serde_json::to_value(&self.rust().store).unwrap_or_default());
        trace::know_json(&serde_json::to_value(&self.rust().shared_sessions).unwrap_or_default());
        trace::know_json(
            &json!({"folders":serde_json::to_value(&self.rust().workspace.folders).unwrap_or_default(),
            "macros":serde_json::to_value(&self.rust().workspace.macros).unwrap_or_default()}),
        );
        if let Ok(path) = self.as_ref().vpn_path() {
            if let Ok(profiles) = linxterm_core::vpn::Profiles::load(&path) {
                trace::know_json(&serde_json::to_value(&profiles).unwrap_or_default());
            }
        }
        for (_, session) in self.rust().desktops.values() {
            trace::know_json(&serde_json::to_value(session).unwrap_or_default());
        }
        for session in self.rust().origins.values().flatten() {
            trace::know_json(&serde_json::to_value(session).unwrap_or_default());
        }
        self.as_mut().rust_mut().trace_known_at = Some(std::time::Instant::now());
    }

    /// The window's details beside the events: versions, system, sessions by kind, and settings.
    pub(super) fn trace_details(mut self: Pin<&mut Self>) {
        if !trace::enabled() {
            return;
        }
        self.as_mut().trace_know();
        let system: Value =
            serde_json::from_str(&qobject::trace_system().to_string()).unwrap_or_default();
        let mut kinds = std::collections::BTreeMap::<String, u64>::new();
        for session in &self.rust().store.sessions {
            let kind = serde_json::to_value(&session.settings)
                .ok()
                .and_then(|v| v["protocol"].as_str().map(String::from))
                .unwrap_or_else(|| "other".into());
            *kinds.entry(kind.to_lowercase()).or_default() += 1;
        }
        let about = json!({
            "linxterm": linxterm_core::package_version().unwrap_or_else(|| "development build".into()),
            "built_for": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            "system": system,
            "sessions": {"saved": self.rust().store.sessions.len(), "by_kind": kinds,
                "shared": self.rust().shared_sessions.len(), "folders": self.rust().workspace.folders.len()},
            "open_tabs": self.rust().terminals.len() + self.rust().desktops.len(),
            "agents": {"connected": self.rust().agent_bridge.is_some()},
        });
        trace::write_details("about.json", &about, false);
        trace::write_details(
            "settings.json",
            &serde_json::to_value(&self.rust().workspace.preferences).unwrap_or_default(),
            true,
        );
    }

    /// Each tab's state, written when it changes: its kind, whether it runs and signed in, how it
    /// ended. A tab is named by its label only.
    pub(super) fn trace_tabs(mut self: Pin<&mut Self>) {
        let mut now = BTreeMap::new();
        for (id, (_, protocol, terminal)) in self.rust().terminals.iter() {
            let signed_in = self
                .rust()
                .ssh_auth
                .get(id)
                .map(|b| b.status().authenticated);
            let state = json!({"protocol":protocol,"ended":terminal.ended,"exit_code":terminal.exit_code,
                "signed_in":signed_in,"files":self.rust().files.contains_key(id)});
            now.insert(id.clone(), state);
        }
        let desktops: Vec<String> = self.rust().desktops.keys().cloned().collect();
        for id in desktops {
            // The remote desktop's own state, as the RDP control reports it.
            let status = self
                .native_desktop("status", &id, json!({}))
                .unwrap_or_default();
            now.insert(
                id.clone(),
                json!({"protocol":"rdp","state":status["state"],"visible":status["visible"],
                    "width":status["frame_width"],"height":status["frame_height"],
                    "files":self.rust().files.contains_key(&id)}),
            );
        }
        for id in self.rust().vnc_tabs.keys() {
            now.insert(id.clone(), json!({"protocol":"vnc"}));
        }
        let before = std::mem::take(&mut self.as_mut().rust_mut().trace_tabs);
        let mut after = BTreeMap::new();
        for (id, state) in now {
            let text = state.to_string();
            if before.get(&id) != Some(&text) {
                let mut fields = state.clone();
                fields["tab"] = json!(trace::label(Kind::Name, &id));
                fields["new"] = json!(!before.contains_key(&id));
                trace::event("tab", "state", fields);
            }
            after.insert(id, text);
        }
        for id in before.keys().filter(|id| !after.contains_key(*id)) {
            trace::event("tab", "closed", json!({"tab":trace::label(Kind::Name, id)}));
        }
        self.as_mut().rust_mut().trace_tabs = after;
    }

    pub(super) fn trace_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let data = self.as_ref().data_folder()?;
        match action {
            "trace_status" => {
                let mut status = trace::status(&data);
                status["folder"] = json!(data.join(trace::FOLDER).display().to_string());
                Ok(status)
            }
            "trace_start" => {
                let keep = payload.get("keep_after_restart").and_then(Value::as_bool) == Some(true);
                let status = trace::start(&data, keep, Process::Window)?;
                qobject::set_qt_trace(true);
                self.as_mut().rust_mut().trace_tabs.clear();
                self.as_mut().trace_details();
                self.as_mut().trace_tabs();
                Ok(status)
            }
            "trace_stop" => {
                qobject::set_qt_trace(false);
                let path = trace::stop(&data)?;
                self.as_mut().rust_mut().trace_tabs.clear();
                Ok(
                    json!({"name":path.file_name().map(|n| n.to_string_lossy().to_string()),
                    "path":path.display().to_string()}),
                )
            }
            // Said once as the window opens: a trace this run joined, or one saved as LinXTerm closed.
            "trace_start_note" => {
                let resumed = AT_START.lock().unwrap_or_else(|e| e.into_inner()).take();
                let marker = data.join(trace::FOLDER).join(SAVED_AT_EXIT);
                let saved = std::fs::read_to_string(&marker).ok();
                if saved.is_some() {
                    let _ = std::fs::remove_file(&marker);
                }
                Ok(json!({"resumed":resumed,"saved_at_exit":saved.map(|s| s.trim().to_string())}))
            }
            // A trace this run joined as it started: Qt's messages and the details again.
            "trace_resumed" => {
                if trace::enabled() {
                    qobject::set_qt_trace(true);
                    self.as_mut().trace_details();
                }
                Ok(json!(trace::enabled()))
            }
            "trace_review" => trace::review(&data, name(payload)?, REVIEW_BYTES),
            "trace_delete" => {
                trace::delete_saved(&data, name(payload)?)?;
                Ok(Value::Null)
            }
            // The issue page with the version and system filled in; the person attaches the file.
            "trace_report" => {
                let saved = name(payload).unwrap_or("");
                let version =
                    linxterm_core::package_version().unwrap_or_else(|| "development build".into());
                let system = serde_json::from_str::<Value>(&qobject::trace_system().to_string())
                    .ok()
                    .and_then(|s| s["product"].as_str().map(String::from))
                    .unwrap_or_default();
                let body = format!(
                    "What happened:\n\n\nWhat you did before it happened, step by step:\n1. \n\n\
                     What you expected instead:\n\n\nLinXTerm {version} on {system}\n{}",
                    if saved.is_empty() {
                        String::new()
                    } else {
                        format!("Trace: {saved} (attach the file to this report)\n")
                    }
                );
                let page = self.rust().workspace.preferences.report_page.clone();
                Ok(json!(trace::report_address(&page, "Problem: ", &body)))
            }
            // An event from the window: a notice shown, a menu chosen, a pane, a pause.
            "trace_note" => {
                let category = word(payload, "category")?;
                let event = word(payload, "event")?;
                let fields = payload.get("fields").cloned().unwrap_or(json!({}));
                trace::event(category, event, fields);
                Ok(Value::Null)
            }
            // Four times a second while recording: Qt's messages, pauses and the tabs.
            "trace_tick" => {
                if !trace::enabled() {
                    qobject::set_qt_trace(false);
                    return Ok(json!({"recording":false}));
                }
                let messages: Value =
                    serde_json::from_str(&qobject::take_qt_messages().to_string())
                        .unwrap_or_default();
                for message in messages.as_array().into_iter().flatten() {
                    trace::event("qt", "message", message.clone());
                }
                if let Some(gap) = payload.get("gap_ms").and_then(Value::as_u64) {
                    if gap >= 1000 {
                        trace::event("ui", "paused", json!({"ms":gap}));
                    }
                }
                if self
                    .rust()
                    .trace_known_at
                    .is_none_or(|at| at.elapsed() >= KNOW_EVERY)
                {
                    self.as_mut().trace_know();
                }
                self.as_mut().trace_tabs();
                Ok(json!({"recording":true}))
            }
            _ => Err("Unknown trace action.".into()),
        }
    }
}

fn name(payload: &Value) -> Result<&str, String> {
    payload
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Choose a saved trace.".to_string())
}

/// A category or event name from the window: LinXTerm's own words only.
fn word<'a>(payload: &'a Value, key: &str) -> Result<&'a str, String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .filter(|w| {
            !w.is_empty() && w.len() <= 40 && w.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        })
        .ok_or_else(|| format!("Give the trace note's {key} in lower case."))
}
