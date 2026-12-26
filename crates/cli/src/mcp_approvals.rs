use super::*;
use linxterm_core::approvals::{self, ActionLog, ActionRecord, Decision, Policy, Verdict};

/// Something an agent asked for that is waiting on a person. It runs when `check_approval` hears yes.
pub(super) enum Held {
    Terminal {
        id: String,
        text: Option<String>,
        key: Option<String>,
        bytes: String,
        paste: bool,
    },
    File {
        connection: String,
        operation: Value,
    },
    /// A change to a file panel the window has connected.
    GuiFile {
        tab: String,
        operation: Value,
    },
    /// A script, or the end of a transaction, on a Database tab the window has connected.
    GuiDatabase {
        tab: String,
        request: Value,
    },
    GuiRetry {
        generation: String,
    },
    /// A workspace change the window keeps, finished by its approval number.
    GuiWorkspace,
    /// Opening a connection or starting a tunnel: the same tool call, run again once approved.
    Call {
        tool: String,
        args: Value,
    },
}

pub(super) enum Outcome {
    Go,
    Waiting(u64, String),
}

fn data_directory() -> Result<PathBuf, String> {
    linxterm_core::default_store_path()?
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| "The data folder is not known.".to_string())
}

pub(super) fn load_policy() -> Result<Policy, String> {
    Policy::load(&approvals::policy_path(&data_directory()?))
}

/// The rules for one host, or the list's error.
pub(super) fn policy_for(host: &str) -> Result<Policy, String> {
    load_policy().map(|policy| policy.for_host(Some(host)))
}

pub(super) fn tools() -> Vec<Value> {
    vec![tool(
        "check_approval",
        "See the answer to a request that is waiting for a person in the LinXTerm window, or in the small approval window an adapter not attached to it opens. If it was approved, what was held is sent now. Only a person can answer, in that window.",
        schema(json!({"approval_id":{"type":"integer"}}), &["approval_id"]),
        false,
    )]
}

