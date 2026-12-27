//! Polling reports while the window runs. A report names saved SSH sessions and what to measure;
//! polls sign in with the sessions' saved passwords on worker threads and read the systems'
//! measurements through SFTP. Scheduling, or widening a schedule, needs the master password, and
//! schedules wait for it at start; agents can read reports and alerts but never change them.
//! The scheduler itself is the core's, which the background program also runs while the window is
//! closed: the window marks itself open, and that program then waits.
use super::*;
use linxterm_core::alert_delivery::{self, Destination};
use linxterm_core::report_history;
use linxterm_core::report_scheduler::{self, Host, Scheduler};
use linxterm_core::reports::{self, Metric, Poll, Report, Saved};
use linxterm_core::reports_service;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};

#[derive(Default)]
pub(super) struct ReportsState {
    pub(super) saved: Option<Saved>,
    scheduler: Scheduler,
    /// Scheduled reports run only once the master password has been entered in this run of
    /// LinXTerm. The Passwords window locks the vault whenever it closes, so locking does not
    /// stop them: Pause all does.
    schedules_allowed: bool,
    /// A master password remembered in the system's credential store, being checked at the start.
    remembered_check: Option<std::sync::mpsc::Receiver<Result<bool, String>>>,
    remembered_checked: bool,
    paused: bool,
    last_tick: Option<Instant>,
    /// Whether the newest run of each report has been read back from the history.
    history_loaded: bool,
    /// Whether the alerts the background program raised while the window was closed were taken.
    closed_alerts_taken: bool,
}

