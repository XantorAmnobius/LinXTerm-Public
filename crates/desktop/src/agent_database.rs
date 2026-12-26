//! Agents' use of the Database tabs the window has connected. The window owns each connection: an
//! agent never connects, signs in, answers the tab's questions or disconnects one. Reading needs
//! global agent access; anything that may change data, and stopping a query, need its input too.
//! The MCP adapter judges a script by the owner's approval list before it reaches the window.
use super::*;
use linxterm_core::database::{sql, Request};
use serde_json::{json, Value};

/// The most rows an agent reads at once, and the longest cell it is given.
const MOST_ROWS: usize = 200;
const MOST_CELL: usize = 4096;

fn cut(text: &str) -> String {
    if text.len() <= MOST_CELL {
        return text.to_string();
    }
    let mut end = MOST_CELL;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} bytes in all)", &text[..end], text.len())
}

impl qobject::SessionManager {
    /// The session a Database tab was opened from: its engine, host and whether it is read-only or
    /// Production.
    fn database_origin(&self, id: &str) -> Value {
        match self.rust().origins.get(id).and_then(|o| o.as_ref()) {
            Some(Session {
                name,
                host,
                settings:
                    Settings::Database {
                        engine,
                        read_only,
                        production,
                        ..
                    },
                ..
            }) => {
                json!({"name":name,"engine":engine,"host":if engine == "sqlite" {"localhost"} else {host.as_str()},
                "read_only":read_only,"production":production})
            }
            _ => json!({}),
        }
    }

