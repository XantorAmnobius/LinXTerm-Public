//! Polling reports: chosen saved sessions polled for chosen measurements in rounds, every system
//! in each round, while LinXTerm runs, and gathered into a report for a period or for one run.
//! Thresholds held for a time raise alerts. A report keeps session ids and choices, never a password; what the systems report is
//! untrusted data.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// The HTML page of a report.
mod page;
pub use page::html_many;

pub const REPORTS_FORMAT: &str = "linxterm-reports";
pub const MOST_REPORTS: usize = 50;
pub const MOST_SYSTEMS: usize = 50;
pub const MOST_THRESHOLDS: usize = 20;
/// Polls at least a minute apart, and at most a day.
pub const SHORTEST_INTERVAL: u32 = 60;
pub const LONGEST_INTERVAL: u32 = 86_400;
/// Samples kept for each system in a running report: a day of polls a minute apart.
pub const MOST_SAMPLES: usize = 1440;
/// A run by hand lasts at most a day, the polls a running report keeps.
pub const LONGEST_RUN: u32 = 86_400;
/// How long finished runs are kept, in days, unless a person chooses otherwise.
pub const DEFAULT_KEEP_DAYS: u32 = 30;
pub const LONGEST_KEEP_DAYS: u32 = 3650;
/// A poll that cannot connect is tried again this many times, this many seconds apart, unless the
/// report says otherwise.
pub const DEFAULT_RETRIES: u32 = 2;
pub const DEFAULT_RETRY_DELAY: u32 = 10;
pub const MOST_RETRIES: u32 = 10;
pub const LONGEST_RETRY_DELAY: u32 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Processor use, percent.
    Cpu,
    /// Memory in use, percent of the total.
    Memory,
    /// The fullest filesystem, percent used.
    Disk,
    /// One-minute load average.
    Load,
    /// Hours since the system started.
    Uptime,
}

impl Metric {
    pub const ALL: [Metric; 5] = [
        Metric::Cpu,
        Metric::Memory,
        Metric::Disk,
        Metric::Load,
        Metric::Uptime,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "Processor %",
            Self::Memory => "Memory %",
            Self::Disk => "Fullest disk %",
            Self::Load => "Load (1 min)",
            Self::Uptime => "Uptime (hours)",
        }
    }
    /// What a monitoring sample says for this measurement, if it says.
    pub fn read(self, sample: &crate::monitoring::Sample) -> Option<f64> {
        let percent =
            |used: u64, total: u64| (total > 0).then_some(100.0 * used as f64 / total as f64);
        match self {
            Self::Cpu => sample.cpu_percent,
            Self::Memory => sample
                .memory
                .as_ref()
                .and_then(|m| percent(m.used, m.total)),
            Self::Disk => sample
                .disks
                .iter()
                .filter_map(|d| percent(d.used, d.total))
                .fold(None, |most: Option<f64>, v| {
                    Some(most.map_or(v, |m| m.max(v)))
                }),
            Self::Load => sample.load.as_ref().map(|l| l.one),
            Self::Uptime => sample.uptime_seconds.map(|s| s / 3600.0),
        }
    }
}

/// The colours a measure's values are shown in: below `warn` its first colour, from `warn` its
/// second, from `critical` its third. Only for showing; alerts are set apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub metric: Metric,
    pub warn: f64,
    pub critical: f64,
    /// The three colours, as #rrggbb.
    pub colours: [String; 3],
}

fn colour(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Threshold {
    pub metric: Metric,
    /// Raised when the value is above this...
    pub above: f64,
    /// ...in every poll for at least this many seconds; 0 raises it at the first.
    #[serde(default)]
    pub for_seconds: u32,
}

/// What a process followed is watched for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessWhen {
    /// None of the name runs.
    Stops,
    /// Their processor use together, percent, is above the value.
    ProcessorAbove,
    /// Their memory together, MiB, is above the value.
    MemoryAbove,
}

/// An alert on a process the report follows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessAlert {
    /// One of the report's processes, as it names it.
    pub name: String,
    pub when: ProcessWhen,
    /// The processor % or the MiB; nothing for a process that stops.
    #[serde(default)]
    pub above: f64,
    /// In every poll for at least this many seconds; 0 raises it at the first.
    #[serde(default)]
    pub for_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub id: String,
    pub name: String,
    /// Saved session ids, SSH sessions only.
    pub systems: Vec<String>,
    pub metrics: Vec<Metric>,
    /// Seconds between polls of each system.
    pub interval: u32,
    /// Seconds each report covers when it runs on a schedule; none runs only when asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<Threshold>,
    /// Where its alerts are sent besides LinXTerm's own list: email or webhooks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub send_to: Vec<crate::alert_delivery::Destination>,
    /// Colour ranges for showing measures, at most one for each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<Band>,
    /// Process names followed on each system: how many run, their processor use and memory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<String>,
    /// Alerts on the processes followed: one that stops, or uses too much.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub process_alerts: Vec<ProcessAlert>,
    /// How often a poll that could not connect is tried again within its round, and the seconds
    /// between tries. A refused sign-in or a host key that is not trusted is never tried again.
    #[serde(default = "default_retries", skip_serializing_if = "usual_retries")]
    pub retries: u32,
    #[serde(default = "default_delay", skip_serializing_if = "usual_delay")]
    pub retry_delay: u32,
}

