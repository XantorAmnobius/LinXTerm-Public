//! Database tabs: one connection each, kept by tab, and the actions the tab's view uses. Results
//! are handed to the window a page at a time.
use super::*;
use linxterm_core::database::{DbConnection, Request};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};

struct DatabaseTab {
    connection: Arc<DbConnection>,
    _log: std::sync::mpsc::SyncSender<Vec<u8>>,
}

static DATABASES: LazyLock<Mutex<BTreeMap<String, DatabaseTab>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn connection(id: &str) -> Option<Arc<DbConnection>> {
    DATABASES
        .lock()
        .ok()?
        .get(id)
        .map(|tab| tab.connection.clone())
}

/// A Database tab's connection, for agents' tools.
pub(super) fn database_connection(id: &str) -> Option<Arc<DbConnection>> {
    connection(id)
}

/// Every open Database tab and its connection, for agents' tools.
pub(super) fn database_tabs() -> Vec<(String, Arc<DbConnection>)> {
    DATABASES
        .lock()
        .map(|tabs| {
            tabs.iter()
                .map(|(id, tab)| (id.clone(), tab.connection.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// The most rows the window takes at once.
const MOST_PAGE: usize = 2000;

/// The column to sort by and whether downwards, from the window's request.
fn sort_of(value: &Value) -> Option<(usize, bool)> {
    let column = value["sort"].as_i64().filter(|c| *c >= 0)? as usize;
    Some((column, value["descending"].as_bool().unwrap_or(false)))
}

impl qobject::SessionManager {
    pub(super) fn start_database(
        self: Pin<&mut Self>,
        key: &str,
        session: &Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
    ) -> Result<(), String> {
        let _ = log.try_send(
            format!(
                "{} — {}\r\n",
                session.name,
                match &session.settings {
                    Settings::Database { engine, .. } => linxterm_core::database::ENGINES
                        .iter()
                        .find(|e| e.0 == engine)
                        .map_or(engine.as_str(), |e| e.1)
                        .to_string(),
                    _ => String::new(),
                }
            )
            .into_bytes(),
        );
        // Through a saved SSH session when the session names one.
        let tunnel = match &session.settings {
            Settings::Database { tunnel, .. } if !tunnel.is_empty() => {
                let ssh = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .find(|s| s.id == *tunnel && matches!(s.settings, Settings::Ssh { .. }))
                    .cloned()
                    .ok_or("The SSH session this session goes through is no longer saved.")?;
                let ssh = self.vpn_route(ssh)?;
                Some((ssh, None))
            }
            _ => None,
        };
        let opened = Arc::new(DbConnection::connect(session, None, tunnel)?);
        if let Ok(mut tabs) = DATABASES.lock() {
            tabs.insert(
                key.to_string(),
                DatabaseTab {
                    connection: opened,
                    _log: log,
                },
            );
        }
        Ok(())
    }
    pub(super) fn stop_database(self: Pin<&mut Self>, key: &str) {
        let removed = DATABASES.lock().ok().and_then(|mut tabs| tabs.remove(key));
        if let Some(tab) = removed {
            tab.connection.disconnect();
        }
    }
    pub(super) fn stop_all_databases(self: Pin<&mut Self>) {
        let removed = DATABASES.lock().map(|mut tabs| std::mem::take(&mut *tabs));
        if let Ok(tabs) = removed {
            for tab in tabs.values() {
                tab.connection.disconnect();
            }
        }
    }
    pub fn database_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
        secret: &QString,
    ) -> QString {
        let result = (|| -> Result<Value, String> {
            let value: Value =
                serde_json::from_str(&payload.to_string()).map_err(|e| e.to_string())?;
            let id = value["id"]
                .as_str()
                .ok_or("Choose a Database tab.")?
                .to_string();
            if command.to_string() == "connect" {
                // Again, after a disconnect or a failure, with the tab's own session.
                let session = self
                    .rust()
                    .origins
                    .get(&id)
                    .cloned()
                    .flatten()
                    .ok_or("This tab has no saved Database session.")?;
                let log = DATABASES
                    .lock()
                    .ok()
                    .and_then(|tabs| tabs.get(&id).map(|t| t._log.clone()))
                    .ok_or("This Database tab has closed.")?;
                self.as_mut().stop_database(&id);
                self.as_mut().start_database(&id, &session, log)?;
                return Ok(json!({"ok":true}));
            }
            let connection = connection(&id).ok_or("This Database tab has closed.")?;
            match command.to_string().as_str() {
                "status" => {}
                "respond" => connection.respond(
                    value["challenge"]
                        .as_u64()
                        .ok_or("Answer the question asked.")?,
                    zeroize::Zeroizing::new(secret.to_string()),
                )?,
                "submit" => {
                    let request: Request = serde_json::from_value(value["request"].clone())
                        .map_err(|e| format!("That request cannot be made: {e}"))?;
                    return Ok(json!({"ok":true,"job":connection.submit(request)?}));
                }
                "job" => {
                    let id = value["job"].as_u64().ok_or("Choose a request.")?;
                    let job = connection.job(id).ok_or("That request is gone.")?;
                    return Ok(json!({"ok":true,"job":job}));
                }
                "children" => {
                    let job = value["job"].as_u64().ok_or("Choose a request.")?;
                    let nodes = connection.children(job).ok_or("That listing is gone.")?;
                    return Ok(json!({"ok":true,"nodes":nodes.as_ref()}));
                }
                "result" => {
                    let job = value["job"].as_u64().ok_or("Choose a request.")?;
                    let result = connection.result(job).ok_or("Those results are gone.")?;
                    let set = value["set"].as_u64().unwrap_or(0) as usize;
                    let offset = value["offset"].as_u64().unwrap_or(0) as usize;
                    let limit = (value["limit"].as_u64().unwrap_or(500) as usize).min(MOST_PAGE);
                    let filter = value["filter"].as_str().unwrap_or("");
                    let order = result
                        .sets
                        .get(set)
                        .map(|s| linxterm_core::database::view::rows(s, sort_of(&value), filter))
                        .unwrap_or_default();
                    let sets: Vec<Value> = result
                        .sets
                        .iter()
                        .map(|s| {
                            json!({"columns":s.columns.len(),"rows":s.rows.len(),"affected":s.affected,"truncated":s.truncated})
                        })
                        .collect();
                    let chosen = result.sets.get(set);
                    return Ok(json!({
                        "ok":true,
                        "elapsed_ms":result.elapsed_ms,
                        "messages":result.messages,
                        "sets":sets,
                        "set":set,
                        "columns":chosen.map(|s| s.columns.clone()).unwrap_or_default(),
                        "offset":offset,
                        "rows":chosen.map(|s| order.iter().skip(offset).take(limit).filter_map(|&i| s.rows.get(i).cloned()).collect::<Vec<_>>()).unwrap_or_default(),
                        "indices":order.iter().skip(offset).take(limit).collect::<Vec<_>>(),
                        "shown":order.len(),
                        "total":chosen.map_or(0, |s| s.rows.len()),
                    }));
                }
                // The rows shown, or those chosen, as text for the clipboard or a file.
                "export" | "copy" => {
                    use linxterm_core::database::view;
                    let job = value["job"].as_u64().ok_or("Choose a request.")?;
                    let result = connection.result(job).ok_or("Those results are gone.")?;
                    let set = result
                        .sets
                        .get(value["set"].as_u64().unwrap_or(0) as usize)
                        .ok_or("That result is gone.")?;
                    let format = view::Format::named(value["format"].as_str().unwrap_or("tsv"))
                        .ok_or("Choose CSV, tab-separated text or JSON.")?;
                    let order = match value["rows"].as_array() {
                        Some(chosen) => chosen
                            .iter()
                            .filter_map(|v| v.as_u64().map(|n| n as usize))
                            .filter(|&n| n < set.rows.len())
                            .collect(),
                        None => {
                            view::rows(set, sort_of(&value), value["filter"].as_str().unwrap_or(""))
                        }
                    };
                    let headers = value["headers"].as_bool().unwrap_or(true);
                    if command.to_string() == "copy" {
                        let text = view::write(set, Some(&order), format, headers, false);
                        return Ok(json!({"ok":true,"text":text,"rows":order.len()}));
                    }
                    let path = PathBuf::from(value["path"].as_str().ok_or("Choose a file.")?);
                    if !path.is_absolute() {
                        return Err("Choose a file by its full path.".into());
                    }
                    let text = view::write(set, Some(&order), format, headers, true);
                    std::fs::write(&path, text.as_bytes())
                        .map_err(|e| format!("The file could not be written: {e}"))?;
                    return Ok(json!({"ok":true,"rows":order.len(),"path":path.to_string_lossy()}));
                }
                // An object read by a job, what a change will run, the changes made
                // from the tab, and what this engine's objects can be edited for.
                "object" => {
                    let job = value["job"].as_u64().ok_or("Choose a request.")?;
                    let object = connection
                        .object(job)
                        .ok_or("That object is gone; open it again.")?;
                    return Ok(json!({"ok":true,"object":object.as_ref()}));
                }
                "plan" => {
                    let request: Request = serde_json::from_value(value["request"].clone())
                        .map_err(|e| format!("That change cannot be made: {e}"))?;
                    return Ok(json!({"ok":true,"plan":connection.plan(&request)?}));
                }
                "changes" => {
                    return Ok(json!({"ok":true,"changes":connection.changes()}));
                }
                // The statement that reads a table for editing its rows.
                "rows_select" => {
                    use linxterm_core::database::{objects, rows};
                    let engine = connection.snapshot().engine;
                    let path: Vec<String> = serde_json::from_value(value["path"].clone())
                        .map_err(|_| "Choose a table in the tree.".to_string())?;
                    let design: objects::TableDesign =
                        serde_json::from_value(value["design"].clone())
                            .map_err(|_| "Read the table's design first.".to_string())?;
                    let limit = value["limit"].as_u64().unwrap_or(1000).clamp(1, 10_000) as usize;
                    let place = objects::place(&engine, &path)?;
                    return Ok(
                        json!({"ok":true,"sql":rows::select_rows(&engine, &place, &design, limit)?}),
                    );
                }
                "editing" => {
                    use linxterm_core::database::objects;
                    let engine = connection.snapshot().engine;
                    let readable: Vec<&str> = [
                        "procedure",
                        "function",
                        "view",
                        "trigger",
                        "package",
                        "table",
                        "sequence",
                        "index",
                    ]
                    .into_iter()
                    .filter(|k| objects::readable(&engine, k))
                    .collect();
                    return Ok(
                        json!({"ok":true,"code":objects::code_kinds(&engine),"tables":objects::designs_tables(&engine),
                        "readable":readable,"later":if readable.is_empty() {objects::not_yet(&engine)} else {String::new()}}),
                    );
                }
                "classify" => {
                    let sql = value["sql"].as_str().unwrap_or("");
                    return Ok(
                        json!({"ok":true,"changes":linxterm_core::database::sql::changes_data(&connection.snapshot().engine, sql)}),
                    );
                }
                "cancel" => connection.cancel(),
                "disconnect" => connection.disconnect(),
                _ => return Err("Unknown Database action.".into()),
            }
            let mut snapshot =
                serde_json::to_value(connection.snapshot()).map_err(|e| e.to_string())?;
            snapshot["ok"] = json!(true);
            Ok(snapshot)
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
