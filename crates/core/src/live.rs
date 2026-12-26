//! Qt-independent owner of the GUI's live terminal, authentication and file services.
//! Agent operations execute on the owner's thread, through the same instances.
use crate::approvals::{self, ApprovalCenter, Decision, Gate, LineTracker};
use crate::{credentials::Broker, sftp::SftpConnection, terminal::Terminal, Session};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
pub mod connections;
use connections::{Connection, ConnectionHistory, Phase, Retry};

#[derive(Default)]
pub struct SessionOwner {
    pub desktops: BTreeMap<String, (String, Session)>,
    pub desktop_states: BTreeMap<String, crate::desktop::DesktopState>,
    pub reconnects: BTreeMap<String, crate::reconnect::ReconnectRuntime>,
    pub terminals: BTreeMap<String, (String, String, Terminal)>,
    pub files: BTreeMap<String, SftpConnection>,
    pub ssh_auth: BTreeMap<String, Broker>,
    pub origins: BTreeMap<String, Option<Session>>,
    pub files_started: BTreeSet<String>,
    grants: BTreeMap<String, bool>,
    global_policy: Option<bool>,
    connection_history: ConnectionHistory,
    pub input_blocked: BTreeSet<String>,
    pub last_agent_action: String,
    pub approvals: ApprovalCenter,
    /// The risk meter for each terminal agents type into.
    pub risk: crate::risk::Reviewer,
    lines: BTreeMap<String, LineTracker>,
    held: BTreeMap<u64, Held>,
    /// Input the risk meter's reviewer of the person's own is looking at.
    reviews: BTreeMap<u64, ReviewJob>,
    /// The last job seen on each tab's file connection, and its state, to report each change once.
    file_jobs: BTreeMap<String, (u64, String)>,
}

/// What an agent is told about a file job: its kind and progress, and the message only when it
/// ends, so that a stream of progress text does not fill the feed.
fn file_job_event(tab: &str, job: &crate::sftp::Job) -> Value {
    let mut event = json!({
        "event": "file_job",
        "tab_id": tab,
        "job_id": job.id,
        "operation": job.operation,
        "state": job.state,
        "transferred": job.transferred,
        "total": job.total,
    });
    if job.batch {
        event["items"] =
            json!({"count": job.item_count, "completed": job.completed, "skipped": job.skipped});
    }
    if job.state != "running" {
        event["message"] = json!(job.message.chars().take(300).collect::<String>());
    }
    event
}

/// Input from an agent, kept here until a person has answered.
struct Held {
    terminal: String,
    generation: String,
    bytes: String,
    paste: bool,
    /// What goes to the line tracker once it is sent.
    text: Option<String>,
    key: Option<String>,
    /// Sent because the reviewer and the rules allowed it, not because a person approved it.
    reviewed: bool,
}

/// What waits for the person's own reviewer: the lines, the rules' decision and where they go.
struct ReviewJob {
    lines: Vec<String>,
    decision: Decision,
    tab: String,
    host: String,
    answer: std::sync::mpsc::Receiver<Result<crate::risk::Opinion, String>>,
    started: std::time::Instant,
    limit: std::time::Duration,
}