fn default_retries() -> u32 {
    DEFAULT_RETRIES
}
fn usual_retries(retries: &u32) -> bool {
    *retries == DEFAULT_RETRIES
}
fn default_delay() -> u32 {
    DEFAULT_RETRY_DELAY
}
fn usual_delay(delay: &u32) -> bool {
    *delay == DEFAULT_RETRY_DELAY
}

impl Report {
    pub fn validate(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err("Name the report in at most 80 characters.".into());
        }
        if self.systems.is_empty() || self.systems.len() > MOST_SYSTEMS {
            return Err(format!("Choose from 1 to {MOST_SYSTEMS} systems."));
        }
        let mut seen = self.systems.clone();
        seen.sort();
        seen.dedup();
        if seen.len() != self.systems.len() {
            return Err("A system is chosen twice.".into());
        }
        if self.metrics.is_empty() && self.processes.is_empty() {
            return Err("Choose what to measure.".into());
        }
        if self.processes.len() > crate::monitoring::MOST_FOLLOWED {
            return Err(format!(
                "Follow at most {} processes.",
                crate::monitoring::MOST_FOLLOWED
            ));
        }
        for (i, name) in self.processes.iter().enumerate() {
            if name.trim() != name
                || name.is_empty()
                || name.chars().count() > crate::monitoring::LONGEST_FOLLOWED
                || name.chars().any(|c| c.is_control() || c == ',')
            {
                return Err(format!(
                    "Name each process followed as the system lists it, in at most {} characters, without commas.",
                    crate::monitoring::LONGEST_FOLLOWED
                ));
            }
            if self.processes[..i]
                .iter()
                .any(|other| crate::monitoring::follows(other, name))
            {
                return Err(format!("The process {name} is followed twice."));
            }
        }
        if !(SHORTEST_INTERVAL..=LONGEST_INTERVAL).contains(&self.interval) {
            return Err("Poll every minute at most often, and once a day at least.".into());
        }
        if self.retries > MOST_RETRIES || !(1..=LONGEST_RETRY_DELAY).contains(&self.retry_delay) {
            return Err(format!(
                "Try a system again at most {MOST_RETRIES} times, 1 to {LONGEST_RETRY_DELAY} seconds apart."
            ));
        }
        if self.retries * self.retry_delay >= self.interval {
            return Err(
                "The tries take longer than the time between polls: try fewer times, or sooner."
                    .into(),
            );
        }
        if let Some(period) = self.period {
            if period < self.interval || period > 7 * 86_400 {
                return Err("A report covers at least one poll and at most a week.".into());
            }
        }
        if self.thresholds.len() > MOST_THRESHOLDS {
            return Err(format!("Set at most {MOST_THRESHOLDS} alerts."));
        }
        for t in &self.thresholds {
            if !t.above.is_finite() || t.above < 0.0 || t.for_seconds > 86_400 {
                return Err("An alert needs a value above 0 and a time of at most a day.".into());
            }
        }
        if self.process_alerts.len() > MOST_THRESHOLDS {
            return Err(format!(
                "Set at most {MOST_THRESHOLDS} alerts on processes."
            ));
        }
        for (i, a) in self.process_alerts.iter().enumerate() {
            if !self.processes.contains(&a.name) {
                return Err(format!(
                    "Follow the process {} to set an alert on it.",
                    a.name
                ));
            }
            if !a.above.is_finite() || a.above < 0.0 || a.for_seconds > 86_400 {
                return Err("An alert needs a value above 0 and a time of at most a day.".into());
            }
            if self.process_alerts[..i]
                .iter()
                .any(|b| b.name == a.name && b.when == a.when)
            {
                return Err(format!("The process {} has that alert twice.", a.name));
            }
        }
        for (i, band) in self.bands.iter().enumerate() {
            if !band.warn.is_finite()
                || !band.critical.is_finite()
                || band.warn < 0.0
                || band.critical <= band.warn
                || band.critical > 1_000_000.0
            {
                return Err("A colour range needs a warning value below its critical one.".into());
            }
            if !band.colours.iter().all(|c| colour(c)) {
                return Err("A colour range's colours are #rrggbb.".into());
            }
            if self.bands[..i].iter().any(|b| b.metric == band.metric) {
                return Err("A measure has one colour range.".into());
            }
        }
        if self.send_to.len() > crate::alert_delivery::MOST_DESTINATIONS {
            return Err(format!(
                "Send alerts to at most {} places.",
                crate::alert_delivery::MOST_DESTINATIONS
            ));
        }
        for (i, d) in self.send_to.iter().enumerate() {
            d.validate()?;
            if self.send_to[..i].iter().any(|e| e.id() == d.id()) {
                return Err("A destination is listed twice.".into());
            }
        }
        Ok(())
    }
    /// Whether a change from `old` sends alerts somewhere new, or somewhere changed, which needs
    /// the master password as well: what the systems report would leave this computer.
    pub fn sends_further(&self, old: Option<&Report>) -> bool {
        self.send_to
            .iter()
            .any(|d| old.is_none_or(|o| !o.send_to.contains(d)))
    }
    /// Whether a change from `old` to this one widens what runs unattended, so that it needs the
    /// master password: a schedule switched on, a new system, or polls made more frequent.
    pub fn widens(&self, old: Option<&Report>) -> bool {
        let Some(old) = old else {
            return self.period.is_some();
        };
        (self.period.is_some() && old.period.is_none())
            || self.systems.iter().any(|s| !old.systems.contains(s)) && self.period.is_some()
            || (self.interval < old.interval && self.period.is_some())
    }
}

