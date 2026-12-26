//! Auditing sessions in the window: each tick's look at the tabs, agents' actions,
//! a session's choices in its settings, and the record read back, checked and exported.
use super::qobject;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use linxterm_core::audit::{self, Choice, Settings};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::pin::Pin;

impl qobject::SessionManager {
    fn audit_directory(&self) -> Option<PathBuf> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
    }
    pub(super) fn observe_audit(mut self: Pin<&mut Self>) {
        let Some(dir) = self.audit_directory() else {
            return;
        };
        let now = linxterm_core::app_lock::now();
        let state = &mut *self.as_mut().rust_mut();
        state.auditor.observe(&dir, &mut state.live, now);
        if let Some(trouble) = state.auditor.trouble() {
            self.as_mut().set_notice(QString::from(&trouble));
        }
    }
    pub(super) fn audit_agent(
        mut self: Pin<&mut Self>,
        operation: &str,
        arguments: &Value,
        outcome: &Result<Value, String>,
    ) {
        let Some(dir) = self.audit_directory() else {
            return;
        };
        let Some(tab) = ["terminal_id", "desktop_id", "tab_id", "id"]
            .iter()
            .find_map(|k| arguments.get(*k).and_then(Value::as_str))
            .map(String::from)
        else {
            return;
        };
        let state = &mut *self.as_mut().rust_mut();
        state.auditor.note_agent(
            &dir,
            &state.live,
            &tab,
            operation,
            outcome,
            linxterm_core::app_lock::now(),
        );
    }
    pub(super) fn audit_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let dir = self
            .audit_directory()
            .ok_or("Application data is unavailable.")?;
        let text = |key: &str| {
            payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let id = text("id");
        match action {
            "audit_get" => Ok(json!(Settings::load(&dir)?.get(&id))),
            "audit_set" => {
                if !self.rust().store.sessions.iter().any(|s| s.id == id) {
                    return Err("Choose a saved session.".into());
                }
                let choice: Choice =
                    serde_json::from_value(payload["choice"].clone()).map_err(|e| e.to_string())?;
                let mut settings = Settings::load(&dir)?;
                settings.set(&id, choice)?;
                settings.save(&dir)?;
                self.as_mut().rust_mut().auditor.reload(&dir);
                Ok(json!(settings.get(&id)))
            }
            // Sessions with a record or with auditing chosen, by name.
            "audit_sessions" => {
                let settings = Settings::load(&dir)?;
                let listed: Vec<Value> = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .filter(|s| settings.sessions.contains_key(&s.id) || !audit::days(&dir, &s.id).is_empty())
                    .map(|s| json!({"id":s.id,"name":s.name,"host":s.host,"choice":settings.get(&s.id),"days":audit::days(&dir, &s.id)}))
                    .collect();
                Ok(json!(listed))
            }
            "audit_read" => {
                let events = audit::read(&dir, &id, &text("day"), 5000)?;
                let path = audit::session_folder(&dir, &id)
                    .ok_or("Choose a saved session.")?
                    .join(format!("{}.jsonl", text("day")));
                let verified = match audit::verify(&path) {
                    Ok(lines) => json!({"intact":true,"lines":lines}),
                    Err(line) => json!({"intact":false,"line":line}),
                };
                Ok(json!({"events":events,"verified":verified}))
            }
            // A transcript the record names: only from the record's own folder, at most 2 MiB.
            "audit_transcript" => {
                let folder = audit::session_folder(&dir, &id)
                    .ok_or("Choose a saved session.")?
                    .join("transcripts");
                let path = PathBuf::from(text("path"));
                let inside = path
                    .canonicalize()
                    .ok()
                    .zip(folder.canonicalize().ok())
                    .is_some_and(|(p, f)| p.starts_with(f));
                if !inside {
                    return Err("That is not one of this session's transcripts.".into());
                }
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                let cut = bytes.len() > 2 * 1024 * 1024;
                let shown = &bytes[bytes.len().saturating_sub(2 * 1024 * 1024)..];
                Ok(json!({"text":String::from_utf8_lossy(shown),"cut":cut}))
            }
            "audit_export" => {
                let events = audit::read(&dir, &id, &text("day"), 1_000_000)?;
                let out = if text("format") == "csv" {
                    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                    let mut csv = String::from("Time (UTC),Kind,Tab,Detail\n");
                    for e in &events {
                        let at = e["at"].as_u64().unwrap_or(0);
                        csv.push_str(&format!(
                            "{}T{:02}:{:02}:{:02}Z,{},{},{}\n",
                            audit::day(at),
                            at % 86_400 / 3600,
                            at % 3600 / 60,
                            at % 60,
                            quote(e["kind"].as_str().unwrap_or("")),
                            quote(e["tab"].as_str().unwrap_or("")),
                            quote(e["detail"].as_str().unwrap_or(""))
                        ));
                    }
                    csv
                } else {
                    events
                        .iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                        + "\n"
                };
                linxterm_core::workspace::write_text(&PathBuf::from(text("path")), &out)?;
                Ok(json!({"events":events.len()}))
            }
            _ => Err("This is not an audit action.".into()),
        }
    }
}