/// What the reviewer is told about a tab's place in the owner's agent guide: the general guide and
/// the rules for the tab's saved session, folder and kind.
fn guide_for(
    directory: Option<&std::path::Path>,
    origin: Option<&Session>,
    protocol: &str,
) -> String {
    let Some(directory) = directory else {
        return String::new();
    };
    let guide = crate::agent_guide::Guide::load(directory).unwrap_or_default();
    let place = crate::agent_guide::Place {
        session: origin.map(|s| s.id.clone()).unwrap_or_default(),
        folder: origin.map(|s| s.folder.clone()).unwrap_or_default(),
        protocol: protocol.to_string(),
    };
    let mut text = guide.general.trim().to_string();
    for rule in guide.rules_brief(&place) {
        text.push_str("\n- ");
        text.push_str(&rule);
    }
    text
}
impl SessionOwner {
    pub fn set_global_policy(&mut self, enabled: bool, input: bool) {
        let next = enabled.then_some(input);
        if self.global_policy != next {
            self.connection_history = ConnectionHistory::default();
            self.global_policy = next;
        }
    }
    fn permission(&self, id: &str) -> Option<bool> {
        self.global_policy.or_else(|| self.grants.get(id).copied())
    }
    /// Typing in a signed-in SSH tab that has had nothing back for a while. Other tabs are left
    /// out: a local shell busy with a command, or a device that never echoes, is no sign of trouble.
    pub fn no_reply(&self, id: &str) -> Option<crate::no_reply::NoReply> {
        self.ssh_auth
            .get(id)
            .filter(|broker| broker.status().authenticated)?;
        let quiet = self.terminals.get(id)?.2.no_reply()?;
        // SSH gives up after three unanswered keepalives. Still here after that, the connection is
        // known to be there and its program is only quiet.
        let proven = self
            .origins
            .get(id)
            .and_then(|o| match &o.as_ref()?.settings {
                crate::Settings::Ssh { options, .. } => options.keepalive(),
                _ => None,
            });
        let answered = proven.is_some_and(|every| quiet.seconds > u64::from(every) * 4 + 5);
        (quiet.paused || !answered).then_some(quiet)
    }
    pub fn desktop_permission(&self) -> Option<bool> {
        self.global_policy
    }
    pub fn grant(&mut self, id: &str, input: bool) -> Result<(), String> {
        if !self.terminals.contains_key(id) {
            return Err("Choose an open local or SSH terminal.".into());
        }
        if self.grants.insert(id.into(), input).is_none() && self.global_policy.is_none() {
            self.connection_history = ConnectionHistory::default();
        }
        Ok(())
    }
    pub fn revoke(&mut self, id: &str) {
        if self.grants.remove(id).is_some() && self.global_policy.is_none() {
            self.connection_history = ConnectionHistory::default();
        }
    }
    pub fn revoke_all(&mut self) {
        self.grants.clear();
        self.connection_history = ConnectionHistory::default();
    }

    /// Other workspace news for agents with global access, in the same ordered feed.
    pub fn note_workspace_event(&mut self, detail: Value) {
        // File jobs, tunnels and agents' commands, while a trace records.
        if crate::trace::enabled() {
            let kind = detail
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or("workspace")
                .to_string();
            let mut fields = detail.clone();
            if let Some(tab) = fields.get("tab_id").and_then(Value::as_str) {
                fields["tab_id"] = json!(crate::trace::label(crate::trace::Kind::Name, tab));
            }
            crate::trace::event("workspace", &kind, fields);
        }
        if self.global_policy.is_some() {
            self.connection_history.note(detail);
        }
    }

    /// Notes each file panel job when it starts and when it ends, on every tab's file connection.
    /// A job that started and ended between two looks is reported once, ended.
    pub fn observe_file_jobs(&mut self) {
        let mut seen = BTreeMap::new();
        let mut events = Vec::new();
        for (tab, connection) in &self.files {
            let job = connection.job();
            if job.id == 0 {
                continue;
            }
            let changed = self
                .file_jobs
                .get(tab)
                .is_none_or(|(id, state)| *id != job.id || *state != job.state);
            if changed {
                events.push(file_job_event(tab, &job));
            }
            seen.insert(tab.clone(), (job.id, job.state));
        }
        self.file_jobs = seen;
        for event in events {
            self.note_workspace_event(event);
        }
    }

