//! How Database tabs show things: the preferences, and a table's script opened in
//! the program chosen for it.
use super::qobject;
use cxx_qt::CxxQtType;
use linxterm_core::database_prefs::{self, DatabaseView};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::pin::Pin;

impl qobject::SessionManager {
    fn dbview_directory(&self) -> Result<PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "Application data is unavailable.".to_string())
    }
    pub(super) fn dbview_action(
        self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let dir = self.dbview_directory()?;
        match action {
            "dbview_get" => Ok(json!(DatabaseView::load(&dir).unwrap_or_default())),
            "dbview_set" => {
                let mut value: Value =
                    serde_json::to_value(DatabaseView::load(&dir).unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                // Only what is given changes.
                if let (Some(into), Some(from)) = (
                    value.as_object_mut(),
                    payload.get("change").and_then(Value::as_object),
                ) {
                    for (key, item) in from {
                        if key == "format" {
                            continue;
                        }
                        into.insert(key.clone(), item.clone());
                    }
                }
                let view: DatabaseView =
                    serde_json::from_value(value).map_err(|e| e.to_string())?;
                view.save(&dir)?;
                Ok(json!(view))
            }
            // A table's script, written to a file of LinXTerm's and opened in the program chosen, or the
            // system's own program for .sql files when none is. The program is run with the file as its
            // one argument, never through a shell.
            "dbview_open_script" => {
                let view = DatabaseView::load(&dir).unwrap_or_default();
                let sql = payload.get("sql").and_then(Value::as_str).unwrap_or("");
                let name = payload
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("query");
                if sql.is_empty() || sql.len() > 1_000_000 {
                    return Err("There is no script to open.".into());
                }
                let folder = dir.join("scripts");
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                let file = folder.join(database_prefs::script_name(name));
                linxterm_core::workspace::write_text(&file, sql)?;
                if view.program.trim().is_empty() {
                    return Ok(json!({"file":file.to_string_lossy(),"system":true}));
                }
                let mut program = std::process::Command::new(view.program.trim());
                linxterm_core::own_environment::give_back(&mut program);
                program
                    .arg(&file)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|e| format!("{} could not be started: {e}", view.program.trim()))?;
                Ok(json!({"file":file.to_string_lossy(),"system":false}))
            }
            _ => Err("This is not a database view setting.".into()),
        }
    }
}