impl Server {
    /// Applies a decision to something this process was asked to do. Only the window can ask a
    /// person, so with no window to ask, what would ask is refused.
    pub(super) fn gate(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        decision: Decision,
    ) -> Result<Outcome, String> {
        match decision.verdict {
            Verdict::Block => Err(format!("Refused: {}", decision.reason)),
            Verdict::Allow => {
                self.note_action(tab, host, action, &decision.reason)?;
                Ok(Outcome::Go)
            }
            Verdict::Ask => {
                let Some(endpoint) = self.gui_endpoint.as_ref() else {
                    return self.ask_without_window(tab, host, action, decision);
                };
                let answer = linxterm_core::agent_bridge::call(
                    endpoint,
                    "approval_request",
                    json!({"tab":tab,"host":host,"action":action,"reason":decision.reason,"near_block":decision.near_block}),
                )
                .map_err(|error| format!("This needs approval, and the LinXTerm window could not be reached to ask. {error} {}", decision.reason))?;
                match answer["state"].as_str() {
                    Some("approved") => Ok(Outcome::Go),
                    Some("waiting") => Ok(Outcome::Waiting(
                        answer["id"].as_u64().unwrap_or(0),
                        decision.reason,
                    )),
                    _ => Err(format!(
                        "Refused: {}",
                        answer["reason"].as_str().unwrap_or(&decision.reason)
                    )),
                }
            }
        }
    }
    /// Not attached to the window: a small LinXTerm window asks a person, unless the approval list
    /// says to refuse instead.
    fn ask_without_window(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        decision: Decision,
    ) -> Result<Outcome, String> {
        if !load_policy().is_ok_and(|policy| policy.ask_without_window) {
            return Err(format!("This needs approval, and the approval list refuses what would ask when the adapter is not attached to the LinXTerm window with --attach-gui. {}", decision.reason));
        }
        if self.prompt.approves_all(decision.near_block) {
            record(tab, host, action, &decision.reason, true)?;
            return Ok(Outcome::Go);
        }
        self.next_prompt_request += 1;
        let id = self.next_prompt_request;
        self.prompt
            .ask(id, tab, host, action, &decision.reason, decision.near_block)?;
        Ok(Outcome::Waiting(id, decision.reason))
    }
    /// Opening a connection (`tool` open_terminal, open_sftp or open_vnc) or, with `kind`, starting
    /// a tunnel, judged by the approval list. Returns what to answer while a person decides.
    pub(super) fn gate_opening(
        &mut self,
        tool: &str,
        args: &Value,
        protocol: &str,
        host: &str,
        port: u16,
        session: Option<&linxterm_core::Session>,
    ) -> Result<Option<Value>, String> {
        // One that goes through a VPN cannot be opened here, whatever a person says.
        if let Some(session) = session {
            session.routed()?;
        }
        let key = format!("{tool} {args}");
        if self.approved_calls.remove(&key) {
            return Ok(None);
        }
        let (decision, tab, action) = match tool {
            "add_sftp_forward" => (
                load_policy().map_or_else(
                    |error| Decision::unreadable(&error),
                    |policy| approvals::decide_tunnel(&policy, protocol, host),
                ),
                "New tunnel",
                format!("tunnel {protocol} through {host}"),
            ),
            _ => (
                load_policy().map_or_else(
                    |error| Decision::unreadable(&error),
                    |policy| match session {
                        Some(session) => approvals::decide_session(&policy, protocol, session),
                        None => approvals::decide_connection(&policy, protocol, host),
                    },
                ),
                "New connection",
                format!(
                    "connect {protocol} {host}:{port}{}",
                    session
                        .filter(|_| tool == "open_terminal")
                        .map(|s| linxterm_core::session_words::opening(s, None))
                        .unwrap_or_default()
                ),
            ),
        };
        match self.gate(tab, host, &action, decision)? {
            Outcome::Go => Ok(None),
            Outcome::Waiting(request, reason) => {
                self.held_requests.insert(
                    request,
                    Held::Call {
                        tool: tool.into(),
                        args: args.clone(),
                    },
                );
                Ok(Some(
                    json!({"approval":"waiting","approval_id":request,"reason":reason}),
                ))
            }
        }
    }
    /// Records what is about to run, if everything is being recorded. Only the window knows whether
    /// Approve All is on, so if it is open and does not answer, this is recorded here to be safe.
    pub(super) fn note_action(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        reason: &str,
    ) -> Result<(), String> {
        let mut record_here = load_policy().is_ok_and(|p| p.log_everything);
        if let Some(endpoint) = self
            .gui_endpoint
            .as_ref()
            .filter(|endpoint| endpoint.exists())
        {
            match linxterm_core::agent_bridge::call(
                endpoint,
                "approval_note",
                json!({"tab":tab,"host":host,"action":action,"reason":reason}),
            ) {
                Ok(answer) => {
                    if let Some(error) = answer["error"].as_str() {
                        return Err(format!("{error} So this was not run."));
                    }
                    record_here = false;
                }
                Err(_) => record_here = true,
            }
        }
        if record_here {
            record(tab, host, action, reason, false)?;
        }
        Ok(())
    }
    pub(super) fn approval_call(&mut self, a: &Value) -> Result<Value, String> {
        object(a, &["approval_id"])?;
        let id = number(a, "approval_id", 0, 1, u64::MAX)?;
        let mut why = None;
        let state = if self.prompt.holds(id) {
            match self.prompt.state(id) {
                Some(super::prompt::State::Waiting) | None => {
                    return Ok(json!({"approval_id":id,"state":"waiting"}));
                }
                Some(super::prompt::State::Approved) => "approved".to_string(),
                Some(super::prompt::State::Denied(reason)) => {
                    why = Some(reason);
                    "denied".to_string()
                }
            }
        } else {
            let endpoint = self
                .gui_endpoint
                .as_ref()
                .ok_or("This adapter is not attached to the LinXTerm window, and no approval window holds that request.")?;
            // Asking through the shared tab path too, for input held by the window itself.
            let answer =
                linxterm_core::agent_bridge::call(endpoint, "approval_status", json!({"id":id}))?;
            let state = answer["state"].as_str().unwrap_or("").to_string();
            // What the window says about it: that the risk meter's reviewer is looking at it, or
            // why the meter refused it afterwards.
            let reason = answer["reason"].as_str().map(str::to_string);
            if state == "waiting" {
                return Ok(match reason {
                    Some(reason) => json!({"approval_id":id,"state":"waiting","reason":reason}),
                    None => json!({"approval_id":id,"state":"waiting"}),
                });
            }
            if why.is_none() {
                why = reason;
            }
            state
        };
        let Some(held) = self.held_requests.remove(&id) else {
            return Ok(match why {
                Some(reason) => json!({"approval_id":id,"state":state,"reason":reason}),
                None => json!({"approval_id":id,"state":state}),
            });
        };
        if state != "approved" {
            // What was already typed for a refused line must not run by a later Return.
            if let Held::Terminal { id: terminal, .. } = &held {
                self.risk.not_sent(
                    terminal,
                    if state == "denied" {
                        "denied by a person"
                    } else {
                        "not sent"
                    },
                );
                if let Some(open) = self.terminals.get_mut(terminal) {
                    if !open.line.current().is_empty() {
                        let keys = open.line.erase();
                        let _ = open.terminal.send(&keys, false);
                    }
                }
            }
            return Ok(match why {
                Some(reason) => {
                    json!({"approval_id":id,"state":state,"sent":false,"reason":reason})
                }
                None => json!({"approval_id":id,"state":state,"sent":false}),
            });
        }
        match held {
            Held::Terminal {
                id: terminal,
                text,
                key,
                bytes,
                paste,
            } => {
                let open = self
                    .terminals
                    .get_mut(&terminal)
                    .ok_or("That terminal has closed.")?;
                open.terminal.send(&bytes, paste)?;
                if let Some(text) = &text {
                    open.line.sent_text(text);
                }
                if let Some(key) = &key {
                    open.line.sent_key(key);
                }
                self.risk.sent(
                    &terminal,
                    "approved by a person",
                    linxterm_core::risk::now(),
                );
                Ok(json!({"approval_id":id,"state":state,"sent":true}))
            }
            Held::File {
                connection,
                operation,
            } => {
                let operation = self.agent_operation(&operation)?;
                let job = self
                    .files
                    .get(&connection)
                    .ok_or("That connection has closed.")?
                    .submit(operation)?;
                Ok(json!({"approval_id":id,"state":state,"sent":true,"job_id":job}))
            }
            Held::GuiFile { tab, operation } => {
                let operation = self.agent_operation(&operation)?;
                let operation = serde_json::to_value(&operation).map_err(|e| e.to_string())?;
                let sent = self.submit_gui_file(&tab, operation)?;
                Ok(json!({"approval_id":id,"state":state,"sent":true,"job_id":sent["job_id"]}))
            }
            Held::GuiDatabase { tab, request } => {
                let sent = self.submit_gui_database(&tab, request)?;
                Ok(json!({"approval_id":id,"state":state,"sent":true,"job_id":sent["job_id"]}))
            }
            Held::GuiRetry { generation } => {
                let endpoint = self
                    .gui_endpoint
                    .as_ref()
                    .ok_or("GUI attachment was not granted with --attach-gui.")?;
                let result = linxterm_core::agent_bridge::call(
                    endpoint,
                    "retry_control_finish",
                    json!({"approval_id":id,"connection_generation":generation}),
                )?;
                Ok(json!({"approval_id":id,"state":state,"sent":true,"result":result}))
            }
            Held::GuiWorkspace => {
                let endpoint = self
                    .gui_endpoint
                    .as_ref()
                    .ok_or("GUI attachment was not granted with --attach-gui.")?;
                let result = linxterm_core::agent_bridge::call(
                    endpoint,
                    "workspace_control_finish",
                    json!({"approval_id":id}),
                )?;
                Ok(json!({"approval_id":id,"state":state,"sent":true,"result":result}))
            }
            Held::Call { tool, args } => {
                let key = format!("{tool} {args}");
                self.approved_calls.insert(key.clone());
                let result = self.call(&tool, &args);
                self.approved_calls.remove(&key);
                Ok(json!({"approval_id":id,"state":state,"sent":true,"result":result?}))
            }
        }
    }
    pub(super) fn terminal_input(
        &mut self,
        id: &str,
        text: Option<String>,
        key: Option<String>,
        bytes: String,
        paste: bool,
    ) -> Result<Value, String> {
        if self
            .held_requests
            .values()
            .any(|held| matches!(held, Held::Terminal { id: waiting, .. } if waiting == id))
        {
            return Err("A request on this terminal is waiting for approval. Use check_approval to see the answer.".into());
        }
        let open = self
            .terminals
            .get_mut(id)
            .ok_or("This MCP process does not own that terminal.")?;
        let label = open
            .origin
            .clone()
            .unwrap_or_else(|| "Local shell".to_string());
        // Rules for particular hosts apply on this terminal's host; a local shell's is localhost.
        let host = open
            .origin
            .as_ref()
            .and_then(|origin| self.store.sessions.iter().find(|s| &s.id == origin))
            .map_or("localhost".to_string(), |s| s.host.clone());
        let open = self
            .terminals
            .get_mut(id)
            .ok_or("This MCP process does not own that terminal.")?;
        let policy = policy_for(&host);
        if let Some(reason) = self.risk.locked(id) {
            return Err(format!("Refused: the risk meter locked this terminal ({reason}). Close it and ask a person; agents cannot reset the meter."));
        }
        let checked = approvals::check_input(&policy, &open.line, text.as_deref(), key.as_deref());
        let secret = approvals::looks_like_secret_prompt(&open.terminal.live_text());
        let mut risk_report = Value::Null;
        if let Some(checked) = checked {
            let action = checked.lines.join(" ; ");
            let decision = if secret {
                checked.decision
            } else {
                self.risk.open(id, &host);
                let saved = open
                    .origin
                    .as_ref()
                    .and_then(|origin| self.store.sessions.iter().find(|s| &s.id == origin));
                self.risk.set_place(
                    id,
                    linxterm_core::risk::Place {
                        session: saved.map(|s| s.id.clone()),
                        folder: saved.map(|s| s.folder.clone()).unwrap_or_default(),
                    },
                );
                // A reviewer of the person's own is asked here and waited for, up to its time limit:
                // this request is the agent's own, so nothing else waits on it.
                let context = linxterm_core::risk::Context::default();
                let now = linxterm_core::risk::now();
                let preview = self.risk.preview(id, &checked.lines, &context, now);
                let opinion = match self.risk.second_opinion().cloned() {
                    Some(config)
                        if preview.scored && preview.level != linxterm_core::risk::Level::Lock =>
                    {
                        let (preset, _) = self.risk.chosen(id);
                        let guide = self
                            .guide_dir
                            .as_deref()
                            .and_then(|d| linxterm_core::agent_guide::Guide::load(d).ok())
                            .map(|g| g.general)
                            .unwrap_or_default();
                        let question = linxterm_core::risk::opinion::Question {
                            command: checked.lines.join(
                                "
",
                            ),
                            tab: label.clone(),
                            host: host.clone(),
                            recent: self.risk.recent_lines(id, 8),
                            preset: format!("{} ({})", preset.name, preset.description),
                            guide,
                            builtin: format!(
                                "{:.0}% ({})",
                                preview.score,
                                preview
                                    .reasons
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "looks around".into())
                            ),
                            output: open.terminal.live_text(),
                        };
                        let prompt = linxterm_core::risk::opinion::question(&config, &question);
                        let key = if config.key {
                            linxterm_core::credentials::saved_secret(
                                linxterm_core::risk::opinion::KEY_NAME,
                            )
                            .ok()
                            .flatten()
                        } else {
                            None
                        };
                        Some(linxterm_core::risk::opinion::ask(
                            &config,
                            key.as_ref().map(|k| k.as_str()),
                            &prompt,
                        ))
                    }
                    _ => None,
                };
                let second = match &opinion {
                    None => linxterm_core::risk::Second::None,
                    Some(Ok(o)) => linxterm_core::risk::Second::Opinion(o),
                    Some(Err(what)) => linxterm_core::risk::Second::Failed(what),
                };
                let assessment = self
                    .risk
                    .review_with(id, &checked.lines, &context, now, second);
                risk_report = assessment.report();
                match linxterm_core::risk::gate(checked.decision, &assessment) {
                    Ok(decision) => decision,
                    Err(reason) => {
                        self.risk.not_sent(id, "refused: session locked");
                        return Err(format!("Refused: {reason}"));
                    }
                }
            };
            let place = format!("{host}, in a terminal the agent opened");
            let gated = self.gate(&label, &place, &action, decision);
            if gated.is_err() {
                self.risk.not_sent(id, "refused");
            }
            match gated? {
                Outcome::Go => {
                    if !secret {
                        self.risk.sent(id, "sent", linxterm_core::risk::now());
                    }
                }
                Outcome::Waiting(request, reason) => {
                    self.held_requests.insert(
                        request,
                        Held::Terminal {
                            id: id.to_string(),
                            text,
                            key,
                            bytes,
                            paste,
                        },
                    );
                    return Ok(
                        json!({"queued":false,"approval":"waiting","approval_id":request,"reason":reason,"risk":risk_report}),
                    );
                }
            }
        }
        let open = self
            .terminals
            .get_mut(id)
            .ok_or("This MCP process does not own that terminal.")?;
        open.terminal.send(&bytes, paste)?;
        if let Some(text) = &text {
            open.line.sent_text(text);
        }
        if let Some(key) = &key {
            open.line.sent_key(key);
        }
        Ok(if risk_report.is_null() {
            json!({"queued":true})
        } else {
            json!({"queued":true,"risk":risk_report})
        })
    }
}