    pub fn observe_connections(&mut self, mut connections: BTreeMap<String, Connection>) {
        if self.global_policy.is_none() {
            connections.clear();
        }
        for (id, (_, protocol, terminal)) in &self.terminals {
            // Activity logs for other protocols cannot report the state of their connection.
            if !matches!(protocol.as_str(), "local" | "shell" | "ssh")
                || self.permission(id).is_none()
            {
                continue;
            }
            let auth = self.ssh_auth.get(id).map(Broker::status);
            let phase = match auth {
                Some(a) if a.credential_rejected => Phase::AuthenticationFailed,
                _ if terminal.ended => Phase::Disconnected,
                Some(a) if a.authenticated => Phase::Connected,
                Some(a) => match a.challenge {
                    Some(prompt) if prompt.kind == "host_key" => Phase::AwaitingTrust,
                    Some(_) => Phase::AwaitingSignIn,
                    None => Phase::Connecting,
                },
                None => Phase::Running,
            };
            let retry = self
                .reconnects
                .get(id)
                .zip(self.origins.get(id).and_then(Option::as_ref))
                .filter(|(_, session)| matches!(session.settings, crate::Settings::Ssh { .. }))
                .map(|(runtime, session)| Retry::new(session.reconnect.enabled, &runtime.state));
            connections.insert(
                id.clone(),
                Connection {
                    tab_id: id.clone(),
                    protocol: protocol.clone(),
                    connection_generation: Some(terminal.connection_generation.clone()),
                    phase,
                    retry,
                },
            );
        }
        self.connection_history.observe(connections);
    }
    pub fn grants(&self) -> Value {
        // The saved session and its folder, for the agent guide's rules.
        json!(self.terminals.iter().filter_map(|(id,(name,protocol,terminal))|{let origin=self.origins.get(id).and_then(|o|o.as_ref());self.permission(id).map(|input|json!({"terminal_id":id,"connection_generation":terminal.connection_generation,"name":name,"protocol":protocol,"input_allowed":input,"ended":terminal.ended,"no_reply":self.no_reply(id),"monitoring_available":self.files.contains_key(id),"session_id":origin.map(|s|s.id.as_str()),"folder":origin.map(|s|s.folder.as_str())}))}).collect::<Vec<_>>())
    }
    /// Sends what a person has approved, if it may still be sent, and lets go of the rest. What was
    /// already typed for a refused line is cleared, so it cannot run by a later Return.
    pub fn settle_approvals(&mut self) {
        self.settle_reviews();
        let ids: Vec<u64> = self.held.keys().copied().collect();
        for id in ids {
            let state = self.approvals.status(id);
            if state == Some("waiting") {
                continue;
            }
            let Some(held) = self.held.remove(&id) else {
                continue;
            };
            let may_send = self.permission(&held.terminal) == Some(true)
                && !self.input_blocked.contains(&held.terminal)
                && self
                    .ssh_auth
                    .get(&held.terminal)
                    .is_none_or(|b| b.status().authenticated);
            let Some((_, _, terminal)) = self.terminals.get_mut(&held.terminal) else {
                self.lines.remove(&held.terminal);
                continue;
            };
            if terminal.connection_generation != held.generation {
                self.lines.remove(&held.terminal);
                continue;
            }
            let line = self.lines.entry(held.terminal.clone()).or_default();
            if state == Some("approved") && may_send {
                if terminal.send(&held.bytes, held.paste).is_ok() {
                    if let Some(text) = &held.text {
                        line.sent_text(text);
                    }
                    if let Some(key) = &held.key {
                        line.sent_key(key);
                    }
                    self.risk.sent(
                        &held.terminal,
                        if held.reviewed {
                            "sent after your reviewer"
                        } else {
                            "approved by a person"
                        },
                        crate::risk::now(),
                    );
                }
            } else {
                if !line.current().is_empty() && !self.input_blocked.contains(&held.terminal) {
                    let _ = terminal.send(&line.erase(), false);
                }
                let refused_by_meter = held.reviewed && self.approvals.note_of(id).is_some();
                self.risk.not_sent(
                    &held.terminal,
                    match state {
                        Some("denied") if refused_by_meter => "refused after your reviewer",
                        Some("denied") => "denied by a person",
                        Some("expired") => "not answered in time",
                        _ => "not sent",
                    },
                );
            }
        }
    }
    /// Takes the reviewer's answers, or its silence past the time limit, and decides each input as
    /// the meter and the rules then say: sent, refused, or asked of a person under the same number.
    fn settle_reviews(&mut self) {
        let ids: Vec<u64> = self.reviews.keys().copied().collect();
        for id in ids {
            let Some(job) = self.reviews.get(&id) else {
                continue;
            };
            let answer = match job.answer.try_recv() {
                Ok(answer) => answer,
                Err(std::sync::mpsc::TryRecvError::Empty)
                    if job.started.elapsed() < job.limit + std::time::Duration::from_secs(2) =>
                {
                    continue;
                }
                Err(_) => Err(format!(
                    "did not answer within {} seconds",
                    job.limit.as_secs()
                )),
            };
            let Some(job) = self.reviews.remove(&id) else {
                continue;
            };
            let Some(terminal) = self.held.get(&id).map(|h| h.terminal.clone()) else {
                self.approvals
                    .refuse_review(id, "The tab's input was dropped.");
                continue;
            };
            let second = match &answer {
                Ok(opinion) => crate::risk::Second::Opinion(opinion),
                Err(what) => crate::risk::Second::Failed(what),
            };
            let assessment = self.risk.review_with(
                &terminal,
                &job.lines,
                &crate::risk::Context::default(),
                crate::risk::now(),
                second,
            );
            match crate::risk::gate(job.decision.clone(), &assessment) {
                Err(reason) => {
                    self.approvals
                        .refuse_review(id, &format!("Refused: {reason}"));
                    self.last_agent_action =
                        format!("Agent input refused by the risk meter · {terminal}");
                }
                Ok(decision) => {
                    let action = job.lines.join(" ; ");
                    match self
                        .approvals
                        .finish_review(id, &job.tab, &job.host, &action, &decision)
                    {
                        Gate::Waiting { .. } => {
                            if let Some(held) = self.held.get_mut(&id) {
                                held.reviewed = false;
                            }
                            self.last_agent_action =
                                format!("Agent request waiting for approval · {terminal}");
                        }
                        Gate::Go => {
                            self.last_agent_action =
                                format!("Agent input sent after your reviewer · {terminal}");
                        }
                        Gate::Refused(_) => {}
                    }
                }
            }
        }
    }
    /// What an adapter's own terminals and files ask a person through this window. It can ask, and
    /// see the answer: nothing here can give one.
    fn approval_operation(&mut self, operation: &str, a: &Value) -> Result<Value, String> {
        if operation == "approval_note" {
            let text = |key: &str| a[key].as_str().unwrap_or("").to_string();
            return Ok(
                match self.approvals.note(
                    &text("tab"),
                    &text("host"),
                    &text("action"),
                    &text("reason"),
                ) {
                    Ok(logged) => json!({"logged":logged}),
                    Err(error) => json!({"error":error}),
                },
            );
        }
        if operation == "approval_status" {
            let id = a["id"].as_u64().ok_or("Choose an approval request.")?;
            return match self.approvals.status(id) {
                Some(state) => Ok(match self.approvals.note_of(id) {
                    Some(reason) => json!({"id":id,"state":state,"reason":reason}),
                    None => json!({"id":id,"state":state}),
                }),
                None => Err("This approval request is not known here.".into()),
            };
        }
        let decision = Decision::requested(
            a["action_blocked"].as_bool().unwrap_or(false),
            a["reason"].as_str().unwrap_or("").to_string(),
            a["near_block"].as_bool().unwrap_or(false),
        );
        let text = |key: &str| a[key].as_str().unwrap_or("").to_string();
        match self.approvals.request(
            &text("tab"),
            &text("host"),
            &text("action"),
            &decision,
            false,
        ) {
            Gate::Go => Ok(json!({"state":"approved"})),
            Gate::Refused(reason) => Ok(json!({"state":"denied","reason":reason})),
            Gate::Waiting { id, reason } => Ok(json!({"state":"waiting","id":id,"reason":reason})),
        }
    }
    pub fn agent_operation(&mut self, operation: &str, a: &Value) -> Result<Value, String> {
        if matches!(
            operation,
            "approval_request" | "approval_status" | "approval_note"
        ) {
            return self.approval_operation(operation, a);
        }
        self.settle_approvals();
        let allowed: &[&str] = match operation {
            "list" => &[],
            "connection_events" => &["cursor"],
            "read" => &["terminal_id", "transcript", "max_chars"],
            "text" => &["terminal_id", "text", "paste", "connection_generation"],
            "key" => &["terminal_id", "key", "connection_generation"],
            "monitoring" => &["terminal_id"],
            _ => return Err("Unsupported shared-session operation.".into()),
        };
        let object = a.as_object().ok_or("Arguments must be an object.")?;
        if object.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err("Unknown argument.".into());
        }
        if operation == "list" {
            return Ok(
                json!({"terminals":self.grants(),"rdp_control":false,"connection_lifecycle":false,"connection_events":true,"terminal_resize":"GUI viewport owns dimensions"}),
            );
        }
        if operation == "connection_events" {
            let after = a
                .get("cursor")
                .map(|v| v.as_str().ok_or("cursor must be a string."))
                .transpose()?;
            return self.connection_history.read(after);
        }
        let id = a["terminal_id"]
            .as_str()
            .ok_or("Choose a shared terminal.")?;
        let input = self
            .permission(id)
            .ok_or("This GUI tab has no current agent grant.")?;
        if !self.terminals.contains_key(id) {
            return Err("The shared GUI tab was closed.".into());
        }
        if operation == "monitoring" {
            let connection = self
                .files
                .get(id)
                .ok_or("This tab has no connected file/monitoring service.")?;
            return Ok(
                json!({"terminal_id":id,"monitoring":connection.services()["monitoring"],"untrusted":true}),
            );
        }
        if matches!(operation, "text" | "key") {
            if a["connection_generation"].as_str()
                != self
                    .terminals
                    .get(id)
                    .map(|(_, _, t)| t.connection_generation.as_str())
            {
                return Err("This GUI connection changed. List or read its current instance before sending input.".into());
            }
            if !input {
                return Err("Terminal input was not granted in the GUI.".into());
            }
            if self.input_blocked.contains(id) {
                return Err("Stop macro recording/playback on this tab before agent input.".into());
            }
            if self
                .ssh_auth
                .get(id)
                .is_some_and(|b| !b.status().authenticated)
            {
                return Err("Complete SSH sign-in in the GUI before agent input.".into());
            }
        }
        self.terminals.get_mut(id).unwrap().2.drain_output()?;
        let no_reply = self.no_reply(id);
        let (_, _, terminal) = self.terminals.get_mut(id).unwrap();
        match operation {
            "read" => {
                let transcript = boolean(a, "transcript", false)?;
                let limit = match a.get("max_chars") {
                    None => 16384,
                    Some(n) => {
                        n.as_u64()
                            .filter(|n| (1..=65536).contains(n))
                            .ok_or("max_chars must be 1–65536.")? as usize
                    }
                };
                let full = if transcript {
                    terminal.transcript()
                } else {
                    terminal.live_text()
                };
                let count = full.chars().count();
                Ok(
                    json!({"terminal_id":id,"connection_generation":terminal.connection_generation,"text":full.chars().skip(count.saturating_sub(limit)).collect::<String>(),"truncated":count>limit,"ended":terminal.ended,"activity":terminal.activity(),"no_reply":no_reply,"untrusted":true}),
                )
            }
            "text" | "key" => {
                let text = if operation == "text" {
                    a["text"]
                        .as_str()
                        .filter(|s| s.len() <= 65536)
                        .ok_or("Input must contain at most 65536 bytes.")?
                        .to_string()
                } else {
                    crate::workspace::key_sequence(
                        a["key"].as_str().ok_or("Choose a terminal key.")?,
                        terminal.application_cursor(),
                    )?
                };
                let paste = operation == "text" && boolean(a, "paste", true)?;
                let key = (operation == "key").then(|| a["key"].as_str().unwrap_or("").to_string());
                let typed = (operation == "text").then(|| text.clone());
                if self.held.values().any(|held| held.terminal == id) {
                    return Err("A request on this tab is waiting for approval. Use check_approval to see the answer.".into());
                }
                if let Some(reason) = self.risk.locked(id) {
                    return Err(format!("Refused: the risk meter locked this session ({reason}), so it takes no agent input until a person resets the meter in the LinXTerm window."));
                }
                let rules_host = self
                    .origins
                    .get(id)
                    .and_then(|s| s.as_ref())
                    .map_or("localhost".to_string(), |s| s.host.clone());
                let policy = self
                    .approvals
                    .policy()
                    .map(|policy| policy.for_host(Some(&rules_host)));
                let line = self.lines.entry(id.to_string()).or_default().clone();
                let checked =
                    approvals::check_input(&policy, &line, typed.as_deref(), key.as_deref());
                let mut risk_report = Value::Null;
                if let Some(checked) = checked {
                    let (name, protocol, terminal) = self
                        .terminals
                        .get_mut(id)
                        .ok_or("The shared GUI tab was closed.")?;
                    let tab = name.clone();
                    let protocol = protocol.clone();
                    let screen = terminal.live_text();
                    let secret = approvals::looks_like_secret_prompt(&screen);
                    let generation = terminal.connection_generation.clone();
                    let host = self
                        .origins
                        .get(id)
                        .and_then(|s| s.as_ref())
                        .map_or("this computer".to_string(), |s| s.host.clone());
                    // What is typed at a password prompt is never scored or kept.
                    let decision = if secret {
                        checked.decision.clone()
                    } else {
                        self.risk.open(id, &host);
                        let origin = self.origins.get(id).and_then(|s| s.as_ref());
                        self.risk.set_place(
                            id,
                            crate::risk::Place {
                                session: origin.map(|s| s.id.clone()),
                                folder: origin.map(|s| s.folder.clone()).unwrap_or_default(),
                            },
                        );
                        // With a reviewer of the person's own, the input waits, as for a person,
                        // while it is asked; a line that locks does not wait.
                        if let Some(config) = self.risk.second_opinion().cloned() {
                            let now = crate::risk::now();
                            let preview = self.risk.preview(
                                id,
                                &checked.lines,
                                &crate::risk::Context::default(),
                                now,
                            );
                            if preview.scored && preview.level != crate::risk::Level::Lock {
                                let (preset, _) = self.risk.chosen(id);
                                let origin = self.origins.get(id).and_then(|s| s.as_ref());
                                let question = crate::risk::opinion::Question {
                                    command: checked.lines.join("\n"),
                                    tab: tab.clone(),
                                    host: host.clone(),
                                    recent: self.risk.recent_lines(id, 8),
                                    preset: format!("{} ({})", preset.name, preset.description),
                                    guide: guide_for(self.approvals.directory(), origin, &protocol),
                                    builtin: format!(
                                        "{:.0}% ({})",
                                        preview.score,
                                        preview
                                            .reasons
                                            .first()
                                            .cloned()
                                            .unwrap_or_else(|| "looks around".into())
                                    ),
                                    output: screen,
                                };
                                let prompt = crate::risk::opinion::question(&config, &question);
                                let vault_key = if config.key {
                                    crate::credentials::saved_secret(crate::risk::opinion::KEY_NAME)
                                        .ok()
                                        .flatten()
                                } else {
                                    None
                                };
                                let label = config.label();
                                let limit = config.limit();
                                let (sender, receiver) = std::sync::mpsc::channel();
                                std::thread::spawn(move || {
                                    let answer = crate::risk::opinion::ask(
                                        &config,
                                        vault_key.as_ref().map(|k| k.as_str()),
                                        &prompt,
                                    );
                                    let _ = sender.send(answer);
                                });
                                let request = self.approvals.start_review();
                                self.held.insert(
                                    request,
                                    Held {
                                        terminal: id.to_string(),
                                        generation,
                                        bytes: text,
                                        paste,
                                        text: typed,
                                        key,
                                        reviewed: true,
                                    },
                                );
                                self.reviews.insert(
                                    request,
                                    ReviewJob {
                                        lines: checked.lines.clone(),
                                        decision: checked.decision.clone(),
                                        tab,
                                        host,
                                        answer: receiver,
                                        started: std::time::Instant::now(),
                                        limit,
                                    },
                                );
                                self.last_agent_action =
                                    format!("Agent input waiting for your reviewer · {id}");
                                return Ok(json!({
                                    "terminal_id":id,"queued":false,"approval":"waiting","approval_id":request,
                                    "reason":format!("The risk meter is asking the owner's reviewer ({label}), for up to {} seconds. Use check_approval to see the answer.", limit.as_secs()),
                                    "risk":preview.report(),
                                }));
                            }
                        }
                        let assessment = self.risk.review(
                            id,
                            &checked.lines,
                            &crate::risk::Context::default(),
                            crate::risk::now(),
                        );
                        risk_report = assessment.report();
                        match crate::risk::gate(checked.decision.clone(), &assessment) {
                            Ok(decision) => decision,
                            Err(reason) => {
                                self.risk.not_sent(id, "refused: session locked");
                                if !line.current().is_empty() {
                                    if let Some((_, _, terminal)) = self.terminals.get_mut(id) {
                                        let keys =
                                            self.lines.entry(id.to_string()).or_default().erase();
                                        let _ = terminal.send(&keys, false);
                                    }
                                }
                                self.last_agent_action =
                                    format!("Agent input refused by the risk meter · {id}");
                                return Err(format!("Refused: {reason}"));
                            }
                        }
                    };
                    match self.approvals.request(
                        &tab,
                        &host,
                        &checked.lines.join(" ; "),
                        &decision,
                        secret,
                    ) {
                        Gate::Go => {
                            if !secret {
                                self.risk.sent(id, "sent", crate::risk::now());
                            }
                        }
                        Gate::Refused(reason) => {
                            self.risk.not_sent(id, "refused by the approval list");
                            // What was typed for this line must not run by a later Return.
                            if !line.current().is_empty() {
                                if let Some((_, _, terminal)) = self.terminals.get_mut(id) {
                                    let keys =
                                        self.lines.entry(id.to_string()).or_default().erase();
                                    let _ = terminal.send(&keys, false);
                                }
                            }
                            return Err(format!("Refused: {reason}"));
                        }
                        Gate::Waiting {
                            id: request,
                            reason,
                        } => {
                            self.held.insert(
                                request,
                                Held {
                                    terminal: id.to_string(),
                                    generation,
                                    bytes: text,
                                    paste,
                                    text: typed,
                                    key,
                                    reviewed: false,
                                },
                            );
                            self.last_agent_action =
                                format!("Agent request waiting for approval · {id}");
                            return Ok(
                                json!({"terminal_id":id,"queued":false,"approval":"waiting","approval_id":request,"reason":reason,"risk":risk_report}),
                            );
                        }
                    }
                }
                let (_, _, terminal) = self
                    .terminals
                    .get_mut(id)
                    .ok_or("The shared GUI tab was closed.")?;
                terminal.send(&text, paste)?;
                let line = self.lines.entry(id.to_string()).or_default();
                if let Some(typed) = &typed {
                    line.sent_text(typed);
                }
                if let Some(key) = &key {
                    line.sent_key(key);
                }
                self.last_agent_action = format!("Agent input queued · {id}");
                let mut sent = json!({"terminal_id":id,"queued":true});
                if !risk_report.is_null() {
                    sent["risk"] = risk_report;
                }
                if let Some(quiet) = no_reply {
                    sent["warning"] = json!(quiet.for_agent());
                }
                Ok(sent)
            }
            _ => unreachable!(),
        }
    }
}
fn boolean(a: &Value, key: &str, default: bool) -> Result<bool, String> {
    a.get(key).map_or(Ok(default), |v| {
        v.as_bool()
            .ok_or_else(|| format!("{key} must be a boolean."))
    })
}