/// One poll of one system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Poll {
    /// Seconds since 1970.
    pub at: u64,
    #[serde(default)]
    pub values: BTreeMap<Metric, f64>,
    /// Why there are no values: the system could not be reached, needs a sign-in, or its host key
    /// is new or changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The round of the run it belongs to, from 1: every system is polled once in each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    /// The processes the report follows, one entry for each name, in its order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<crate::monitoring::Followed>,
    /// The problem may pass by itself, such as a connection that was not answered, so that the
    /// poll is worth trying again.
    #[serde(skip)]
    pub passing: bool,
}

/// What a poll says of one process name followed: how many run, their processor % and their
/// memory in MiB.
pub fn followed<'a>(poll: &'a Poll, name: &str) -> Option<&'a crate::monitoring::Followed> {
    poll.processes.iter().find(|p| p.name == name)
}

/// The three values shown for each process followed, and how each is read from a poll.
type ProcessValue = fn(&crate::monitoring::Followed) -> Option<f64>;
const PROCESS_VALUES: [(&str, ProcessValue); 3] = [
    ("running", |p| Some(f64::from(p.count))),
    ("processor %", |p| p.cpu_percent),
    ("memory MiB", |p| Some(p.memory_kib as f64 / 1024.0)),
];

/// An alert raised: on a measurement, or on a process followed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub system: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<Metric>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ProcessWhen>,
    pub value: f64,
    pub above: f64,
    /// When it first held and kept holding.
    pub since: u64,
    pub at: u64,
    /// What it says, as people read it: "Fullest disk % 93.4, above 90", "nginx: none running".
    pub text: String,
}

impl Alert {
    /// What the alert is about: the measurement, or the process.
    pub fn subject(&self) -> String {
        match (&self.metric, &self.process) {
            (Some(metric), _) => metric.label().to_string(),
            (None, Some(name)) => name.clone(),
            (None, None) => "A measurement".to_string(),
        }
    }
}

/// The newest poll a test can read, when it holds there, and the time from which it held in every
/// readable poll since. `test` gives a poll's value and whether the alert's condition holds, or
/// nothing when the poll does not say.
fn holding(polls: &[Poll], test: impl Fn(&Poll) -> Option<(f64, bool)>) -> Option<(f64, u64, u64)> {
    let newest = polls.iter().rev().find(|p| p.problem.is_none())?;
    let (value, holds) = test(newest)?;
    if !holds {
        return None;
    }
    // Back through the polls while it holds, to when it started.
    let mut since = newest.at;
    for poll in polls.iter().rev().filter(|p| p.problem.is_none()) {
        match test(poll) {
            Some((_, true)) => since = poll.at,
            _ => break,
        }
    }
    Some((value, since, newest.at))
}

/// The alert a threshold raises on a system's polls, newest last: when every poll from some time
/// at least `for_seconds` ago up to the newest is above the value.
pub fn evaluate(system: &str, threshold: &Threshold, polls: &[Poll]) -> Option<Alert> {
    let (value, since, at) = holding(polls, |p| {
        p.values
            .get(&threshold.metric)
            .map(|v| (*v, *v > threshold.above))
    })?;
    // The clock can have been set back in between.
    (at.saturating_sub(since) >= u64::from(threshold.for_seconds)).then(|| Alert {
        system: system.to_string(),
        metric: Some(threshold.metric),
        process: None,
        when: None,
        value,
        above: threshold.above,
        since,
        at,
        text: format!(
            "{} {:.1}, above {}",
            threshold.metric.label(),
            value,
            threshold.above
        ),
    })
}