fn new_id() -> String {
    format!(
        "r{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

impl qobject::SessionManager {
    pub(super) fn reports_path(&self) -> Result<PathBuf, String> {
        Ok(self.agent_directory()?.join("reports.json"))
    }

    /// Where finished runs are kept.
    fn history_folder(&self) -> Result<PathBuf, String> {
        Ok(self.agent_directory()?.join("report-results"))
    }

    /// The reports' clock: the computer's.
    fn report_now(&self) -> u64 {
        reports::now_seconds()
    }

    fn reports_saved(mut self: Pin<&mut Self>) -> Result<Saved, String> {
        if let Some(saved) = &self.rust().reports.saved {
            return Ok(saved.clone());
        }
        let saved = Saved::load(&self.reports_path()?)?;
        self.as_mut().rust_mut().reports.saved = Some(saved.clone());
        Ok(saved)
    }

    /// Saved SSH and SFTP sessions a report can poll, by id: their names.
    fn report_systems(&self) -> BTreeMap<String, String> {
        report_scheduler::systems(&self.rust().store.sessions)
    }

    /// What the scheduler needs of this window, owned.
    fn report_host(&self) -> Host {
        Host {
            now: self.report_now(),
            // Through its VPN while that is connected; while it is not, the poll says so.
            sessions: self
                .rust()
                .store
                .sessions
                .iter()
                .map(|s| self.vpn_route(s.clone()).unwrap_or_else(|_| s.clone()))
                .collect(),
            history: self.history_folder().ok(),
        }
    }

    /// Once at the start: a master password the person chose to remember in the system's credential
    /// store is checked, off this thread, and lets scheduled reports run. It opens nothing else:
    /// the vault of passwords stays locked. One that no longer matches is forgotten.
    fn check_remembered_master(mut self: Pin<&mut Self>) {
        if self.rust().reports.schedules_allowed {
            return;
        }
        if let Some(check) = &self.rust().reports.remembered_check {
            match check.try_recv() {
                Ok(Ok(true)) => {
                    let mut owner = self.as_mut().rust_mut();
                    owner.reports.schedules_allowed = true;
                    owner.reports.remembered_check = None;
                }
                Ok(Ok(false)) => {
                    // Changed since it was remembered: it is forgotten, and asked for again.
                    if let Ok(directory) = self.agent_directory() {
                        let _ = linxterm_core::credentials::forget(
                            &reports_service::remembered_master_key(&directory),
                        );
                    }
                    self.as_mut().rust_mut().reports.remembered_check = None;
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.as_mut().rust_mut().reports.remembered_check = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            return;
        }
        if self.rust().reports.remembered_checked {
            return;
        }
        self.as_mut().rust_mut().reports.remembered_checked = true;
        let Ok(directory) = self.agent_directory() else {
            return;
        };
        if !linxterm_core::credentials::vault::master_exists(&directory) {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(reports_service::remembered_master_ok(&directory));
        });
        self.as_mut().rust_mut().reports.remembered_check = Some(receiver);
    }

    /// Runs the reports a step: results of polls that ended, periods that ended, and polls that
    /// are due. Returns what the status bar shows, and alerts raised since the last step.
    fn reports_tick(mut self: Pin<&mut Self>) -> Value {
        let unlocked = self.vault_unlocked();
        if unlocked && !self.rust().reports.schedules_allowed {
            self.as_mut().rust_mut().reports.schedules_allowed = true;
        }
        self.as_mut().check_remembered_master();
        self.as_mut().rust_mut().reports.last_tick = Some(Instant::now());
        // The window is open: the background program, if it runs, leaves the polling to it.
        if let Ok(directory) = self.agent_directory() {
            reports_service::mark_window(&directory);
            if !self.rust().reports.closed_alerts_taken {
                self.as_mut().rust_mut().reports.closed_alerts_taken = true;
                reports_service::renew_autostart(&directory);
                let taken = reports_service::take_closed_alerts(&directory);
                let alerts = &mut self.as_mut().rust_mut().reports.scheduler.alerts;
                alerts.splice(0..0, taken);
                let excess = alerts.len().saturating_sub(report_scheduler::MOST_ALERTS);
                alerts.drain(..excess);
            }
        }
        // Without the reports there is nothing to poll, and nothing to say how long to keep what was
        // recorded: a file that cannot be read must not cost the history.
        let saved = match self.as_mut().reports_saved() {
            Ok(saved) => saved,
            Err(problem) => {
                let state = &self.rust().reports;
                return json!({
                    "polling": 0,
                    "running": 0,
                    "scheduled": 0,
                    "waiting_for_master": false,
                    "paused": state.paused,
                    "unseen_alerts": state.scheduler.alerts.iter().filter(|a| !a.seen).count(),
                    "raised": [],
                    "problem": problem,
                });
            }
        };
        let host = self.report_host();
        let scheduled = self.rust().reports.schedules_allowed && !self.rust().reports.paused;
        let mut scheduler = std::mem::take(&mut self.as_mut().rust_mut().reports.scheduler);
        let tick = scheduler.tick(&host, &saved, scheduled);
        self.as_mut().rust_mut().reports.scheduler = scheduler;
        self.as_mut().report_events(&tick.raised);
        let state = &self.rust().reports;
        let count = saved.reports.iter().filter(|r| r.period.is_some()).count();
        json!({
            "polling": tick.polling,
            "running": tick.running,
            "scheduled": count,
            "waiting_for_master": count > 0 && !state.schedules_allowed,
            "paused": state.paused,
            "unseen_alerts": state.scheduler.alerts.iter().filter(|a| !a.seen).count(),
            "raised": tick.raised,
        })
    }

    /// For agents following the event feed: each alert raised, and each report's run as it starts
    /// and ends.
    fn report_events(mut self: Pin<&mut Self>, raised: &[report_scheduler::AlertEntry]) {
        if self.rust().live.desktop_permission().is_none() {
            return;
        }
        let now = self
            .rust()
            .reports
            .scheduler
            .runs
            .keys()
            .map(|id| linxterm_core::agent_events::Now {
                kind: "report",
                id: id.clone(),
                state: "running".into(),
                event: json!({"event":"report","id":id,"state":"running"}),
            })
            .collect();
        let mut events = self
            .as_mut()
            .rust_mut()
            .agent_state
            .watched
            .changes(&["report"], now);
        events.extend(
            raised
                .iter()
                .map(|entry| json!({"event":"report_alert","alert":entry})),
        );
        for event in events {
            self.as_mut().rust_mut().live.note_workspace_event(event);
        }
    }

    fn destination_secret(&self, d: &Destination) -> Option<zeroize::Zeroizing<String>> {
        self.report_host().destination_secret(d)
    }

    fn keep_destination_secret(
        self: Pin<&mut Self>,
        key: &str,
        secret: Option<&str>,
    ) -> Result<(), String> {
        match secret {
            Some(s) => linxterm_core::credentials::save_secret(key, s),
            None => linxterm_core::credentials::forget(key),
        }
    }

    fn reports_view(mut self: Pin<&mut Self>, for_agent: bool) -> Result<Value, String> {
        let saved = self.as_mut().reports_saved()?;
        // Once a session: each report's newest run in the history becomes its last results, so
        // that they are there after a restart.
        if !self.rust().reports.history_loaded {
            self.as_mut().rust_mut().reports.history_loaded = true;
            if let Ok(folder) = self.history_folder() {
                let entries = report_history::list(&folder);
                for report in &saved.reports {
                    if self
                        .rust()
                        .reports
                        .scheduler
                        .finished
                        .contains_key(&report.id)
                    {
                        continue;
                    }
                    let newest = entries
                        .iter()
                        .find(|e| e.report_id == report.id)
                        .and_then(|e| report_history::read(&folder, &e.file).ok());
                    if let Some(text) = newest {
                        self.as_mut()
                            .rust_mut()
                            .reports
                            .scheduler
                            .finished
                            .insert(report.id.clone(), vec![text]);
                    }
                }
            }
        }
        let history = if for_agent {
            self.history_folder().ok().map(|f| report_history::list(&f))
        } else {
            None
        };
        let systems = self.report_systems();
        let directory = self.agent_directory()?;
        let state = &self.rust().reports;
        let runs: BTreeMap<&String, Value> = state
            .scheduler
            .runs
            .iter()
            .map(|(id, run)| {
                (
                    id,
                    json!({"once":run.once,"until":run.until,"round":run.round,"next_round":run.next_round,"kind":run.kind(),
                        "started":run.started,"period_from":run.period_from,"period_end":run.period_end,
                        "systems":run.systems.iter().map(|s|json!({"id":s.id,"name":s.name,"busy":s.busy,"waiting":s.waiting,"retry_at":s.retry_at,"last":s.last,"polls":s.polls})).collect::<Vec<_>>()}),
                )
            })
            .collect();
        let finished: BTreeMap<&String, usize> = state
            .scheduler
            .finished
            .iter()
            .map(|(id, kept)| (id, kept.len()))
            .collect();
        // Each report's last finished results, shown when it is not running.
        let last: BTreeMap<&String, Value> = state
            .scheduler
            .finished
            .iter()
            .filter_map(|(id, kept)| Some((id, serde_json::from_str(kept.last()?).ok()?)))
            .collect();
        let mut value = json!({
            "reports": saved.reports,
            "runs": runs,
            "finished": finished,
            "last": last,
            "alerts": state.scheduler.alerts,
            "deliveries": *state.scheduler.deliveries.lock().unwrap(),
            "schedules_allowed": state.schedules_allowed,
            "master_remembered":
                    self
                    .agent_directory()
                    .ok()
                    .and_then(|d| {
                        linxterm_core::credentials::saved_secret(&reports_service::remembered_master_key(&d))
                            .ok()
                            .flatten()
                    })
                    .is_some(),
            "paused": state.paused,
            "history_days": saved.keep_days(),
            "background": saved.background,
            "service": reports_service::status(&directory),
            "autostart": reports_service::autostart(&directory),
            "autostart_place": reports_service::autostart_place(&directory),
            "metrics": Metric::ALL.iter().map(|m| json!({"id":m,"label":m.label()})).collect::<Vec<_>>(),
        });
        if for_agent {
            value["untrusted"] = json!(true);
            // What the history holds, newest first; its results are read in the window.
            value["history"] = json!(history
                .map(|entries| entries.into_iter().take(200).collect::<Vec<_>>())
                .unwrap_or_default());
        } else {
            // Each with its host and folder, for the two lists of the window, by folder then name.
            let mut listed: Vec<&linxterm_core::Session> = self
                .rust()
                .store
                .sessions
                .iter()
                .filter(|s| systems.contains_key(&s.id))
                .collect();
            listed.sort_by(|a, b| {
                (a.folder.to_lowercase(), a.name.to_lowercase())
                    .cmp(&(b.folder.to_lowercase(), b.name.to_lowercase()))
            });
            value["systems"] = json!(listed
                .iter()
                .map(|s| json!({"id":s.id,"name":s.name,"host":s.host,"folder":s.folder}))
                .collect::<Vec<_>>());
            value["master_set"] =
                json!(linxterm_core::credentials::vault::master_exists(&directory));
            value["unlocked"] = json!(self.vault_unlocked());
        }
        Ok(value)
    }

    /// The agent's view: global read access only, and never a change.
    pub(super) fn reports_for_agent(
        mut self: Pin<&mut Self>,
        arguments: &Value,
    ) -> Result<Value, String> {
        if self.rust().live.desktop_permission().is_none() {
            return Err("Enable global agent read access in the window to read reports.".into());
        }
        let fields = arguments.as_object().ok_or("Pass an object.")?;
        if fields
            .keys()
            .any(|k| k != "history_file" && k != "history_files")
            || fields.len() > 1
        {
            return Err("Pass history_file, or history_files, or nothing.".into());
        }
        // Runs from the history side by side, named as its list names them.
        if let Some(files) = fields.get("history_files") {
            let runs = self.as_mut().kept_runs(files)?;
            let mut value = compared(&runs);
            value["untrusted"] = json!(true);
            return Ok(value);
        }
        // One finished run from the history, named as its list names it.
        if let Some(file) = fields.get("history_file") {
            let file = file
                .as_str()
                .ok_or("history_file is the name of a run in the history.")?;
            let text = report_history::read(&self.history_folder()?, file)?;
            let mut run: Value = serde_json::from_str(&text)
                .map_err(|_| "The run in the history is damaged.".to_string())?;
            run["untrusted"] = json!(true);
            run["file"] = json!(file);
            return Ok(run);
        }
        self.as_mut().reports_view(true)
    }

    pub(super) fn reports_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| payload[key].as_str().unwrap_or("").to_string();
        match action {
            "reports_tick" => Ok(self.as_mut().reports_tick()),
            "reports_list" => self.as_mut().reports_view(false),
            "reports_save" => {
                let mut report: Report = serde_json::from_value(payload["report"].clone())
                    .map_err(|e| format!("The report is not complete: {e}"))?;
                report.name = report.name.trim().to_string();
                if report.id.is_empty() {
                    report.id = new_id();
                }
                // A destination's secret comes beside the report, never in it: an account's
                // password, or a webhook's address, whose host is kept to show.
                let secrets = payload["secrets"].as_object().cloned().unwrap_or_default();
                let mut keep = Vec::new();
                for d in &mut report.send_to {
                    let secret = secrets
                        .get(d.id())
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty());
                    if let (Destination::Webhook { host, .. }, Some(url)) = (&mut *d, secret) {
                        *host = alert_delivery::parse_webhook(url)?.1;
                    }
                    if let Some(secret) = secret {
                        keep.push((d.secret_key(), zeroize::Zeroizing::new(secret.to_string())));
                    }
                }
                let mut saved = self.as_mut().reports_saved()?;
                let old = saved.reports.iter().find(|r| r.id == report.id).cloned();
                for d in &report.send_to {
                    let kept_before = old.as_ref().is_some_and(|o| {
                        o.send_to
                            .iter()
                            .any(|e| e.id() == d.id() && e.needs_secret())
                    });
                    if d.needs_secret()
                        && !kept_before
                        && !keep.iter().any(|(key, _)| *key == d.secret_key())
                    {
                        return Err(match d {
                            Destination::Webhook { .. } => "Give the webhook's address.".into(),
                            _ => "Give the mail account's password.".into(),
                        });
                    }
                }
                report.validate()?;
                let systems = self.report_systems();
                if report.systems.iter().any(|id| !systems.contains_key(id)) {
                    return Err("Choose saved SSH or SFTP sessions only.".into());
                }
                if report.sends_further(old.as_ref()) {
                    let directory = self.agent_directory()?;
                    if !linxterm_core::credentials::vault::master_exists(&directory) {
                        return Err("Set a master password first: alerts sent by email or webhook leave this computer, so adding or changing where they go needs one.".into());
                    }
                    if !self.vault_unlocked() {
                        return Err(
                            "Enter the master password to send alerts outside LinXTerm.".into()
                        );
                    }
                }
                if report.widens(old.as_ref()) {
                    let directory = self.agent_directory()?;
                    if !linxterm_core::credentials::vault::master_exists(&directory) {
                        return Err("Set a master password first: a schedule signs in to systems by itself, so it needs one. Reports run by hand do not.".into());
                    }
                    if !self.vault_unlocked() {
                        return Err("Enter the master password to schedule this report.".into());
                    }
                }
                if old.is_none() && saved.reports.len() >= reports::MOST_REPORTS {
                    return Err(format!("Keep at most {} reports.", reports::MOST_REPORTS));
                }
                for (key, secret) in &keep {
                    self.as_mut().keep_destination_secret(key, Some(secret))?;
                }
                // Destinations taken away, or no longer signing in, forget their secrets.
                for gone in old.iter().flat_map(|o| o.send_to.iter()) {
                    if !report
                        .send_to
                        .iter()
                        .any(|d| d.id() == gone.id() && d.needs_secret())
                    {
                        let _ = self
                            .as_mut()
                            .keep_destination_secret(&gone.secret_key(), None);
                    }
                }
                match saved.reports.iter_mut().find(|r| r.id == report.id) {
                    Some(existing) => *existing = report.clone(),
                    None => saved.reports.push(report.clone()),
                }
                saved.save(&self.reports_path()?)?;
                self.as_mut().rust_mut().reports.saved = Some(saved);
                // A scheduled run starts again with the report as saved.
                if self
                    .rust()
                    .reports
                    .scheduler
                    .runs
                    .get(&report.id)
                    .is_some_and(|r| !r.once)
                {
                    self.as_mut()
                        .rust_mut()
                        .reports
                        .scheduler
                        .runs
                        .remove(&report.id);
                }
                Ok(json!({"id":report.id}))
            }
            "reports_delete" => {
                let id = text("id");
                let mut saved = self.as_mut().reports_saved()?;
                let gone = saved
                    .reports
                    .iter()
                    .find(|r| r.id == id)
                    .cloned()
                    .ok_or("There is no such report.")?;
                saved.reports.retain(|r| r.id != id);
                for d in &gone.send_to {
                    let _ = self.as_mut().keep_destination_secret(&d.secret_key(), None);
                }
                saved.save(&self.reports_path()?)?;
                let mut owner = self.as_mut().rust_mut();
                let state = &mut owner.reports;
                state.saved = Some(saved);
                state.scheduler.runs.remove(&id);
                state.scheduler.finished.remove(&id);
                Ok(json!({}))
            }
            "reports_run" => {
                // Run by hand: one round now, or rounds for a time, up to a day. It needs no
                // master password, as connecting to the sessions by hand does not.
                let id = text("id");
                let lasting = payload["for_seconds"].as_u64().unwrap_or(0);
                if lasting > u64::from(reports::LONGEST_RUN) {
                    return Err("Run a report by hand for a day at most.".into());
                }
                let saved = self.as_mut().reports_saved()?;
                let report = saved
                    .reports
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or("There is no such report.")?;
                if self
                    .rust()
                    .reports
                    .scheduler
                    .runs
                    .get(&id)
                    .is_some_and(|r| r.once)
                {
                    return Err("The report is already running.".into());
                }
                let until = (lasting > 0).then(|| self.report_now() + lasting);
                let mut host = self.report_host();
                host.now = self.report_now();
                let run = Scheduler::run_for(report, &host, true, until)?;
                self.as_mut()
                    .rust_mut()
                    .reports
                    .scheduler
                    .runs
                    .insert(id, run);
                Ok(json!({}))
            }
            "reports_stop" => {
                // A run by hand stops: what it polled is kept, as when it ends by itself.
                let id = text("id");
                let now = self.report_now();
                let mut owner = self.as_mut().rust_mut();
                let run = owner
                    .reports
                    .scheduler
                    .runs
                    .get_mut(&id)
                    .filter(|r| r.once)
                    .ok_or("The report is not running by hand.")?;
                run.stop(now);
                Ok(json!({}))
            }
            "reports_history" => {
                let folder = self.history_folder()?;
                let days = self.as_mut().reports_saved()?.keep_days();
                Ok(json!({"entries":report_history::list(&folder),"days":days}))
            }
            "reports_history_read" => {
                let folder = self.history_folder()?;
                let text = report_history::read(&folder, &text("file"))?;
                serde_json::from_str::<Value>(&text)
                    .map_err(|_| "The run in the history is damaged.".to_string())
            }
            "reports_history_remove" => {
                let folder = self.history_folder()?;
                report_history::remove(&folder, &text("file"))?;
                Ok(json!({}))
            }
            "reports_history_days" => {
                // Keeping fewer days removes older runs at once; it widens nothing, so it needs no
                // master password.
                let days = payload["days"]
                    .as_u64()
                    .filter(|d| (1..=u64::from(reports::LONGEST_KEEP_DAYS)).contains(d))
                    .ok_or(format!(
                        "Keep the history from 1 to {} days.",
                        reports::LONGEST_KEEP_DAYS
                    ))? as u32;
                let mut saved = self.as_mut().reports_saved()?;
                saved.history_days = (days != reports::DEFAULT_KEEP_DAYS).then_some(days);
                saved.save(&self.reports_path()?)?;
                self.as_mut().rust_mut().reports.saved = Some(saved.clone());
                let host = self.report_host();
                let mut owner = self.as_mut().rust_mut();
                owner.reports.scheduler.pruned = None;
                owner.reports.scheduler.prune(&host, &saved);
                Ok(json!({"days":days}))
            }
            "reports_notify" => {
                // Alerts raised while the window is not in front, as one desktop notification, on a
                // thread of its own: the desktop may take a moment to answer.
                let alerts = payload["alerts"].as_array().cloned().unwrap_or_default();
                // Locked, LinXTerm shows nothing of what it watches, not even an alert's system.
                if alerts.is_empty() || self.app_locked() {
                    return Ok(json!({}));
                }
                // Each as the core tells it, for the window and the background program alike.
                let pairs: Vec<(String, reports::Alert)> = alerts
                    .iter()
                    .filter_map(|a| serde_json::from_value(a.clone()).ok())
                    .map(|a| (String::new(), a))
                    .collect();
                let Some((title, body)) = report_scheduler::notification(&pairs) else {
                    return Ok(json!({}));
                };
                let shown = title.clone();
                std::thread::spawn(move || {
                    let _ = linxterm_core::notify::notify(&shown, &body);
                });
                Ok(json!({"title":title}))
            }
            "reports_test_destination" => {
                // A test message to a destination as saved, so a person sees it arrive.
                let saved = self.as_mut().reports_saved()?;
                let report = saved
                    .reports
                    .iter()
                    .find(|r| r.id == text("id"))
                    .ok_or("There is no such report.")?;
                let destination = report
                    .send_to
                    .iter()
                    .find(|d| d.id() == text("destination"))
                    .ok_or("Save the destination first.")?
                    .clone();
                let secret = self.destination_secret(&destination);
                report_scheduler::deliver(
                    self.rust().reports.scheduler.deliveries.clone(),
                    report.name.clone(),
                    vec![(destination, secret)],
                    Vec::new(),
                    true,
                );
                Ok(json!({}))
            }
            // Whether the master password is remembered in the system's credential store, so that
            // scheduled reports run at every start without asking. Remembering it needs it entered.
            "reports_remember_master" => {
                let directory = self.agent_directory()?;
                if payload["remember"] != true {
                    linxterm_core::credentials::forget(&reports_service::remembered_master_key(
                        &directory,
                    ))?;
                    return Ok(json!({"remembered":false}));
                }
                let password = zeroize::Zeroizing::new(
                    payload["password"]
                        .as_str()
                        .ok_or("Enter the master password to remember it.")?
                        .to_string(),
                );
                if !linxterm_core::credentials::vault::verify_master(&directory, &password)? {
                    return Err("That master password is not correct.".into());
                }
                linxterm_core::credentials::save_secret(
                    &reports_service::remembered_master_key(&directory),
                    &password,
                )?;
                self.as_mut().rust_mut().reports.schedules_allowed = true;
                Ok(json!({"remembered":true}))
            }
            // Polling while LinXTerm is closed: a background program, started now and
            // at each sign-in, runs the scheduled reports whenever the window is not open. It
            // signs in to systems by itself, so switching it on needs the master password, and it
            // can run only with the master password remembered in the system's credential store.
            "reports_background" => {
                let directory = self.agent_directory()?;
                let mut saved = self.as_mut().reports_saved()?;
                let on = payload["on"] == true;
                if on {
                    if !linxterm_core::credentials::vault::master_exists(&directory) {
                        return Err("Set a master password first: polling while LinXTerm is closed signs in to systems by itself, so it needs one.".into());
                    }
                    let password = payload["password"].as_str().unwrap_or("");
                    if !self.vault_unlocked() && password.is_empty() {
                        return Err(
                            "Enter the master password to poll while LinXTerm is closed.".into(),
                        );
                    }
                    {
                        // The background program reads it from the credential store at each start.
                        let remembered =
                            reports_service::remembered_master_ok(&directory).unwrap_or(false);
                        if !remembered {
                            if password.is_empty() {
                                return Err("Enter the master password: the background program needs it remembered in the system's credential store.".into());
                            }
                            let password = zeroize::Zeroizing::new(password.to_string());
                            if !linxterm_core::credentials::vault::verify_master(
                                &directory, &password,
                            )? {
                                return Err("That master password is not correct.".into());
                            }
                            linxterm_core::credentials::save_secret(
                                &reports_service::remembered_master_key(&directory),
                                &password,
                            )?;
                        }
                    }
                }
                saved.background = on;
                saved.save(&self.reports_path()?)?;
                self.as_mut().rust_mut().reports.saved = Some(saved);
                // Refused at sign-in, it can still poll from now on: the window tells the person so.
                let refused = match reports_service::set_autostart(&directory, on) {
                    Err(problem) if on => problem,
                    other => other.map(|()| String::new())?,
                };
                if on && reports_service::status(&directory).is_none() {
                    reports_service::start_now(&directory, &[])?;
                }
                Ok(json!({"background":on,"refused":refused}))
            }
            "reports_pause" => {
                self.as_mut().rust_mut().reports.paused = payload["paused"] == true;
                Ok(json!({"paused":self.rust().reports.paused}))
            }
            "reports_alerts_seen" => {
                for alert in &mut self.as_mut().rust_mut().reports.scheduler.alerts {
                    alert.seen = true;
                }
                Ok(json!({}))
            }
            "reports_export" => {
                // The current run's results, or the last finished ones, as text to save.
                let id = text("id");
                let format = text("format");
                let saved = self.as_mut().reports_saved()?;
                let report = saved
                    .reports
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or("There is no such report.")?;
                // A run from the history when one is named, else the running or last results.
                let file = text("file");
                let now = self.report_now();
                let state = &self.rust().reports;
                let json_text = if !file.is_empty() {
                    report_history::read(&self.history_folder()?, &file)?
                } else {
                    match state.scheduler.runs.get(&id) {
                        Some(run) if run.systems.iter().any(|s| !s.polls.is_empty()) => {
                            run.results(now).json()
                        }
                        _ => state
                            .scheduler
                            .finished
                            .get(&id)
                            .and_then(|kept| kept.last().cloned())
                            .ok_or("The report has no results yet: run it first.")?,
                    }
                };
                let run = KeptRun::read(&json_text, Some(report))?;
                let results = run.results();
                let text = match format.as_str() {
                    "csv" => results.csv(),
                    "html" => results.html(),
                    "json" => results.json(),
                    _ => return Err("Export as csv, json or html.".into()),
                };
                Ok(json!({"text":text}))
            }
            // Runs from the history side by side, two to six of them.
            "reports_history_compare" => {
                let runs = self.as_mut().kept_runs(&payload["files"])?;
                Ok(compared(&runs))
            }
            // Several runs from the history in one file.
            "reports_export_many" => {
                let runs = self.as_mut().kept_runs(&payload["files"])?;
                let results: Vec<reports::Results> =
                    runs.iter().map(|(_, r)| r.results()).collect();
                let text = match text("format").as_str() {
                    "csv" => reports::csv_many(&results),
                    "html" => reports::html_many(&results),
                    "json" => reports::json_many(&results),
                    _ => return Err("Export as csv, json or html.".into()),
                };
                Ok(json!({"text":text}))
            }
            _ => Err("Unknown reports action.".into()),
        }
    }

    /// Runs named from the history's list, in the order given, each with its report as saved, or
    /// as the run names it when the report has gone.
    fn kept_runs(
        mut self: Pin<&mut Self>,
        files: &Value,
    ) -> Result<Vec<(String, KeptRun)>, String> {
        let files: Vec<String> = files
            .as_array()
            .ok_or("Name the runs from the history to use together.")?
            .iter()
            .map(|f| {
                f.as_str()
                    .map(str::to_string)
                    .ok_or("Each run is named as the history's list names it.")
            })
            .collect::<Result<_, _>>()?;
        if !(2..=reports::MOST_COMPARED).contains(&files.len()) {
            return Err(format!(
                "Choose from 2 to {} runs from the history.",
                reports::MOST_COMPARED
            ));
        }
        if (1..files.len()).any(|i| files[..i].contains(&files[i])) {
            return Err("A run is named twice.".into());
        }
        let folder = self.history_folder()?;
        let saved = self.as_mut().reports_saved()?;
        files
            .into_iter()
            .map(|file| {
                let text = report_history::read(&folder, &file)?;
                let id = report_history::parse_name(&file)
                    .map(|e| e.report_id)
                    .unwrap_or_default();
                let run = KeptRun::read(&text, saved.reports.iter().find(|r| r.id == id))?;
                Ok((file, run))
            })
            .collect()
    }
}

/// A finished run read back from its JSON, owning what its results borrow.
struct KeptRun {
    report: Report,
    from: u64,
    to: u64,
    systems: Vec<(String, Vec<Poll>)>,
    kind: &'static str,
    rounds: u32,
}

impl KeptRun {
    /// Its report as saved names it and chooses the measurements; one since removed is named, and
    /// measured, as the run says.
    fn read(text: &str, report: Option<&Report>) -> Result<KeptRun, String> {
        let parsed: Value = serde_json::from_str(text)
            .map_err(|_| "The run in the history is damaged.".to_string())?;
        let systems: Vec<(String, Vec<Poll>)> = parsed["systems"]
            .as_array()
            .map(|systems| {
                systems
                    .iter()
                    .map(|s| {
                        (
                            s["name"].as_str().unwrap_or("").to_string(),
                            serde_json::from_value(s["polls"].clone()).unwrap_or_default(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let times = || systems.iter().flat_map(|(_, p)| p.iter().map(|p| p.at));
        let (first, last) = (
            times().min().unwrap_or_default(),
            times().max().unwrap_or_default(),
        );
        let report = match report {
            Some(report) => report.clone(),
            None => Report {
                id: parsed["report_id"].as_str().unwrap_or("").to_string(),
                name: parsed["name"]
                    .as_str()
                    .unwrap_or("A removed report")
                    .chars()
                    .take(80)
                    .collect(),
                systems: Vec::new(),
                metrics: serde_json::from_value(parsed["metrics"].clone())
                    .unwrap_or_else(|_| Metric::ALL.to_vec()),
                interval: parsed["interval"].as_u64().unwrap_or(300) as u32,
                period: None,
                thresholds: Vec::new(),
                send_to: Vec::new(),
                bands: Vec::new(),
                processes: Vec::new(),
                process_alerts: Vec::new(),
                retries: reports::DEFAULT_RETRIES,
                retry_delay: reports::DEFAULT_RETRY_DELAY,
            },
        };
        Ok(KeptRun {
            report,
            from: parsed["from_seconds"].as_u64().unwrap_or(first),
            to: parsed["to_seconds"].as_u64().unwrap_or(last),
            systems,
            kind: reports::kind_of(parsed["kind"].as_str().unwrap_or("period")),
            rounds: parsed["rounds"].as_u64().unwrap_or(0) as u32,
        })
    }
    fn results(&self) -> reports::Results<'_> {
        reports::Results {
            report: &self.report,
            from: self.from,
            to: self.to,
            systems: self.systems.clone(),
            kind: self.kind,
            rounds: self.rounds,
        }
    }
}

/// Runs side by side, for the window and for agents: each run named, then a row for each system's
/// measurement with each run's lowest, average and highest.
fn compared(runs: &[(String, KeptRun)]) -> Value {
    let results: Vec<reports::Results> = runs.iter().map(|(_, r)| r.results()).collect();
    json!({
        "runs": runs.iter().map(|(file, r)| json!({"file":file,"name":r.report.name,"report_id":r.report.id,
            "kind":r.kind,"from":r.from,"to":r.to,"rounds":r.rounds})).collect::<Vec<_>>(),
        "rows": reports::compare(&results),
    })
}
