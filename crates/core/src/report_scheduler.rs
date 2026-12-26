//! Running reports: polls on worker threads, their alerts, periods that end, and what is kept in
//! the history. The window runs it while it is open, and the background program
//! ([`crate::reports_service`]) while it is closed, so both poll, alert and keep
//! results alike. Nothing here knows Qt; what a poll needs comes in a [`Host`].
use crate::alert_delivery::{self, Destination, Outgoing};
use crate::report_history;
use crate::reports::{self, Alert, Poll, Report, Run, Saved};
use crate::{Session, Settings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Polls at once across all reports, and the time one may take. A round asks every system of a
/// report; those beyond this wait for room.
pub const MOST_POLLING: usize = 12;
pub const POLL_LIMIT: Duration = Duration::from_secs(45);
pub const MOST_ALERTS: usize = 200;
/// Finished runs kept in memory for each report; the history in report-results keeps them for days.
pub const MOST_FINISHED: usize = 48;
/// The history is pruned at the start and then hourly, besides after each run is kept.
pub const PRUNE_EVERY: u64 = 3600;
/// Sends kept to show, newest last.
const MOST_DELIVERIES: usize = 50;

/// One email or webhook sent, or not.
#[derive(Clone, Debug, Serialize)]
pub struct Delivery {
    pub report: String,
    pub destination: String,
    pub at: u64,
    pub test: bool,
    pub alerts: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// An alert as the window lists it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlertEntry {
    pub report: String,
    #[serde(flatten)]
    pub alert: Alert,
    pub seen: bool,
    /// Raised by the background program while LinXTerm was closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub while_closed: bool,
}

/// What polls and sends need from where they run, owned so that nothing of the owner is borrowed.
#[derive(Default)]
pub struct Host {
    /// The reports' clock, seconds since 1970.
    pub now: u64,
    /// The saved sessions.
    pub sessions: Vec<Session>,
    /// Where finished runs are kept.
    pub history: Option<PathBuf>,
}

impl Host {
    /// A destination's secret: an account's password, or a webhook's address.
    pub fn destination_secret(&self, d: &Destination) -> Option<zeroize::Zeroizing<String>> {
        if !d.needs_secret() {
            return None;
        }
        crate::credentials::saved_secret(&d.secret_key())
            .ok()
            .flatten()
    }
}

/// Saved SSH and SFTP sessions a report can poll, by id: their names.
pub fn systems(sessions: &[Session]) -> BTreeMap<String, String> {
    sessions
        .iter()
        .filter(|s| matches!(s.settings, Settings::Ssh { .. } | Settings::Sftp { .. }))
        .map(|s| (s.id.clone(), s.name.clone()))
        .collect()
}

/// The saved passwords a poll of this session may use: its own, and its jump host's.
pub fn poll_secrets(session: &Session) -> Vec<(String, crate::credentials::Secret)> {
    let mut keys = Vec::new();
    if let Settings::Ssh {
        username, options, ..
    } = &session.settings
    {
        let user = if username.is_empty() {
            std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
        } else {
            username.clone()
        };
        let host = session.host.trim_matches(['[', ']']).to_string();
        keys.push(crate::credentials::password_key(&host, session.port, &user));
        if !options.jump_host.is_empty() {
            if let Ok((u, h, p)) = crate::sftp::jump_endpoint(&options.jump_host, &user) {
                keys.push(crate::credentials::password_key(&h, p, &u));
            }
        }
    }
    keys.into_iter()
        .filter_map(|key| {
            let value = crate::credentials::saved_secret(&key).ok().flatten();
            value.map(|v| (key, v))
        })
        .collect()
}

/// Sends a report's alerts, or a test, to each destination on a thread of its own, and records
/// how each went.
pub fn deliver(
    deliveries: Arc<Mutex<Vec<Delivery>>>,
    report: String,
    destinations: Vec<(Destination, Option<zeroize::Zeroizing<String>>)>,
    alerts: Vec<Alert>,
    test: bool,
) {
    std::thread::spawn(move || {
        for (destination, secret) in destinations {
            let message = Outgoing {
                report: &report,
                alerts: &alerts,
                test,
            };
            let now = reports::now_seconds();
            let result = match &destination {
                Destination::Email { .. } => alert_delivery::send_email(
                    &destination,
                    secret.as_deref().map(|s| s.as_str()),
                    &message,
                    now,
                    None,
                ),
                Destination::Webhook { .. } => match &secret {
                    Some(url) => alert_delivery::send_webhook(url, &message, None),
                    None => Err("The webhook's address is not in the credential store.".into()),
                },
            };
            let mut kept = deliveries.lock().unwrap();
            kept.push(Delivery {
                report: report.clone(),
                destination: destination.label(),
                at: now,
                test,
                alerts: alerts.len(),
                problem: result.err(),
            });
            let excess = kept.len().saturating_sub(MOST_DELIVERIES);
            kept.drain(..excess);
        }
    });
}

/// Alerts as one desktop notification: its title and text.
pub fn notification(alerts: &[(String, Alert)]) -> Option<(String, String)> {
    let title = match alerts {
        [] => return None,
        [(_, one)] => format!("LinXTerm alert: {}", one.system),
        many => format!("LinXTerm: {} alerts", many.len()),
    };
    let body = alerts
        .iter()
        .take(4)
        .map(|(_, a)| format!("{}: {}", a.system, a.text))
        .collect::<Vec<_>>()
        .join("\n");
    Some((title, body))
}

struct Worker {
    report: String,
    index: usize,
    started: u64,
    result: mpsc::Receiver<Poll>,
}

/// What a step did: the alerts it raised, and how much is under way.
pub struct Tick {
    pub raised: Vec<AlertEntry>,
    pub polling: usize,
    pub running: usize,
}

/// Reports running, their polls and alerts, and their finished results.
#[derive(Default)]
pub struct Scheduler {
    pub runs: BTreeMap<String, Run>,
    workers: Vec<Worker>,
    /// The last results of each report: a run once's, or its finished periods as JSON.
    pub finished: BTreeMap<String, Vec<String>>,
    pub alerts: Vec<AlertEntry>,
    /// Filled by the threads that send alerts.
    pub deliveries: Arc<Mutex<Vec<Delivery>>>,
    /// When the history was last pruned.
    pub pruned: Option<u64>,
}

impl Scheduler {
    /// A run of a report over its systems as they are saved now.
    pub fn run_for(
        report: &Report,
        host: &Host,
        once: bool,
        until: Option<u64>,
    ) -> Result<Run, String> {
        let systems = systems(&host.sessions);
        let chosen = report
            .systems
            .iter()
            .map(|id| {
                systems
                    .get(id)
                    .map(|name| (id.clone(), name.clone()))
                    .ok_or_else(|| {
                        "A system in the report is no longer a saved SSH session.".to_string()
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Run::new(report, chosen, host.now, once, until))
    }

    pub fn polling(&self) -> usize {
        self.workers.len()
    }

    /// Starts a poll of one system on its own thread, with the session's saved passwords only.
    fn poll(&mut self, host: &Host, report: &str, index: usize) {
        let Some(run) = self.runs.get(report) else {
            return;
        };
        let id = run.systems[index].id.clone();
        let metrics = run.report.metrics.clone();
        let follow = run.report.processes.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let started = host.now;
        match host.sessions.iter().find(|s| s.id == id).cloned() {
            None => {
                let _ = sender.send(Poll {
                    at: started,
                    values: Default::default(),
                    problem: Some("The session was removed.".into()),
                    round: None,
                    processes: Vec::new(),
                    passing: false,
                });
            }
            Some(session) => {
                let session = session.for_files();
                std::thread::spawn(move || {
                    let secrets = poll_secrets(&session);
                    let poll =
                        reports::poll_system(session, None, secrets, &metrics, &follow, POLL_LIMIT);
                    let _ = sender.send(poll);
                });
            }
        }
        self.workers.push(Worker {
            report: report.to_string(),
            index,
            started,
            result: receiver,
        });
    }

    /// A run or period finished: its results are the report's last, and kept in the history for
    /// as many days as the person chose.
    pub fn finish(&mut self, host: &Host, saved: &Saved, id: &str, text: String) {
        let kept = self.finished.entry(id.to_string()).or_default();
        kept.push(text.clone());
        if kept.len() > MOST_FINISHED {
            kept.remove(0);
        }
        let Some(folder) = &host.history else { return };
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let to = parsed["to_seconds"].as_u64().unwrap_or(host.now);
        let from = parsed["from_seconds"].as_u64().unwrap_or(to).min(to);
        let kind = parsed["kind"].as_str().unwrap_or("period");
        let _ = report_history::write(folder, id, kind, from, to, &text);
        report_history::prune(folder, host.now, saved.keep_days());
        self.pruned = Some(host.now);
    }

    /// The history is pruned at the start and hourly, so that it keeps to its days.
    pub fn prune(&mut self, host: &Host, saved: &Saved) {
        if self.pruned.is_some_and(|at| host.now < at + PRUNE_EVERY) {
            return;
        }
        self.pruned = Some(host.now);
        if let Some(folder) = &host.history {
            report_history::prune(folder, host.now, saved.keep_days());
        }
    }

    /// Scheduled runs end where they are: each period begun keeps what it polled in the history,
    /// as a period ending now. Runs by hand go on. Polls under way are left to end unheard.
    pub fn end_scheduled(&mut self, host: &Host, saved: &Saved) {
        let ids: Vec<String> = self
            .runs
            .iter()
            .filter(|(_, r)| !r.once)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let run = self.runs.remove(&id).unwrap();
            if run.systems.iter().any(|s| !s.polls.is_empty()) {
                let text = run.results(host.now).json();
                self.finish(host, saved, &id, text);
            }
        }
        let runs = &self.runs;
        self.workers.retain(|w| runs.contains_key(&w.report));
    }

    /// Runs the reports a step: results of polls that ended, periods that ended, and polls that
    /// are due. Scheduled reports run only while `scheduled` allows them.
    pub fn tick(&mut self, host: &Host, saved: &Saved, scheduled: bool) -> Tick {
        let now = host.now;
        self.prune(host, saved);
        // Polls that ended.
        let mut ended = Vec::new();
        self.workers.retain(|w| match w.result.try_recv() {
            Ok(mut poll) => {
                // A poll is timed by when it began here, on the reports' own clock.
                poll.at = w.started;
                ended.push((w.report.clone(), w.index, poll));
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => {
                ended.push((
                    w.report.clone(),
                    w.index,
                    Poll {
                        at: w.started,
                        values: Default::default(),
                        problem: Some("The poll stopped.".into()),
                        round: None,
                        processes: Vec::new(),
                        passing: false,
                    },
                ));
                false
            }
        });
        let mut raised = Vec::new();
        let mut sending: BTreeMap<String, (Report, Vec<Alert>)> = BTreeMap::new();
        for (report, index, poll) in ended {
            if let Some(run) = self.runs.get_mut(&report) {
                // One that could not connect is tried again after a while, and says nothing yet.
                if run.retry(index, &poll, now) {
                    continue;
                }
                for alert in run.record(index, poll) {
                    if !run.report.send_to.is_empty() {
                        sending
                            .entry(report.clone())
                            .or_insert_with(|| (run.report.clone(), Vec::new()))
                            .1
                            .push(alert.clone());
                    }
                    raised.push(AlertEntry {
                        report: run.report.name.clone(),
                        alert,
                        seen: false,
                        while_closed: false,
                    });
                }
            }
        }
        for (_, (report, alerts)) in sending {
            let destinations = report
                .send_to
                .iter()
                .map(|d| (d.clone(), host.destination_secret(d)))
                .collect();
            deliver(
                self.deliveries.clone(),
                report.name.clone(),
                destinations,
                alerts,
                false,
            );
        }
        // Runs once that are done, and scheduled periods that ended.
        let ids: Vec<String> = self.runs.keys().cloned().collect();
        for id in ids {
            let run = self.runs.get_mut(&id).unwrap();
            if run.finished(now) {
                let text = run.results(now).json();
                self.runs.remove(&id);
                self.finish(host, saved, &id, text);
            } else if let Some(text) = run.next_period(now) {
                self.finish(host, saved, &id, text);
            }
        }
        // Scheduled reports start while allowed; they stop otherwise.
        for report in saved.reports.iter().filter(|r| r.period.is_some()) {
            if scheduled && !self.runs.contains_key(&report.id) {
                if let Ok(run) = Self::run_for(report, host, false, None) {
                    self.runs.insert(report.id.clone(), run);
                }
            }
        }
        if !scheduled {
            self.runs.retain(|_, r| r.once);
        }
        // Polls that are due: every system at each round, as many at once as there is room for;
        // the rest wait in their run for the next step.
        let ids: Vec<String> = self.runs.keys().cloned().collect();
        for id in ids {
            let room = MOST_POLLING.saturating_sub(self.workers.len());
            let due = self.runs.get_mut(&id).unwrap().due(now, room);
            for index in due {
                self.poll(host, &id, index);
            }
        }
        self.alerts.extend(raised.iter().cloned());
        let excess = self.alerts.len().saturating_sub(MOST_ALERTS);
        self.alerts.drain(..excess);
        Tick {
            raised,
            polling: self.workers.len(),
            running: self.runs.len(),
        }
    }
}