    pub(super) fn database_operation(
        mut self: Pin<&mut Self>,
        operation: &str,
        a: &Value,
    ) -> Result<Value, String> {
        let input = self
            .rust()
            .live
            .desktop_permission()
            .ok_or("Enable global agent access in the window to share its Database tabs.")?;
        if operation == "database_list" {
            let tabs: Vec<Value> = super::database_bridge::database_tabs()
                .into_iter()
                .map(|(id, connection)| {
                    let s = connection.snapshot();
                    let mut tab = self.database_origin(&id);
                    tab["tab_id"] = json!(id);
                    tab["phase"] = json!(s.phase);
                    tab["database"] = json!(s.database);
                    tab["user"] = json!(s.user);
                    tab["busy"] = json!(s.job.state == "running");
                    tab
                })
                .collect();
            return Ok(
                json!({"tabs":tabs,"changes_allowed":input,"connection_lifecycle":false,
                "scope":"Database tabs the LinXTerm window has connected. The window connects, signs in and disconnects them.",
                "untrusted":true}),
            );
        }
        let id = a["tab_id"]
            .as_str()
            .ok_or("Choose a tab_id from list_gui_databases.")?
            .to_string();
        let connection = super::database_bridge::database_connection(&id).ok_or(
            "That Database tab is not open. A person opens and connects it in the LinXTerm window.",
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
            "database_status" => {
                let s = connection.snapshot();
                let mut value = self.database_origin(&id);
                value["tab_id"] = json!(id);
                value["phase"] = json!(s.phase);
                value["message"] = json!(s.message);
                value["server"] = json!(s.server);
                value["database"] = json!(s.database);
                value["user"] = json!(s.user);
                value["security"] = json!(s.security);
                value["in_transaction"] = json!(s.in_transaction);
                // The tab's own questions are a person's to answer: only their kind is told.
                value["waiting_for_person"] = json!(s.challenge.as_ref().map(|c| c.kind.clone()));
                value["job"] = json!({"id":s.job.id,"kind":s.job.kind,"state":s.job.state,"message":s.job.message});
                value["untrusted"] = json!(true);
                return Ok(value);
            }
            "database_submit" => {
                let mut request: Request = serde_json::from_value(a["request"].clone())
                    .map_err(|e| format!("Check the request: {e}"))?;
                match &mut request {
                    Request::Query {
                        sql: text,
                        begin,
                        reading,
                        ..
                    } => {
                        // What is taken for reading is run as reading, whatever was asked.
                        *reading =
                            !*begin && !sql::needs_input(&connection.snapshot().engine, text);
                        if !*reading {
                            needs_input("A script that may change data or a transaction")?
                        }
                    }
                    Request::Transaction { .. } => needs_input("Ending a transaction")?,
                    request if request.changes_objects() => needs_input("Changing an object")?,
                    _ => {}
                }
                let job = connection.submit(request)?;
                json!({"tab_id":id,"job_id":job})
            }
            "database_children" => {
                let job = a["job_id"].as_u64().ok_or("Choose a job_id.")?;
                let nodes = connection
                    .children(job)
                    .ok_or("This job's objects are not available; ask for them again.")?;
                let shown: Vec<Value> = nodes
                    .iter()
                    .take(2000)
                    .map(|n| json!({"kind":n.kind,"name":n.name,"path":n.path,"has_children":n.has_children,"detail":n.detail}))
                    .collect();
                return Ok(
                    json!({"tab_id":id,"job_id":job,"objects":shown,"total":nodes.len(),"untrusted":true}),
                );
            }
            "database_result" => {
                let job = a["job_id"].as_u64().ok_or("Choose a job_id.")?;
                let result = connection
                    .result(job)
                    .ok_or("This job's results are not available; the tab keeps the last four.")?;
                let index = a["result"].as_u64().unwrap_or(0) as usize;
                let offset = a["offset"].as_u64().unwrap_or(0) as usize;
                let limit = (a["limit"].as_u64().unwrap_or(100) as usize).clamp(1, MOST_ROWS);
                let sets: Vec<Value> = result
                    .sets
                    .iter()
                    .map(|s| json!({"columns":s.columns.len(),"rows":s.rows.len(),"affected":s.affected,"truncated":s.truncated}))
                    .collect();
                let page = result.sets.get(index).map(|set| {
                    let rows: Vec<Vec<Option<String>>> = set
                        .rows
                        .iter()
                        .skip(offset)
                        .take(limit)
                        .map(|row| row.iter().map(|c| c.as_deref().map(cut)).collect())
                        .collect();
                    let next = (offset + rows.len() < set.rows.len()).then_some(offset + rows.len());
                    json!({"result":index,"columns":set.columns,"rows":rows,"offset":offset,"next_offset":next,
                        "affected":set.affected,"truncated":set.truncated})
                });
                let messages: Vec<String> =
                    result.messages.iter().take(50).map(|m| cut(m)).collect();
                return Ok(
                    json!({"tab_id":id,"job_id":job,"elapsed_ms":result.elapsed_ms,"results":sets,
                    "page":page,"messages":messages,"untrusted":true}),
                );
            }
            // An object read by a job, what a change would run, and the changes made.
            "database_object" => {
                let job = a["job_id"].as_u64().ok_or("Choose a job_id.")?;
                let object = connection
                    .object(job)
                    .ok_or("This job's object is not available; read it again.")?;
                let mut value = serde_json::to_value(object.as_ref()).map_err(|e| e.to_string())?;
                if let Some(text) = value.get("text").and_then(Value::as_str) {
                    if text.len() > 256 * 1024 {
                        value["text"] = json!(format!(
                            "{}… (cut; {} bytes in all)",
                            &text[..text
                                .char_indices()
                                .map(|(i, _)| i)
                                .take_while(|i| *i <= 256 * 1024)
                                .last()
                                .unwrap_or(0)],
                            text.len()
                        ));
                    }
                }
                return Ok(json!({"tab_id":id,"job_id":job,"object":value,"untrusted":true}));
            }
            "database_plan" => {
                let request: Request = serde_json::from_value(a["request"].clone())
                    .map_err(|e| format!("Check the request: {e}"))?;
                return Ok(json!({"tab_id":id,"plan":connection.plan(&request)?,"untrusted":true}));
            }
            "database_changes" => {
                return Ok(json!({"tab_id":id,"changes":connection.changes(),"untrusted":true}));
            }
            "database_cancel" => {
                needs_input("Stopping a query")?;
                connection.cancel();
                json!({"tab_id":id,"cancellation_requested":true})
            }
            _ => return Err("Unsupported Database operation.".into()),
        };
        self.as_mut().rust_mut().live.last_agent_action = format!("Agent database action · {id}");
        Ok(value)
    }
}
