//! Agents' use of the file panels the window has connected: SSH, SFTP and FTP tabs, and RDP tabs
//! through the LinXTerm file helper. The window owns each connection; agents never connect,
//! sign in or disconnect one. Only with global agent access, and changes only with its input.
use super::*;
use linxterm_core::sftp::Operation;
use serde_json::{json, Value};

fn protocol(settings: &Settings) -> &'static str {
    match settings {
        Settings::Ssh { .. } => "ssh",
        Settings::Sftp { .. } => "sftp",
        Settings::Ftp { .. } => "ftp",
        Settings::File { .. } => "file",
        Settings::S3 { .. } => "s3",
        Settings::Rdp { .. } => "rdp",
        _ => "other",
    }
}

impl qobject::SessionManager {
    pub(super) fn files_operation(
        mut self: Pin<&mut Self>,
        operation: &str,
        a: &Value,
    ) -> Result<Value, String> {
        let input = self
            .rust()
            .live
            .desktop_permission()
            .ok_or("Enable global agent access in the GUI to share its file panels.")?;
        if operation == "files_list" {
            let tabs: Vec<_> = self
                .rust()
                .files
                .iter()
                .map(|(id, connection)| {
                    let snapshot = connection.snapshot();
                    // A File tab's second pane is listed as that tab's, marked as the pane.
                    let tab = super::sftp_bridge::origin_tab(id);
                    let origin = self.rust().origins.get(tab).and_then(|o| o.as_ref());
                    json!({"tab_id":id,"name":origin.map(|o| o.name.clone()),"second_pane":tab!=id,
                        "protocol":origin.map(|o| protocol(&o.settings)),
                        "host":snapshot.host,"username":snapshot.username,"phase":snapshot.phase,
                        "path":snapshot.path,"message":snapshot.message})
                })
                .collect();
            return Ok(
                json!({"tabs":tabs,"changes_allowed":input,"connection_lifecycle":false,
                "scope":"File panels the LinXTerm window has connected. The window connects and disconnects them.",
                "untrusted":true}),
            );
        }
        // Reading two folders to compare them changes nothing, so it needs no input permission.
        if operation == "files_compare" {
            return self.files_compare(a);
        }
        let id = a["tab_id"]
            .as_str()
            .ok_or("Choose a tab_id from list_gui_files.")?
            .to_string();
        let connection = self.rust().files.get(&id).ok_or(
            "That tab's file panel is not connected. A person connects it in the LinXTerm window.",
        )?;
        let needs_input = |what: &str| -> Result<(), String> {
            if input {
                Ok(())
            } else {
                Err(format!(
                    "{what} needs input permission in the window's global agent access."
                ))
            }
        };
        let value = match operation {
            // The pane's bookmarks belong to its server and account, so a change shows in every
            // pane on that place. Folder names a person chose, or the server's, are untrusted.
            "files_bookmarks" => {
                let command = match a["action"].as_str().unwrap_or("list") {
                    "list" => "bookmarks",
                    "add" => "bookmark_add",
                    "remove" => "bookmark_remove",
                    _ => return Err("Choose list, add or remove.".into()),
                };
                if command != "bookmarks" {
                    needs_input("Changing bookmarks")?;
                    let path = a["path"].as_str().unwrap_or("");
                    if path.trim().is_empty() || path.chars().count() > 4096 {
                        return Err("Choose the folder's path.".into());
                    }
                    if command == "bookmark_remove" {
                        let listed = self.bookmark_action(&id, "bookmarks", a)?;
                        let known = listed["bookmarks"]
                            .as_array()
                            .is_some_and(|b| b.iter().any(|b| b["path"] == path));
                        if !known {
                            return Err("No bookmark of this pane has that folder.".into());
                        }
                    }
                }
                let mut value = self.bookmark_action(&id, command, a)?;
                if let Some(fields) = value.as_object_mut() {
                    fields.remove("ok");
                }
                value["tab_id"] = json!(id);
                value["untrusted"] = json!(true);
                if command == "bookmarks" {
                    return Ok(value);
                }
                value
            }
            "files_status" => {
                let offset = a["offset"].as_u64().unwrap_or(0).min(u32::MAX as u64) as usize;
                let limit = a["limit"].as_u64().unwrap_or(100).clamp(1, 500) as usize;
                let mut value =
                    linxterm_core::sftp::snapshot_page(connection.snapshot(), offset, limit);
                value["tab_id"] = json!(id);
                value["untrusted"] = json!(true);
                return Ok(value);
            }
            "files_text" => {
                let job = a["job_id"].as_u64().ok_or("Choose a read_text job_id.")?;
                let text = connection
                    .remote_text(job)
                    .ok_or("This job's text is not available; read_text it again.")?;
                let offset = a["offset"].as_u64().unwrap_or(0) as usize;
                let limit = a["limit"].as_u64().unwrap_or(262_144).clamp(1, 262_144) as usize;
                let mut value = linxterm_core::sftp::text_page(&text, offset, limit)?;
                value["language"] = json!(self.editor_language_name(&text.path, &text.text));
                value["untrusted"] = json!(true);
                return Ok(value);
            }
            "files_submit" => {
                let operation: Operation = serde_json::from_value(a["operation"].clone())
                    .map_err(|e| format!("Check the operation: {e}"))?;
                if let Some(why) = operation.refused_to_agents() {
                    return Err(why.into());
                }
                if operation.changes_remote() {
                    needs_input("Changing files")?;
                }
                let job = connection.submit(operation)?;
                json!({"tab_id":id,"job_id":job})
            }
            "files_cancel" => {
                needs_input("Cancelling")?;
                connection.cancel();
                json!({"tab_id":id,"cancellation_requested":true})
            }
            "files_resolve" => {
                needs_input("Answering a conflict")?;
                connection.resolve_conflict(
                    a["request_id"]
                        .as_u64()
                        .ok_or("Invalid file conflict request.")?,
                    serde_json::from_value(a["choice"].clone())
                        .map_err(|_| "Choose skip, replace or cancel.".to_string())?,
                    a["apply_all"].as_bool().unwrap_or(false),
                )?;
                json!({"tab_id":id,"conflict_answered":true})
            }
            _ => return Err("Unsupported file operation.".into()),
        };
        self.as_mut().rust_mut().live.last_agent_action = format!("Agent file action · {id}");
        Ok(value)
    }
}