/// Writes what is about to run to the action log; if it cannot be written, it does not run.
fn record(
    tab: &str,
    host: &str,
    action: &str,
    reason: &str,
    under_approve_all: bool,
) -> Result<(), String> {
    ActionLog::new(&data_directory()?)
        .record(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            &ActionRecord {
                tab: tab.into(),
                host: host.into(),
                action: action.into(),
                reason: reason.into(),
                under_approve_all,
            },
        )
        .map_err(|error| format!("{error} So this was not run."))
}

/// What is worth recording about a file operation that no rule decides. Listing is not.
pub(super) fn file_note(operation: &linxterm_core::sftp::Operation) -> Option<String> {
    use linxterm_core::sftp::Operation as O;
    match operation {
        O::Download { remote, .. } | O::DownloadFolder { remote, .. } => {
            Some(format!("download {remote}"))
        }
        O::DownloadBatch { remotes, .. } => Some(format!("download {}", remotes.join(" "))),
        O::ReadText { path, .. } => Some(format!("read {path}")),
        _ => None,
    }
}

/// What a file operation does, in the terms a rule is written in: one command, or for a
/// permission change one each for chmod, chown and chgrp, with the words a shell line would have.
/// Reading is not asked about.
pub(super) fn file_request(
    operation: &linxterm_core::sftp::Operation,
    folder: &str,
) -> Vec<(&'static str, Vec<String>)> {
    use linxterm_core::sftp::Operation as O;
    let full = |path: &String| {
        if path.starts_with('/') {
            path.clone()
        } else {
            format!("{}/{}", folder.trim_end_matches('/'), path)
        }
    };
    let one = match operation {
        O::Upload { remote, .. } | O::UploadBatch { remote, .. } => ("write", vec![full(remote)]),
        O::WriteText { path, .. } => ("write", vec![full(path)]),
        O::Mkdir { path } => ("mkdir", vec![full(path)]),
        O::Rename { path, destination } => ("mv", vec![full(path), full(destination)]),
        O::Remove { path, directory } => {
            (if *directory { "rmdir" } else { "rm" }, vec![full(path)])
        }
        O::RemoveTree { paths, .. } => ("rm -rf", paths.iter().map(full).collect()),
        O::SetAttributes {
            paths,
            recursive,
            mode,
            owner,
            group,
            ..
        } => {
            let words = |first: String| {
                std::iter::once(first)
                    .chain(paths.iter().map(full))
                    .collect::<Vec<_>>()
            };
            let mut requests = Vec::new();
            if let Some(mode) = mode {
                let command = if *recursive { "chmod -R" } else { "chmod" };
                requests.push((command, words(format!("{mode:04o}"))));
            }
            if let Some(owner) = owner {
                let command = if *recursive { "chown -R" } else { "chown" };
                requests.push((command, words(owner.to_string())));
            }
            if let Some(group) = group {
                let command = if *recursive { "chgrp -R" } else { "chgrp" };
                requests.push((command, words(group.to_string())));
            }
            return requests;
        }
        _ => return Vec::new(),
    };
    vec![one]
}

/// The strictest decision for a file request, and how it reads in the approval window.
pub(super) fn file_decision(
    host: &str,
    requests: &[(&'static str, Vec<String>)],
) -> (linxterm_core::approvals::Decision, String) {
    let decision = match &policy_for(host) {
        Ok(policy) => linxterm_core::approvals::decide_files(policy, requests),
        Err(error) => linxterm_core::approvals::Decision::unreadable(error),
    };
    let action = requests
        .iter()
        .map(|(command, words)| format!("{command} {}", words.join(" ")))
        .collect::<Vec<_>>()
        .join("; ");
    (decision, action)
}