/// The alert a process followed raises: when none of it runs, or it uses more than the value, in
/// every poll for at least `for_seconds`. A poll that does not name the process says nothing.
pub fn evaluate_process(system: &str, alert: &ProcessAlert, polls: &[Poll]) -> Option<Alert> {
    let (value, since, at) = holding(polls, |p| {
        let f = followed(p, &alert.name)?;
        match alert.when {
            ProcessWhen::Stops => Some((f64::from(f.count), f.count == 0)),
            ProcessWhen::ProcessorAbove => f.cpu_percent.map(|v| (v, v > alert.above)),
            ProcessWhen::MemoryAbove => {
                let mib = f.memory_kib as f64 / 1024.0;
                Some((mib, f.count > 0 && mib > alert.above))
            }
        }
    })?;
    let name = &alert.name;
    (at.saturating_sub(since) >= u64::from(alert.for_seconds)).then(|| Alert {
        system: system.to_string(),
        metric: None,
        process: Some(name.clone()),
        when: Some(alert.when),
        value,
        above: alert.above,
        since,
        at,
        text: match alert.when {
            ProcessWhen::Stops => format!("{name}: none running"),
            ProcessWhen::ProcessorAbove => {
                format!("{name} processor % {value:.1}, above {}", alert.above)
            }
            ProcessWhen::MemoryAbove => {
                format!("{name} memory {value:.0} MiB, above {}", alert.above)
            }
        },
    })
}

/// A report's results: each system's name and polls.
#[derive(Debug, Clone, Serialize)]
pub struct Results<'a> {
    pub report: &'a Report,
    pub from: u64,
    pub to: u64,
    pub systems: Vec<(String, Vec<Poll>)>,
    /// What made them: "once" for one round by hand, "run" for rounds by hand for a time, and
    /// "period" for a period of a schedule.
    pub kind: &'static str,
    pub rounds: u32,
}

/// The kind of a run as written in its results, from what they say.
pub fn kind_of(text: &str) -> &'static str {
    match text {
        "once" => "once",
        "run" => "run",
        _ => "period",
    }
}

