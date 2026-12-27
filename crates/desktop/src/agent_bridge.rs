use super::*;
use linxterm_core::agent_bridge::{Bridge, Profile};
use serde_json::{json, Value};
#[derive(Default)]
pub(super) struct AgentState {
    pub profile: Option<Profile>,
    pub retries: BTreeMap<u64, super::agent_retry::HeldRetry>,
    pub workspace_held: BTreeMap<u64, super::agent_workspace::HeldWorkspace>,
    pub workspace_commands: super::agent_workspace::WorkspaceCommands,
    pub error: String,
    next_check: Option<std::time::Instant>,
    suspended: bool,
    pause_until: Option<std::time::Instant>,
    /// The check that the adapter starts, running apart so that it cannot hold up the window.
    setup_check: Option<std::sync::mpsc::Receiver<Result<usize, String>>>,
    setup_result: Option<Value>,
    /// "Test the reviewer" of the risk meter, running apart from the window.
    reviewer_test: Option<std::sync::mpsc::Receiver<Value>>,
    reviewer_test_result: Option<Value>,
    /// The window's arrangement as it last reported it, for read_gui_workspace.
    pub arrangement: Value,
    /// VPN phases, downloads and report runs as agents were last told of them.
    pub watched: linxterm_core::agent_events::Watched,
    pub next_watch: Option<std::time::Instant>,
    /// Folder comparisons agents started on two file panels.
    pub compares: BTreeMap<u64, super::agent_arrangement::PendingCompare>,
    pub next_compare: u64,
}
impl qobject::SessionManager {
    pub(super) fn agent_directory(&self) -> Result<PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .ok_or("Application data unavailable.".into())
    }
    /// Tells the approvals where the rules and the action log live, once the data folder is known.
    fn approvals_ready(mut self: Pin<&mut Self>) {
        if self.rust().live.approvals.directory().is_none() {
            if let Ok(directory) = self.agent_directory() {
                self.as_mut()
                    .rust_mut()
                    .live
                    .approvals
                    .set_directory(directory.clone());
                self.as_mut().rust_mut().live.risk.set_directory(directory);
            }
        }
    }
    /// The page for setting up AI apps. Only the window reaches this: no agent operation does.
    fn agent_setup(mut self: Pin<&mut Self>, command: &str, a: &Value) -> Result<Value, String> {
        use linxterm_core::agent_setup as setup;
        let homes = setup::Homes::from_env()?;
        let current = std::env::current_exe().map_err(|_| "Cannot locate this program.")?;
        let adapter = setup::adapter_command(&current)?;
        let directory = self.agent_directory()?;
        let endpoint = directory.join("agent.endpoint");
        let entry = setup::Entry::new(
            &adapter,
            &endpoint,
            a["input"].as_bool().unwrap_or(false),
            a["local"].as_bool().unwrap_or(false),
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let available = adapter.is_file();
        match command {
            "setup_install" => {
                if !available {
                    return Err(format!(
                        "LinXTerm's adapter is not at {}, so apps could not start it. Install LinXTerm first.",
                        adapter.display()
                    ));
                }
                if let Some(problem) = linxterm_core::mac_app::passing_place(&adapter) {
                    return Err(problem.into());
                }
                let client = setup::find(&homes, &directory, a["id"].as_str().unwrap_or(""))?;
                let done = setup::install(&client, &entry, now)?;
                let (sender, receiver) = std::sync::mpsc::channel();
                let tried = entry.clone();
                std::thread::spawn(move || {
                    let _ = sender.send(setup::try_entry(&tried));
                });
                let state = &mut self.as_mut().rust_mut().agent_state;
                state.setup_check = Some(receiver);
                state.setup_result = None;
                Ok(json!({"done":done}))
            }
            "setup_remove" => {
                let client = setup::find(&homes, &directory, a["id"].as_str().unwrap_or(""))?;
                Ok(json!({"done":setup::remove(&client, now)?}))
            }
            "setup_add" => {
                let app: setup::CustomApp = serde_json::from_value(a["app"].clone())
                    .map_err(|_| "That app is not described as it should be.")?;
                Ok(json!({"app":setup::add_custom(&directory, app)?}))
            }
            "setup_forget" => {
                setup::forget_custom(&directory, a["id"].as_str().unwrap_or(""))?;
                Ok(json!({}))
            }
            _ => {
                let finished = self
                    .rust()
                    .agent_state
                    .setup_check
                    .as_ref()
                    .and_then(|r| r.try_recv().ok());
                if let Some(result) = finished {
                    let state = &mut self.as_mut().rust_mut().agent_state;
                    state.setup_check = None;
                    state.setup_result = Some(match result {
                        Ok(tools) => json!({"ok":true,"tools":tools}),
                        Err(error) => json!({"ok":false,"error":error}),
                    });
                }
                let apps = setup::statuses(&homes, &directory, &entry);
                let state = &self.rust().agent_state;
                Ok(json!({
                    "apps":apps,
                    "custom_error":setup::custom_apps(&directory).err(),
                    "adapter":adapter,
                    "adapter_available":available,
                    "checking":state.setup_check.is_some(),
                    "check":state.setup_result,
                }))
            }
        }
    }
    pub(super) fn global_agent_enabled(&self) -> bool {
        !self.rust().agent_state.suspended
            && self
                .rust()
                .agent_state
                .profile
                .as_ref()
                .is_some_and(|p| p.enabled)
    }
    pub(super) fn sync_agent_policy(mut self: Pin<&mut Self>, force: bool) {
        let now = std::time::Instant::now();
        if !force && self.rust().agent_state.next_check.is_some_and(|t| now < t) {
            return;
        }
        self.as_mut().rust_mut().agent_state.next_check =
            Some(now + std::time::Duration::from_millis(300));
        let Ok(directory) = self.agent_directory() else {
            return;
        };
        let loaded = if self.rust().agent_state.profile.is_some() {
            Profile::read(&directory)
        } else {
            Profile::load(&directory)
        };
        let profile = match loaded {
            Ok(p) => p,
            Err(error) => {
                let mut owner = self.as_mut().rust_mut();
                owner.live.set_global_policy(false, false);
                owner.live.revoke_all();
                owner.agent_bridge = None;
                owner.agent_state.error = error;
                return;
            }
        };
        let changed = self
            .rust()
            .agent_state
            .profile
            .as_ref()
            .is_some_and(|p| p != &profile);
        if changed {
            let mut owner = self.as_mut().rust_mut();
            owner.live.revoke_all();
            owner.agent_bridge = None;
        }
        self.as_mut().rust_mut().agent_state.profile = Some(profile.clone());
        let enabled = profile.enabled && !self.rust().agent_state.suspended;
        self.as_mut()
            .rust_mut()
            .live
            .set_global_policy(enabled, profile.input);
        if enabled && self.rust().agent_bridge.is_none() {
            match Bridge::start_global(&directory) {
                Ok(bridge) => {
                    let mut owner = self.as_mut().rust_mut();
                    owner.agent_bridge = Some(bridge);
                    owner.agent_state.error.clear();
                }
                Err(error) => {
                    self.as_mut().rust_mut().agent_state.error = error;
                    self.as_mut().rust_mut().agent_state.next_check =
                        Some(now + std::time::Duration::from_secs(1));
                }
            }
        }
    }
    fn agent_snapshot(&self) -> Result<Value, String> {
        let directory = self.agent_directory()?;
        let current = std::env::current_exe().map_err(|_| "Cannot locate the MCP command.")?;
        // Without a command the page still has to say who has access.
        let (adapter, problem) = match linxterm_core::agent_setup::adapter_command(&current) {
            Ok(adapter) => (adapter, String::new()),
            Err(problem) => (PathBuf::new(), problem),
        };
        let command = if adapter.is_file() || !problem.is_empty() {
            adapter
        } else {
            // A build that is not packaged, or an installation without its launcher.
            let deployed = current.with_file_name(if cfg!(windows) {
                "LinXTerm-MCP.exe"
            } else {
                "LinXTerm-MCP"
            });
            if deployed.is_file() {
                deployed
            } else {
                current.with_file_name(if cfg!(windows) {
                    "linxterm-cli.exe"
                } else {
                    "linxterm-cli"
                })
            }
        };
        let profile = self.rust().agent_state.profile.as_ref();
        Ok(
            json!({"endpoint":self.rust().agent_bridge.as_ref().map(|b|b.path().to_string_lossy().to_string()),"endpoint_path":directory.join("agent.endpoint"),"command":command,"command_problem":problem,
            "global_enabled":profile.is_some_and(|p|p.enabled),"global_input":profile.is_some_and(|p|p.input),"profile_id":profile.map(|p|&p.id),"listening":self.rust().agent_bridge.is_some(),"error":self.rust().agent_state.error,"suspended":self.rust().agent_state.suspended,
            "grants":self.rust().live.grants(),"desktop_count":self.rust().desktops.len(),"last_action":self.rust().live.last_agent_action,"scope":"GUI local/SSH terminal read/input, existing monitoring, and connected visible RDP screenshots/mouse/keyboard, and connected file panels (changes need input). Global read access can inspect saved layouts. Global input access can request an approved change to automatic retries."}),
        )
    }
    pub fn agent_action(mut self: Pin<&mut Self>, command: &QString, payload: &QString) -> QString {
        self.as_mut().approvals_ready();
        let outcome = (|| -> Result<Value, String> {
            let a: Value = serde_json::from_str(&payload.to_string())
                .map_err(|_| "Invalid agent access request.")?;
            match command.to_string().as_str() {
                "policy" | "reset" => {
                    let enabled = a["enabled"]
                        .as_bool()
                        .ok_or("Choose global access enabled or disabled.")?;
                    let input = a["input"]
                        .as_bool()
                        .ok_or("Choose read-only or terminal/RDP input.")?;
                    {
                        let mut owner = self.as_mut().rust_mut();
                        owner.agent_state.suspended = true;
                        owner.live.set_global_policy(false, false);
                        owner.live.revoke_all();
                        owner.agent_bridge = None;
                    }
                    Profile::update(
                        &self.agent_directory()?,
                        enabled,
                        input,
                        command.to_string() == "reset",
                    )?;
                    self.as_mut().rust_mut().agent_state.suspended = false;
                    self.as_mut().sync_agent_policy(true);
                }
                // Retained temporary grants are separate from the saved global policy.
                "grant" => {
                    let id = a["id"].as_str().ok_or("Choose an open local/SSH tab.")?;
                    let input = a["input"].as_bool().ok_or("Choose read or input access.")?;
                    if !self.rust().live.terminals.contains_key(id) {
                        return Err("Temporary grants are for local/SSH terminals. Use global access for RDP.".into());
                    }
                    if self.rust().agent_bridge.is_none() {
                        let bridge = Bridge::start(&self.agent_directory()?)?;
                        self.as_mut().rust_mut().agent_bridge = Some(bridge);
                    }
                    if let Some(bridge) = &self.rust().agent_bridge {
                        bridge.invalidate_pending();
                    }
                    self.as_mut().rust_mut().live.grant(id, input)?;
                }
                "revoke" => {
                    if self.global_agent_enabled() {
                        return Err(
                            "Use the global disable control to revoke global access.".into()
                        );
                    }
                    if let Some(bridge) = &self.rust().agent_bridge {
                        bridge.invalidate_pending();
                    }
                    self.as_mut()
                        .rust_mut()
                        .live
                        .revoke(a["id"].as_str().ok_or("Choose a tab.")?);
                    if self
                        .rust()
                        .live
                        .grants()
                        .as_array()
                        .is_some_and(|g| g.is_empty())
                    {
                        self.as_mut().rust_mut().agent_bridge = None;
                    }
                }
                "stop" => {
                    if self.global_agent_enabled() {
                        Profile::update(
                            &self.agent_directory()?,
                            false,
                            self.rust()
                                .agent_state
                                .profile
                                .as_ref()
                                .is_some_and(|p| p.input),
                            false,
                        )?;
                    }
                    {
                        let mut owner = self.as_mut().rust_mut();
                        owner.live.set_global_policy(false, false);
                        owner.live.revoke_all();
                        owner.agent_bridge = None;
                    }
                    self.as_mut().sync_agent_policy(true);
                }
                "status" => (),
                "commands_take" => return Ok(self.as_mut().take_workspace_commands()),
                // The window's arrangement, whenever it changes.
                "arrangement" => {
                    self.as_mut().note_arrangement(a.clone());
                    return Ok(json!({}));
                }
                "command_done" => {
                    self.as_mut().finish_workspace_command(&a);
                    return Ok(json!({}));
                }
                "setup_list" | "setup_install" | "setup_remove" | "setup_add" | "setup_forget" => {
                    return self.as_mut().agent_setup(&command.to_string(), &a);
                }
                "approvals" => {
                    let mut owner = self.as_mut().rust_mut();
                    owner.live.approvals.expire();
                    owner.live.settle_approvals();
                    let center = &owner.live.approvals;
                    return Ok(json!({
                        "pending":center.pending(),
                        "approve_all":center.approve_all(),
                        "logged":center.logged(),
                        "log_folder":center.log_folder().map(|p| p.to_string_lossy().to_string()),
                    }));
                }
                // The risk meter: only the window reaches these; no agent operation does.
                "risk_status" => {
                    let tab = a["tab"].as_str().unwrap_or("");
                    // Where the tab's session is saved, for the preset chosen for it.
                    let place = {
                        let owner = self.rust();
                        let origin = owner.live.origins.get(tab).and_then(|s| s.as_ref());
                        linxterm_core::risk::Place {
                            session: origin.map(|s| s.id.clone()),
                            folder: origin.map(|s| s.folder.clone()).unwrap_or_default(),
                        }
                    };
                    if !tab.is_empty() {
                        self.as_mut().rust_mut().live.risk.set_place(tab, place);
                    }
                    return Ok(self
                        .rust()
                        .live
                        .risk
                        .status(tab, linxterm_core::risk::now()));
                }
                "risk_settings" => {
                    // What is given replaces what is saved, part by part: the levels alone leave
                    // the presets and the reviewer as they are.
                    let mut merged = serde_json::to_value(self.rust().live.risk.settings())
                        .map_err(|e| e.to_string())?;
                    let given = a["settings"]
                        .as_object()
                        .ok_or("Give the risk meter's settings.")?;
                    for (name, value) in given {
                        merged[name] = value.clone();
                    }
                    let settings: linxterm_core::risk::Settings = serde_json::from_value(merged)
                        .map_err(|error| format!("Check the settings: {error}"))?;
                    self.as_mut().rust_mut().live.risk.save_settings(settings)?;
                    return Ok(json!({"saved":true}));
                }
                "risk_presets" => {
                    let settings = self.rust().live.risk.settings().clone();
                    let builtin = linxterm_core::risk::presets::builtin_ids();
                    let key_saved = linxterm_core::credentials::saved_secret(
                        linxterm_core::risk::opinion::KEY_NAME,
                    )
                    .ok()
                    .flatten()
                    .is_some();
                    return Ok(json!({
                        "presets":settings.all_presets().into_iter().map(|p| {
                            let mut v = json!(p);
                            v["builtin"] = json!(builtin.contains(&p.id.as_str()));
                            v
                        }).collect::<Vec<_>>(),
                        "settings":settings,
                        "areas":linxterm_core::risk::AREAS.iter().filter(|a| **a != linxterm_core::risk::Area::Inspect).map(|a| json!({"id":a,"label":a.label()})).collect::<Vec<_>>(),
                        "default_prompt":linxterm_core::risk::opinion::DEFAULT_PROMPT,
                        "key_saved":key_saved,
                        "limits":{"least_weight":linxterm_core::risk::presets::LEAST_WEIGHT,"most_weight":linxterm_core::risk::presets::MOST_WEIGHT,"most_lowered":linxterm_core::risk::presets::MOST_LOWERED,"never_lowered":linxterm_core::risk::presets::NEVER_LOWERED},
                    }));
                }
                // The reviewer's key goes to the system vault and never comes back to the window.
                "risk_reviewer_key" => {
                    let key = a["key"].as_str().unwrap_or("").trim();
                    if key.is_empty() {
                        linxterm_core::credentials::forget(linxterm_core::risk::opinion::KEY_NAME)?;
                        return Ok(json!({"saved":false}));
                    }
                    if key.len() > 4096 || key.chars().any(char::is_control) {
                        return Err("That key is not valid.".into());
                    }
                    linxterm_core::credentials::save_secret(
                        linxterm_core::risk::opinion::KEY_NAME,
                        key,
                    )?;
                    return Ok(json!({"saved":true}));
                }
                "risk_test" => {
                    let config: linxterm_core::risk::opinion::Config =
                        serde_json::from_value(a["reviewer"].clone())
                            .map_err(|error| format!("Check the reviewer: {error}"))?;
                    if !config.active() {
                        return Err("Choose a reviewer to test.".into());
                    }
                    config.validate()?;
                    let typed = a["key"].as_str().unwrap_or("").trim().to_string();
                    let key = if !typed.is_empty() {
                        Some(zeroize::Zeroizing::new(typed))
                    } else if config.key {
                        linxterm_core::credentials::saved_secret(
                            linxterm_core::risk::opinion::KEY_NAME,
                        )
                        .ok()
                        .flatten()
                    } else {
                        None
                    };
                    let (sender, receiver) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = sender.send(linxterm_core::risk::opinion::try_samples(
                            &config,
                            key.as_ref().map(|k| k.as_str()),
                        ));
                    });
                    let mut owner = self.as_mut().rust_mut();
                    owner.agent_state.reviewer_test = Some(receiver);
                    owner.agent_state.reviewer_test_result = None;
                    return Ok(json!({"started":true}));
                }
                "risk_test_status" => {
                    let mut owner = self.as_mut().rust_mut();
                    let state = &mut owner.agent_state;
                    if let Some(receiver) = &state.reviewer_test {
                        match receiver.try_recv() {
                            Ok(result) => {
                                state.reviewer_test = None;
                                state.reviewer_test_result = Some(result);
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                state.reviewer_test = None;
                                state.reviewer_test_result =
                                    Some(json!({"error":"The test stopped."}));
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    return Ok(json!({
                        "running":state.reviewer_test.is_some(),
                        "result":state.reviewer_test_result,
                    }));
                }
                "risk_reset" => {
                    let tab = a["tab"].as_str().ok_or("Choose a tab.")?;
                    self.as_mut().rust_mut().live.risk.reset(tab);
                    return Ok(json!({"reset":true}));
                }
                "risk_purpose" => {
                    let tab = a["tab"].as_str().ok_or("Choose a tab.")?;
                    let purpose: Option<linxterm_core::risk::Purpose> =
                        serde_json::from_value(a["purpose"].clone())
                            .map_err(|error| format!("Check the purpose: {error}"))?;
                    if let Some(purpose) = &purpose {
                        if purpose.folders.iter().any(|f| {
                            let f = f.trim();
                            !(f.starts_with('/')
                                || f.get(1..3) == Some(":\\")
                                || f.get(1..3) == Some(":/"))
                        }) {
                            return Err(
                                "Folders must be absolute, such as /srv/app or C:\\Data.".into()
                            );
                        }
                    }
                    self.as_mut().rust_mut().live.risk.set_purpose(tab, purpose);
                    return Ok(json!({"saved":true}));
                }
                "risk_suggest" => {
                    let (areas, unsure) =
                        linxterm_core::risk::suggest_areas(a["text"].as_str().unwrap_or(""));
                    return Ok(json!({"areas":areas,"unsure":unsure}));
                }
                "risk_areas" => {
                    return Ok(json!(linxterm_core::risk::AREAS
                        .iter()
                        .map(|a| json!({"id":a,"label":a.label(),"tier":a.tier()}))
                        .collect::<Vec<_>>()));
                }
                "action_log" => {
                    let limit = a["limit"].as_u64().unwrap_or(200).clamp(1, 1000) as usize;
                    return Ok(json!({
                        "entries":self.rust().live.approvals.recent_actions(limit),
                    }));
                }
                "approval_answer" => {
                    let id = a["id"].as_u64().ok_or("Choose a request.")?;
                    let allow = a["allow"].as_bool().ok_or("Choose allow or deny.")?;
                    let mut owner = self.as_mut().rust_mut();
                    owner.live.approvals.answer(id, allow)?;
                    owner.live.settle_approvals();
                    return Ok(json!({"answered":true}));
                }
                "approve_all" => {
                    let on = a["on"].as_bool().ok_or("Choose on or off.")?;
                    let mut owner = self.as_mut().rust_mut();
                    owner.live.approvals.set_approve_all(on);
                    owner.live.settle_approvals();
                    return Ok(json!({"approve_all":on}));
                }
                "policy_read" => {
                    let center = &self.rust().live.approvals;
                    return Ok(match center.policy() {
                        Ok(policy) => json!({"policy":policy}),
                        Err(error) => {
                            json!({"policy":linxterm_core::approvals::Policy::default(),"error":error})
                        }
                    });
                }
                "policy_defaults" => {
                    return Ok(json!({"policy":linxterm_core::approvals::Policy::default()}))
                }
                "policy_save" => {
                    let policy: linxterm_core::approvals::Policy =
                        serde_json::from_value(a["policy"].clone())
                            .map_err(|error| format!("Check the rules: {error}"))?;
                    self.rust().live.approvals.save_policy(&policy)?;
                    return Ok(json!({"saved":true}));
                }
                "policy_try" => {
                    let policy: linxterm_core::approvals::Policy =
                        serde_json::from_value(a["policy"].clone())
                            .map_err(|error| format!("Check the rules: {error}"))?;
                    policy.validate()?;
                    let host = a["host"].as_str().map(str::trim).filter(|h| !h.is_empty());
                    let decision = linxterm_core::approvals::decide_try(
                        &policy,
                        a["line"].as_str().unwrap_or(""),
                        host,
                    );
                    return Ok(
                        json!({"verdict":decision.verdict,"reason":decision.reason,"near_block":decision.near_block,"under_approve_all":decision.outcome(true)}),
                    );
                }
                _ => return Err("Unknown agent access action.".into()),
            }
            self.agent_snapshot()
        })();
        QString::from(
            match outcome {
                Ok(v) => json!({"ok":true,"value":v}),
                Err(error) => json!({"ok":false,"error":error}),
            }
            .to_string()
            .as_str(),
        )
    }
    pub(super) fn pump_agents(mut self: Pin<&mut Self>) {
        self.as_mut().approvals_ready();
        if self
            .rust()
            .agent_state
            .pause_until
            .is_some_and(|t| std::time::Instant::now() < t)
        {
            return;
        }
        let blocked = [
            self.rust().recording_target.to_string(),
            self.rust().playing_target.to_string(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
        self.as_mut().rust_mut().live.input_blocked = blocked;
        self.as_mut().rust_mut().live.settle_approvals();
        if !self.rust().agent_state.retries.is_empty() {
            self.as_mut().prune_agent_retries();
        }
        if !self.rust().agent_state.workspace_held.is_empty() {
            self.as_mut().prune_agent_workspace();
        }
        self.as_mut().rust_mut().live.approvals.purge_old_logs();
        self.as_mut().watch_for_agents();
        for _ in 0..8 {
            let pending = self
                .rust()
                .agent_bridge
                .as_ref()
                .and_then(|b| b.next_request());
            let Some(pending) = pending else { break };
            // Locked, LinXTerm answers no agent: what it shows is behind the sign-in.
            if self.app_locked() {
                pending
                    .execute(|_, _| Err(linxterm_core::agent_bridge::unreachable::LOCKED.into()));
                continue;
            }
            pending.execute(|operation, arguments| {
                let outcome = {
                    if operation.starts_with("desktop_") {
                        self.as_mut().desktop_operation(operation, arguments)
                    } else if operation.starts_with("files_") {
                        self.as_mut().files_operation(operation, arguments)
                    } else if operation.starts_with("database_") {
                        self.as_mut().database_operation(operation, arguments)
                    } else if matches!(operation, "retry_control" | "retry_control_finish") {
                        self.as_mut().agent_retry(operation, arguments)
                    } else if matches!(
                        operation,
                        "workspace_control" | "workspace_control_finish" | "workspace_result"
                    ) {
                        self.as_mut().agent_workspace(operation, arguments)
                    } else if operation == "saved_list" {
                        self.as_ref().saved_list()
                    } else if operation == "browser_list" {
                        if self.rust().live.desktop_permission().is_none() {
                            Err("Enable global agent access in the window.".into())
                        } else {
                            Ok(self.as_ref().browser_list())
                        }
                    } else if operation == "vpn_read" {
                        if self.rust().live.desktop_permission().is_none() {
                            Err("Enable global agent access in the window.".into())
                        } else {
                            self.as_ref().vpn_for_agent()
                        }
                    } else if operation == "workspace_read" {
                        self.as_ref().workspace_read()
                    } else if operation == "layout_inspection" {
                        self.as_ref().inspect_layouts(arguments)
                    } else if operation == "reports_read" {
                        self.as_mut().reports_for_agent(arguments)
                    } else if operation == "tools_read" {
                        self.as_mut().tools_for_agent(arguments)
                    } else if operation == "list" {
                        let mut owner = self.as_mut().rust_mut();
                        let mut value = owner.live.agent_operation(operation, arguments)?;
                        let global = owner.live.desktop_permission();
                        value["layout_inspection"] = json!(global.is_some());
                        value["retry_control"] = json!(global == Some(true));
                        value["workspace_control"] = json!(global == Some(true));
                        Ok(value)
                    } else {
                        self.as_mut()
                            .rust_mut()
                            .live
                            .agent_operation(operation, arguments)
                    }
                };
                // An agent's operation on an audited session's tab goes into its record.
                self.as_mut().audit_agent(operation, arguments, &outcome);
                outcome
            });
        }
    }
}