fn time(at: u64) -> String {
    // UTC, ISO 8601, without a time library.
    let days = at / 86_400;
    let rest = at % 86_400;
    let (mut year, mut day) = (1970u64, days);
    loop {
        let length = if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
            366
        } else {
            365
        };
        if day < length {
            break;
        }
        day -= length;
        year += 1;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let months = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while day >= months[month] {
        day -= months[month];
        month += 1;
    }
    format!(
        "{year:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        month + 1,
        day + 1,
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn number(value: Option<&f64>) -> String {
    value.map(|v| format!("{v:.1}")).unwrap_or_default()
}

impl Results<'_> {
    pub fn csv(&self) -> String {
        let quote = csv_text;
        let mut out = String::from("System,Time (UTC)");
        for m in &self.report.metrics {
            out.push(',');
            out.push_str(&quote(m.label()));
        }
        for name in &self.report.processes {
            for (what, _) in PROCESS_VALUES {
                out.push(',');
                out.push_str(&quote(&format!("{name}: {what}")));
            }
        }
        out.push_str(",Problem\n");
        for (name, polls) in &self.systems {
            for poll in polls {
                out.push_str(&quote(name));
                out.push(',');
                out.push_str(&time(poll.at));
                for m in &self.report.metrics {
                    out.push(',');
                    out.push_str(&number(poll.values.get(m)));
                }
                for name in &self.report.processes {
                    for (_, read) in PROCESS_VALUES {
                        out.push(',');
                        out.push_str(&number(followed(poll, name).and_then(read).as_ref()));
                    }
                }
                out.push(',');
                out.push_str(&quote(poll.problem.as_deref().unwrap_or("")));
                out.push('\n');
            }
        }
        out
    }
    pub fn json(&self) -> String {
        serde_json::json!({"format":"linxterm-report","name":self.report.name,"from":time(self.from),"to":time(self.to),
            "report_id":self.report.id,"kind":self.kind,"rounds":self.rounds,"interval":self.report.interval,
            "from_seconds":self.from,"to_seconds":self.to,
            "metrics":self.report.metrics,"processes":self.report.processes,
            "systems":self.systems.iter().map(|(name,polls)|serde_json::json!({"name":name,"polls":polls})).collect::<Vec<_>>()})
        .to_string()
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A spreadsheet reads a cell that starts with = + - or @ as a formula: such text is given a
/// leading apostrophe, so a system's name or problem stays text.
fn csv_text(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

/// One measurement of one system over a run: its lowest, average and highest, and how many polls
/// gave it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub low: f64,
    pub average: f64,
    pub high: f64,
    pub polls: usize,
}

pub fn summary(polls: &[Poll], metric: Metric) -> Option<Summary> {
    let values: Vec<f64> = polls
        .iter()
        .filter_map(|p| p.values.get(&metric).copied())
        .collect();
    summary_of(&values)
}

/// The lowest, average and highest of some values, and how many.
pub fn summary_of(values: &[f64]) -> Option<Summary> {
    if values.is_empty() {
        return None;
    }
    Some(Summary {
        low: values.iter().cloned().fold(f64::INFINITY, f64::min),
        high: values.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        average: values.iter().sum::<f64>() / values.len() as f64,
        polls: values.len(),
    })
}

/// Runs compared or exported together: at least two, and at most this many.
pub const MOST_COMPARED: usize = 6;

/// A row of runs side by side: one system's measurement in each run, with each run's polls that
/// had a problem. A run that did not poll the system, or has no values for it, has none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompareRow {
    pub system: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<Metric>,
    /// For a process followed: its name, and which of its values the row has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<&'static str>,
    pub label: String,
    pub runs: Vec<Option<Summary>>,
    pub problems: Vec<usize>,
}

/// Every process any of the runs followed, in the order first met.
fn processes_of(runs: &[Results]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for run in runs {
        for name in &run.report.processes {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
}

/// Every measurement any of the runs has, in LinXTerm's order.
fn metrics_of(runs: &[Results]) -> Vec<Metric> {
    Metric::ALL
        .into_iter()
        .filter(|m| runs.iter().any(|r| r.report.metrics.contains(m)))
        .collect()
}

/// Every system any of the runs polled, in the order first met.
fn systems_of(runs: &[Results]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for run in runs {
        for (name, _) in &run.systems {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
}

/// Runs side by side, system by system and measurement by measurement. Systems are matched by
/// the name they were polled under.
pub fn compare(runs: &[Results]) -> Vec<CompareRow> {
    let mut rows = Vec::new();
    for system in systems_of(runs) {
        let polls: Vec<Option<&Vec<Poll>>> = runs
            .iter()
            .map(|r| r.systems.iter().find(|(n, _)| *n == system).map(|(_, p)| p))
            .collect();
        let problems: Vec<usize> = polls
            .iter()
            .map(|p| p.map_or(0, |p| p.iter().filter(|p| p.problem.is_some()).count()))
            .collect();
        for metric in metrics_of(runs) {
            rows.push(CompareRow {
                system: system.clone(),
                metric: Some(metric),
                process: None,
                value: None,
                label: metric.label().to_string(),
                runs: polls
                    .iter()
                    .zip(runs)
                    .map(|(p, run)| {
                        p.filter(|_| run.report.metrics.contains(&metric))
                            .and_then(|p| summary(p, metric))
                    })
                    .collect(),
                problems: problems.clone(),
            });
        }
        // Each process followed: how many ran, their processor use and their memory, in each run
        // that followed it.
        for name in processes_of(runs) {
            for (value, read) in PROCESS_VALUES {
                rows.push(CompareRow {
                    system: system.clone(),
                    metric: None,
                    process: Some(name.clone()),
                    value: Some(value),
                    label: format!("{name}: {value}"),
                    runs: polls
                        .iter()
                        .zip(runs)
                        .map(|(p, run)| {
                            let polls = p.filter(|_| run.report.processes.contains(&name))?;
                            let values: Vec<f64> = polls
                                .iter()
                                .filter(|p| p.problem.is_none())
                                .filter_map(|p| followed(p, &name).and_then(read))
                                .collect();
                            summary_of(&values)
                        })
                        .collect(),
                    problems: problems.clone(),
                });
            }
        }
    }
    rows
}

/// Several runs in one spreadsheet: a row for each poll, naming its run.
pub fn csv_many(runs: &[Results]) -> String {
    let metrics = metrics_of(runs);
    let mut out = String::from("Report,Run from (UTC),Run to (UTC),System,Time (UTC)");
    for m in &metrics {
        out.push(',');
        out.push_str(&csv_text(m.label()));
    }
    out.push_str(",Problem\n");
    for run in runs {
        for (name, polls) in &run.systems {
            for poll in polls {
                out += &format!(
                    "{},{},{},{},{}",
                    csv_text(&run.report.name),
                    time(run.from),
                    time(run.to),
                    csv_text(name),
                    time(poll.at)
                );
                for m in &metrics {
                    out.push(',');
                    if run.report.metrics.contains(m) {
                        out.push_str(&number(poll.values.get(m)));
                    }
                }
                out.push(',');
                out.push_str(&csv_text(poll.problem.as_deref().unwrap_or("")));
                out.push('\n');
            }
        }
    }
    out
}

/// Several runs in one file, each as its own export.
pub fn json_many(runs: &[Results]) -> String {
    let each: Vec<serde_json::Value> = runs
        .iter()
        .filter_map(|r| serde_json::from_str(&r.json()).ok())
        .collect();
    serde_json::json!({"format":"linxterm-report-set","runs":each}).to_string()
}

/// One system in a running report.
#[derive(Debug, Clone, Serialize)]
pub struct SystemRun {
    pub id: String,
    pub name: String,
    /// When its last poll began.
    pub last: Option<u64>,
    pub polls: Vec<Poll>,
    pub busy: bool,
    /// Due in this round, and waiting for room among the polls running at once.
    pub waiting: bool,
    /// The round its newest poll belongs to.
    pub round: u32,
    /// Tries made again in this round, and when the next one is.
    pub tries: u32,
    pub retry_at: Option<u64>,
    /// The poll that failed, kept as the round's result if no try after it does better.
    #[serde(skip)]
    failed: Option<Poll>,
    /// What alerts look back over: the polls of earlier periods too, since a value can be held
    /// across the end of one, and for as long as a period lasts.
    #[serde(skip)]
    watched: std::collections::VecDeque<Poll>,
}

/// A day of polls has one more than a day has minutes, and rounds are not on the second.
const MOST_WATCHED: usize = MOST_SAMPLES + 2;

impl SystemRun {
    fn keep(&mut self, mut poll: Poll) {
        if poll.round.is_none() && self.round > 0 {
            poll.round = Some(self.round);
        }
        if self.tries > 0 {
            if let Some(problem) = &mut poll.problem {
                *problem = format!("{problem} Tried {} times.", self.tries + 1);
            }
        }
        self.watched.push_back(poll.clone());
        if self.watched.len() > MOST_WATCHED {
            self.watched.pop_front();
        }
        self.polls.push(poll);
        if self.polls.len() > MOST_SAMPLES {
            self.polls.remove(0);
        }
    }
    /// No further try in this round: what failed last is its result.
    fn give_up(&mut self) {
        self.retry_at = None;
        if let Some(poll) = self.failed.take() {
            // The try that was still to come was not made.
            self.tries = self.tries.saturating_sub(1);
            self.keep(poll);
        }
        self.tries = 0;
    }
}

/// A report running by hand, for one round or rounds until a time, or on its schedule, period
/// after period. Each round polls every system, a round each interval from the start.
#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub report: Report,
    /// Run by hand, not on its schedule.
    pub once: bool,
    /// For a run by hand, when its rounds stop; none runs one round.
    pub until: Option<u64>,
    /// Rounds begun, and when the next begins.
    pub round: u32,
    pub next_round: u64,
    pub started: u64,
    /// When this period began, and when it ends; a run once has no end but its last poll.
    pub period_from: u64,
    pub period_end: Option<u64>,
    pub systems: Vec<SystemRun>,
    /// Alerts raised and still holding, by system id and measurement, so that each is raised once.
    #[serde(skip)]
    holding: std::collections::BTreeSet<(String, String)>,
}

impl Run {
    /// `systems` are each chosen session's id and name, in the report's order. A run by hand
    /// (`once`) with `until` polls in rounds until then, and otherwise one round.
    pub fn new(
        report: &Report,
        systems: Vec<(String, String)>,
        now: u64,
        once: bool,
        until: Option<u64>,
    ) -> Self {
        Self {
            report: report.clone(),
            once,
            until: if once { until } else { None },
            round: 0,
            next_round: now,
            started: now,
            period_from: now,
            period_end: if once {
                None
            } else {
                report.period.map(|p| now + u64::from(p))
            },
            systems: systems
                .into_iter()
                .map(|(id, name)| SystemRun {
                    id,
                    name,
                    last: None,
                    polls: Vec::new(),
                    busy: false,
                    waiting: false,
                    round: 0,
                    tries: 0,
                    retry_at: None,
                    failed: None,
                    watched: Default::default(),
                })
                .collect(),
            holding: Default::default(),
        }
    }
    /// Whether rounds are still to begin: a run by hand stops after its one round or at its time.
    fn more_rounds(&self, now: u64) -> bool {
        match (self.once, self.until) {
            (false, _) => true,
            (true, None) => self.round == 0,
            (true, Some(end)) => now < end,
        }
    }
    /// The systems to poll now, at most `room` of them, which are then busy until their poll is
    /// recorded. At each round every system is due; those beyond the room wait for it, and one
    /// still answering the round before is not polled twice.
    pub fn due(&mut self, now: u64, room: usize) -> Vec<usize> {
        if self.more_rounds(now) && now >= self.next_round {
            self.round += 1;
            for system in &mut self.systems {
                if !system.busy {
                    system.give_up();
                    system.waiting = true;
                }
            }
            // The next round keeps the rhythm from the start; rounds missed while the computer
            // slept are not made up.
            let interval = u64::from(self.report.interval.max(1));
            while self.next_round <= now {
                self.next_round += interval;
            }
        }
        let mut ready_now = Vec::new();
        for (index, system) in self.systems.iter_mut().enumerate() {
            if ready_now.len() >= room {
                break;
            }
            let again = system.retry_at.is_some_and(|at| now >= at);
            if (system.waiting || again) && !system.busy {
                system.waiting = false;
                system.retry_at = None;
                system.busy = true;
                system.last = Some(now);
                if !again {
                    system.round = self.round;
                }
                ready_now.push(index);
            }
        }
        ready_now
    }
    /// Stops a run by hand: no further round begins, and systems still waiting are not polled.
    pub fn stop(&mut self, now: u64) {
        if self.once {
            self.until = Some(now.min(self.until.unwrap_or(now)));
            self.round = self.round.max(1);
            for system in &mut self.systems {
                system.waiting = false;
                system.give_up();
            }
        }
    }
    /// Whether a poll that ended is to be tried again: it could not connect, and the report has
    /// tries left. The system then waits for its next try, and nothing is recorded yet.
    pub fn retry(&mut self, index: usize, poll: &Poll, now: u64) -> bool {
        let stopped = self.once && self.round > 0 && self.until.is_some_and(|end| now >= end);
        let (retries, delay) = (self.report.retries, u64::from(self.report.retry_delay));
        let Some(system) = self.systems.get_mut(index) else {
            return false;
        };
        if !poll.passing || system.tries >= retries || stopped {
            return false;
        }
        system.busy = false;
        system.tries += 1;
        system.retry_at = Some(now + delay);
        system.failed = Some(poll.clone());
        true
    }
    /// A poll ended: it is kept, and the alerts it raises are returned, each once while it holds.
    pub fn record(&mut self, index: usize, poll: Poll) -> Vec<Alert> {
        let Some(system) = self.systems.get_mut(index) else {
            return Vec::new();
        };
        system.busy = false;
        system.failed = None;
        system.keep(poll);
        system.tries = 0;
        let watched: &[Poll] = system.watched.make_contiguous();
        let mut raised = Vec::new();
        let checks = self
            .report
            .thresholds
            .iter()
            .map(|t| {
                (
                    format!("metric {:?}", t.metric),
                    evaluate(&system.name, t, watched),
                )
            })
            .chain(self.report.process_alerts.iter().map(|a| {
                (
                    format!("process {:?} {}", a.when, a.name),
                    evaluate_process(&system.name, a, watched),
                )
            }));
        for (what, alert) in checks {
            let key = (system.id.clone(), what);
            match alert {
                Some(alert) => {
                    if self.holding.insert(key) {
                        raised.push(alert);
                    }
                }
                None => {
                    // An unreachable system neither raises nor ends an alert.
                    if watched.last().is_some_and(|p| p.problem.is_none()) {
                        self.holding.remove(&key);
                    }
                }
            }
        }
        raised
    }
    pub fn polling(&self) -> usize {
        self.systems.iter().filter(|s| s.busy).count()
    }
    /// A run by hand is over when no round is to begin and no system is polling or waiting.
    pub fn finished(&self, now: u64) -> bool {
        self.once
            && self.round > 0
            && !self.more_rounds(now)
            && self
                .systems
                .iter()
                .all(|s| !s.busy && !s.waiting && s.retry_at.is_none())
    }
    /// What the run is, as its results say.
    pub fn kind(&self) -> &'static str {
        match (self.once, self.until) {
            (true, None) => "once",
            (true, Some(_)) => "run",
            (false, _) => "period",
        }
    }
    pub fn results(&self, to: u64) -> Results<'_> {
        Results {
            report: &self.report,
            from: self.period_from,
            to,
            systems: self
                .systems
                .iter()
                .map(|s| (s.name.clone(), s.polls.clone()))
                .collect(),
            kind: self.kind(),
            rounds: self.round,
        }
    }
    /// At the end of a period: its results as JSON, and the next period begun with no polls. The
    /// rounds go on in their rhythm.
    pub fn next_period(&mut self, now: u64) -> Option<String> {
        let end = self.period_end?;
        if now < end {
            return None;
        }
        let finished = self.results(end).json();
        self.period_from = end;
        self.period_end = self.report.period.map(|p| end + u64::from(p));
        for system in &mut self.systems {
            system.polls.clear();
        }
        Some(finished)
    }
}

/// Whether a connection that failed is worth trying again. A sign-in the server refused is not:
/// more of them can lock the account. Nor is a host key that is not trusted, or a key file or
/// session that has to be put right first.
fn passes(problem: &str) -> bool {
    let problem = problem.to_lowercase();
    ![
        "authentication",
        "sign-in",
        "password",
        "host key",
        "host certificate",
        "known_hosts",
        "private key",
        "identity file",
        "jump host.",
    ]
    .iter()
    .any(|settled| problem.contains(settled))
}

/// Poll one system: sign in as a file connection would, with only the secrets given, read its
/// measurements through SFTP (no command runs), and disconnect. A new or changed host key, or a
/// sign-in that needs a person, ends the poll with a problem instead of asking.
pub fn poll_system(
    session: crate::Session,
    known_hosts: Option<std::path::PathBuf>,
    secrets: Vec<(String, crate::credentials::Secret)>,
    metrics: &[Metric],
    follow: &[String],
    limit: std::time::Duration,
) -> Poll {
    use std::time::{Duration, Instant};
    let at = now_seconds();
    let failed = |problem: String, passing: bool| Poll {
        at,
        values: BTreeMap::new(),
        problem: Some(problem),
        round: None,
        processes: Vec::new(),
        passing,
    };
    let cache = std::sync::Arc::new(crate::credentials::Cache::holding(secrets));
    let connection = match crate::sftp::SftpConnection::connect_with_credentials(
        session,
        known_hosts,
        Some(cache),
    ) {
        Ok(connection) => connection,
        Err(error) => return failed(error, false),
    };
    connection.set_followed(follow.to_vec());
    connection.set_monitoring(true, true);
    let begun = Instant::now();
    let outcome = loop {
        let snapshot = connection.snapshot();
        if let Some(challenge) = &snapshot.challenge {
            let needs = if challenge.kind == "host_key" {
                "Needs attention: its host key is not known. Connect to it once from LinXTerm and check the key.".to_string()
            } else {
                "Needs attention: it asks for a sign-in. Save the session's password, or use a key."
                    .to_string()
            };
            break Err((needs, false));
        }
        if snapshot.phase == "error" {
            let passing = passes(&snapshot.message);
            break Err((snapshot.message.clone(), passing));
        }
        let sample = snapshot.monitoring.sample.as_ref();
        // The processor's use needs two readings, three seconds apart.
        if let Some(sample) = sample {
            // So do the processes followed, unless none of a name runs.
            let complete = (!metrics.contains(&Metric::Cpu) || sample.cpu_percent.is_some())
                && (follow.is_empty()
                    || sample.followed.len() == follow.len()
                        && sample.followed.iter().all(|p| p.cpu_percent.is_some()));
            // Windows is sampled every six seconds, so its processor use takes longer to come.
            let windows = sample
                .os_name
                .as_deref()
                .is_some_and(|os| os.contains("Windows"));
            let longest = Duration::from_secs(if windows { 30 } else { 15 });
            if complete || begun.elapsed() > longest {
                break Ok(sample.clone());
            }
        }
        if matches!(
            snapshot.monitoring.phase.as_str(),
            "unavailable" | "timeout"
        ) {
            break Err((
                "The system's measurements could not be read: LinXTerm reads Linux, the BSDs and Windows."
                    .to_string(),
                snapshot.monitoring.phase == "timeout",
            ));
        }
        if begun.elapsed() > limit {
            break Err(("No answer in time.".to_string(), true));
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    connection.disconnect();
    match outcome {
        Ok(sample) => Poll {
            at,
            values: metrics
                .iter()
                .filter_map(|m| m.read(&sample).map(|v| (*m, v)))
                .collect(),
            problem: None,
            round: None,
            processes: sample.followed,
            passing: false,
        },
        Err((problem, passing)) => failed(problem, passing),
    }
}

pub fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The reports kept beside the sessions, in `reports.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub reports: Vec<Report>,
    /// Days finished runs are kept in the history; none keeps them DEFAULT_KEEP_DAYS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_days: Option<u32>,
    /// Scheduled reports go on polling while LinXTerm is closed, in a background program started
    /// at sign-in. Off unless the person switches it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
}

impl Saved {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Cannot read the reports: {e}")),
        };
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("The reports file is damaged: {e}"))?;
        if value["format"] != REPORTS_FORMAT {
            return Err("The reports file is not one LinXTerm wrote.".into());
        }
        let saved: Self = serde_json::from_value(value["value"].clone())
            .map_err(|e| format!("The reports file is damaged: {e}"))?;
        saved.validate()?;
        Ok(saved)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.reports.len() > MOST_REPORTS {
            return Err(format!("Keep at most {MOST_REPORTS} reports."));
        }
        if self
            .history_days
            .is_some_and(|d| !(1..=LONGEST_KEEP_DAYS).contains(&d))
        {
            return Err(format!(
                "Keep the history from 1 to {LONGEST_KEEP_DAYS} days."
            ));
        }
        for r in &self.reports {
            r.validate()?;
        }
        Ok(())
    }
    /// Days finished runs are kept.
    pub fn keep_days(&self) -> u32 {
        self.history_days.unwrap_or(DEFAULT_KEEP_DAYS)
    }
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        self.validate()?;
        let text = serde_json::json!({"format":REPORTS_FORMAT,"value":self}).to_string();
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&path, &text)
            .map_err(|e| format!("Cannot save the reports: {e}"))
    }
}
