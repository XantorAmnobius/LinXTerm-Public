//! Auditing a session: what it did, kept for a time, for the record. Chosen for each
//! saved session, and of four kinds:
//!
//! - **connections**: when a tab of the session opened, reconnected, ended and closed, where to and
//!   for how long;
//! - **the terminal's transcript**: what the terminal showed, as its log keeps it. A password typed
//!   at a prompt is not shown by the remote system, so it is not in the transcript;
//! - **file transfers**: each file panel job on the session's tab, when it ends: what, how much,
//!   and how it ended;
//! - **agents' actions**: each operation an agent asked of the session's tab, and whether it was done.
//!
//! The choices are in `audit-settings.json`, apart from the sessions file, which older versions read
//! as before. Each session's record is a file a day, `audit/<session>/<yyyy-mm-dd>.jsonl`, one JSON
//! line an event, each carrying the SHA-256 of the line before it, so that a line changed or taken
//! out afterwards shows. Records older than the days chosen, 30 unless chosen otherwise, are removed.
use crate::live::SessionOwner;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "audit-settings.json";
pub const FOLDER: &str = "audit";
pub const FORMAT: &str = "linxterm-audit-settings";
pub const DEFAULT_DAYS: u32 = 30;
pub const LONGEST_DAYS: u32 = 3650;
/// The first line of a day's file follows this.
const START: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const MOST_LINE: usize = 16_384;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    #[serde(default)]
    pub connections: bool,
    #[serde(default)]
    pub transcript: bool,
    #[serde(default)]
    pub files: bool,
    #[serde(default)]
    pub agents: bool,
    #[serde(default = "default_days")]
    pub keep_days: u32,
}

fn default_days() -> u32 {
    DEFAULT_DAYS
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            connections: false,
            transcript: false,
            files: false,
            agents: false,
            keep_days: DEFAULT_DAYS,
        }
    }
}

impl Choice {
    pub fn any(&self) -> bool {
        self.connections || self.transcript || self.files || self.agents
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    format: String,
    #[serde(default)]
    pub sessions: BTreeMap<String, Choice>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            sessions: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(dir.join(SETTINGS)) {
            Ok(text) => {
                let s: Self = serde_json::from_str(&text)
                    .map_err(|_| format!("The audit settings file is damaged. Put {SETTINGS} back from a backup in LinXTerm's data folder, or remove it and choose what to audit again."))?;
                if s.format != FORMAT {
                    return Err("The audit settings file is not LinXTerm's.".into());
                }
                Ok(s)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&dir.join(SETTINGS), &text)
    }
    pub fn get(&self, session: &str) -> Choice {
        self.sessions.get(session).cloned().unwrap_or_default()
    }
    pub fn set(&mut self, session: &str, choice: Choice) -> Result<(), String> {
        if session.is_empty() || session.len() > 80 {
            return Err("Choose a saved session.".into());
        }
        if !(1..=LONGEST_DAYS).contains(&choice.keep_days) {
            return Err(format!("Keep the record for 1 to {LONGEST_DAYS} days."));
        }
        // Switched off, how long to keep what there is still counts: without it, a record kept for a
        // year was cleared down to 30 days within the hour.
        if choice.any() || choice.keep_days != DEFAULT_DAYS {
            self.sessions.insert(session.into(), choice);
        } else {
            self.sessions.remove(session);
        }
        Ok(())
    }
}

/// A session id as a folder name: LinXTerm's own ids are safe already; anything else is not used.
fn safe(session: &str) -> Option<&str> {
    (!session.is_empty()
        && session.len() <= 80
        && session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(session)
}

pub fn session_folder(dir: &Path, session: &str) -> Option<PathBuf> {
    safe(session).map(|s| dir.join(FOLDER).join(s))
}

fn leap_year(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// The day of a time, as yyyy-mm-dd in UTC, without a time library.
pub fn day(at: u64) -> String {
    let mut days = at / 86_400;
    let mut year = 1970u64;
    loop {
        let length = if leap_year(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let leap = leap_year(year);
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
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    format!("{year:04}-{:02}-{:02}", month + 1, days + 1)
}

fn hash(line: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, line.as_bytes());
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The day's seal: how many lines it holds and its last line's hash, kept beside it as `<day>.jsonl.seal`. The
/// chain alone shows a line changed or removed only when a line follows it; with the seal, a last event changed
/// or removed, or a day emptied, shows too. Like the chain it is no signature: someone who
/// rewrites every link and the seal as well is not caught.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Seal {
    lines: usize,
    last: String,
}

/// Where a day begun with a seal starts its chain, instead of START; a day that starts here and has no seal has
/// lost it.
const SEALED_START: &str = "5ea1ed0000000000000000000000000000000000000000000000000000000000";

fn seal_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".seal");
    PathBuf::from(name)
}

fn read_seal(path: &Path) -> Option<Seal> {
    serde_json::from_slice(&std::fs::read(seal_path(path)).ok()?).ok()
}

fn write_seal(path: &Path, seal: &Seal) -> Result<(), String> {
    let target = seal_path(path);
    let pending = target.with_extension("seal-pending");
    std::fs::write(
        &pending,
        serde_json::to_vec(seal).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&pending, &target).map_err(|e| e.to_string())
}

/// The last line of an open day, read back from its end, so that a busy day does not read the whole file again
/// for every event (20 000 events were writing ever more slowly).
fn last_line(file: &mut std::fs::File) -> std::io::Result<Option<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let length = file.metadata()?.len();
    let mut span = length.min(65_536);
    loop {
        file.seek(SeekFrom::Start(length - span))?;
        let mut tail = Vec::new();
        Read::by_ref(file).take(span).read_to_end(&mut tail)?;
        let text = String::from_utf8_lossy(&tail);
        let text = text.trim_end_matches(['\n', '\r']);
        // Before the line's own start, a part of the line before may have been read: only what follows a
        // line break, or the file's own start, is whole.
        if let Some(at) = text.rfind('\n') {
            return Ok(Some(text[at + 1..].trim_end_matches('\r').to_string()));
        }
        if span == length {
            return Ok(Some(text.to_string()).filter(|l| !l.is_empty()));
        }
        span = length.min(span * 4);
    }
}

fn first_link(file: &mut std::fs::File) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0)).ok()?;
    let line = std::io::BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .find(|l| !l.is_empty())?;
    serde_json::from_str::<Value>(&line).ok()?["prev"]
        .as_str()
        .map(String::from)
}

/// Adds an event to a session's record for the day, chained to the line before it, and seals the day.
/// Another LinXTerm writing the same session's day waits its turn, so the chain stays one chain.
pub fn append(dir: &Path, session: &str, at: u64, mut event: Value) -> Result<(), String> {
    let folder = session_folder(dir, session).ok_or("This session cannot be audited.")?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!("{}.jsonl", day(at)));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.lock().map_err(|e| e.to_string())?;
    let last = last_line(&mut file).map_err(|e| e.to_string())?;
    let seal = read_seal(&path);
    // How many lines the day will hold, when its seal can be carried on. A seal that no longer matches, or a
    // sealed day whose seal is gone, is left as it is: the change it shows stays shown.
    let (previous, lines) = match (&last, &seal) {
        (None, None) => (SEALED_START.to_string(), Some(1)),
        (None, Some(_)) => (SEALED_START.to_string(), None),
        (Some(line), Some(seal)) => (
            hash(line),
            (seal.last == hash(line)).then_some(seal.lines + 1),
        ),
        (Some(line), None) => {
            // A day an older LinXTerm began is counted once, and sealed from now on.
            // Read through the locked file itself: on Windows its lock keeps other handles out.
            let older = first_link(&mut file).as_deref() == Some(START);
            let counted = older
                .then(|| {
                    use std::io::{Seek, SeekFrom};
                    file.seek(SeekFrom::Start(0)).ok()?;
                    chain(&mut file).ok().map(|(count, _, _)| count)
                })
                .flatten();
            (hash(line), counted.map(|c| c + 1))
        }
    };
    event["at"] = json!(at);
    event["prev"] = json!(previous);
    let mut line = event.to_string();
    if line.len() > MOST_LINE {
        // A very long detail is cut, and says so.
        event["detail"] = json!(format!(
            "{}…",
            event["detail"]
                .to_string()
                .chars()
                .take(2000)
                .collect::<String>()
        ));
        line = event.to_string();
    }
    writeln!(file, "{line}").map_err(|e| e.to_string())?;
    if let Some(lines) = lines {
        write_seal(
            &path,
            &Seal {
                lines,
                last: hash(&line),
            },
        )?;
    }
    Ok(())
}

/// The lines, the last line and whether the day began with a seal; or the first line whose link fails.
fn chain(file: impl std::io::Read) -> Result<(usize, Option<String>, bool), usize> {
    let mut previous = String::new();
    let mut count = 0;
    let mut sealed = false;
    let mut last = None;
    for line in std::io::BufReader::new(file).lines() {
        let Ok(line) = line else {
            return Err(count + 1);
        };
        if line.is_empty() {
            continue;
        }
        count += 1;
        let link = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|v| v["prev"].as_str().map(String::from));
        let ok = match link.as_deref() {
            Some(link) if count == 1 => {
                sealed = link == SEALED_START;
                sealed || link == START
            }
            Some(link) => link == previous,
            None => false,
        };
        if !ok {
            return Err(count);
        }
        previous = hash(&line);
        last = Some(line);
    }
    Ok((count, last, sealed))
}

/// Whether a day's record is as it was written: each line's link to the one before holds and, for a day kept
/// with a seal, the seal's count and last line match. Answers the lines, or the first line (from 1) whose link
/// does not hold; a line missing at the end is the one after the last that is left.
pub fn verify(path: &Path) -> Result<usize, usize> {
    let file = std::fs::File::open(path).map_err(|_| 1usize)?;
    // A LinXTerm part-way through writing an event finishes it first.
    let _ = file.lock_shared();
    let (count, last, sealed) = chain(&file)?;
    match read_seal(path) {
        Some(seal) if seal.lines != count => Err(count.min(seal.lines) + 1),
        Some(seal) if last.as_deref().map(hash).as_ref() != Some(&seal.last) => Err(count.max(1)),
        None if sealed => Err(count.max(1)),
        _ => Ok(count),
    }
}

/// The days a session's record holds, newest first, and the transcripts kept beside them.
pub fn days(dir: &Path, session: &str) -> Vec<String> {
    let Some(folder) = session_folder(dir, session) else {
        return Vec::new();
    };
    let mut found: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    e.file_name()
                        .to_str()
                        .and_then(|n| n.strip_suffix(".jsonl"))
                        .map(String::from)
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found.reverse();
    found
}

/// A day's events, at most `most`, as written.
pub fn read(dir: &Path, session: &str, day: &str, most: usize) -> Result<Vec<Value>, String> {
    if day.len() != 10 || !day.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err("Choose a day of the record.".into());
    }
    let path = session_folder(dir, session)
        .ok_or("Choose a saved session.")?
        .join(format!("{day}.jsonl"));
    let file =
        std::fs::File::open(path).map_err(|_| "There is no record of that day.".to_string())?;
    // A LinXTerm part-way through writing an event finishes it first.
    let _ = file.lock_shared();
    Ok(std::io::BufReader::new(&file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str(&l).ok())
        .take(most)
        .collect())
}

/// Removes records older than each session's days, transcripts with them.
pub fn purge(dir: &Path, settings: &Settings, now: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir.join(FOLDER)) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.filter_map(|e| e.ok()) {
        let session = entry.file_name().to_string_lossy().to_string();
        let keep = settings
            .sessions
            .get(&session)
            .map_or(DEFAULT_DAYS, |c| c.keep_days);
        let oldest = day(now.saturating_sub(u64::from(keep) * 86_400));
        for item in [entry.path(), entry.path().join("transcripts")] {
            let Ok(files) = std::fs::read_dir(&item) else {
                continue;
            };
            for file in files.filter_map(|f| f.ok()) {
                let name = file.file_name().to_string_lossy().to_string();
                // Names start with their day: yyyy-mm-dd.
                if name
                    .get(..10)
                    .is_some_and(|day| day.as_bytes()[4] == b'-' && *day < *oldest)
                    && file.path().is_file()
                    && std::fs::remove_file(file.path()).is_ok()
                {
                    removed += 1;
                }
            }
        }
    }
    removed
}

struct Seen {
    session: String,
    generation: String,
    ended: bool,
    since: u64,
    job: (u64, String),
}

/// Watches the window's tabs and writes what each audited session's choices ask for.
#[derive(Default)]
pub struct Auditor {
    settings: Settings,
    /// Why the choices could not be read. What was read last stays in force, and nothing is cleared:
    /// how long to keep each record is among them.
    problem: Option<String>,
    loaded: bool,
    seen: BTreeMap<String, Seen>,
    last_purge: u64,
}

impl Auditor {
    /// After the choices changed.
    pub fn reload(&mut self, dir: &Path) {
        match Settings::load(dir) {
            Ok(settings) => {
                self.settings = settings;
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        self.loaded = true;
    }
    /// Told once: why auditing is not as it was chosen.
    pub fn trouble(&mut self) -> Option<String> {
        self.problem
            .as_mut()
            .filter(|p| !p.is_empty())
            .map(std::mem::take)
    }
    pub fn choice(&self, session: &str) -> Choice {
        self.settings.get(session)
    }
    fn write(&self, dir: &Path, session: &str, at: u64, event: Value) {
        if let Err(e) = append(dir, session, at, event) {
            eprintln!("The audit record could not be written: {e}");
        }
    }
    pub fn observe(&mut self, dir: &Path, owner: &mut SessionOwner, now: u64) {
        if !self.loaded {
            self.reload(dir);
        }
        if now.saturating_sub(self.last_purge) > 3600 {
            self.last_purge = now;
            if self.problem.is_some() {
                self.reload(dir);
            }
            if self.problem.is_none() {
                purge(dir, &self.settings, now);
            }
        }
        if self.settings.sessions.is_empty() && self.seen.is_empty() {
            return;
        }
        let mut tabs: BTreeMap<String, (String, crate::Session, String, bool)> = BTreeMap::new();
        for (tab, (name, protocol, terminal)) in &owner.terminals {
            if let Some(Some(session)) = owner.origins.get(tab) {
                tabs.insert(
                    tab.clone(),
                    (
                        name.clone(),
                        session.clone(),
                        terminal.connection_generation.clone(),
                        terminal.ended,
                    ),
                );
                let _ = protocol;
            }
        }
        for (tab, (name, session)) in &owner.desktops {
            let generation = owner
                .desktop_states
                .get(tab)
                .map(|s| s.generation.clone())
                .unwrap_or_default();
            tabs.insert(
                tab.clone(),
                (name.clone(), session.clone(), generation, false),
            );
        }
        // Closed tabs.
        let gone: Vec<String> = self
            .seen
            .keys()
            .filter(|t| !tabs.contains_key(*t))
            .cloned()
            .collect();
        for tab in gone {
            if let Some(seen) = self.seen.remove(&tab) {
                if self.settings.get(&seen.session).connections {
                    self.write(dir, &seen.session, now, json!({"kind":"closed","tab":tab,"detail":format!("The tab closed after {}.", span(now - seen.since))}));
                }
            }
        }
        for (tab, (name, session, generation, ended)) in tabs {
            let choice = self.settings.get(&session.id);
            if !choice.any() {
                continue;
            }
            let protocol = session.settings.protocol_name();
            match self.seen.get_mut(&tab) {
                None => {
                    if choice.connections {
                        self.write(dir, &session.id, now, json!({"kind":"opened","tab":tab,"name":name,"protocol":protocol,"host":session.host,"port":session.port,
                            "detail":format!("Opened {protocol} to {}:{} as {name}.", session.host, session.port)}));
                    }
                    if choice.transcript {
                        if let Some((_, _, terminal)) = owner.terminals.get_mut(&tab) {
                            let folder =
                                session_folder(dir, &session.id).map(|f| f.join("transcripts"));
                            let stamp = format!("{}-{}", day(now), now % 86_400);
                            let started = folder.as_ref().map(|f| {
                                std::fs::create_dir_all(f)
                                    .map_err(|e| e.to_string())
                                    .and_then(|_| terminal.start_log(f, &stamp, &name))
                            });
                            let detail = match (started, terminal.log_state()) {
                                (Some(Ok(())), Some(state)) => {
                                    json!({"kind":"transcript","tab":tab,"file":state.path,"detail":"The terminal's transcript is recorded."})
                                }
                                (Some(Err(e)), _) => {
                                    json!({"kind":"transcript","tab":tab,"detail":format!("The transcript is not recorded: {e}")})
                                }
                                _ => {
                                    json!({"kind":"transcript","tab":tab,"detail":"The transcript is not recorded."})
                                }
                            };
                            self.write(dir, &session.id, now, detail);
                        }
                    }
                    self.seen.insert(
                        tab.clone(),
                        Seen {
                            session: session.id.clone(),
                            generation: generation.clone(),
                            ended,
                            since: now,
                            job: (0, String::new()),
                        },
                    );
                }
                Some(seen) => {
                    if choice.connections && seen.generation != generation && !generation.is_empty()
                    {
                        let event = json!({"kind":"reconnected","tab":tab,"detail":format!("Connected again to {}.", session.host)});
                        seen.generation = generation.clone();
                        seen.ended = ended;
                        self.write(dir, &session.id, now, event);
                    } else if choice.connections && ended && !seen.ended {
                        seen.ended = true;
                        let code = owner.terminals.get(&tab).and_then(|(_, _, t)| t.exit_code);
                        let detail = match code {
                            Some(code) => format!(
                                "The connection ended with code {code} after {}.",
                                span(now - seen.since)
                            ),
                            None => {
                                format!("The connection ended after {}.", span(now - seen.since))
                            }
                        };
                        self.write(
                            dir,
                            &session.id,
                            now,
                            json!({"kind":"ended","tab":tab,"detail":detail}),
                        );
                    } else {
                        seen.ended = ended;
                        seen.generation = generation.clone();
                    }
                }
            }
            if choice.files {
                if let Some(connection) = owner.files.get(&tab) {
                    let job = connection.job();
                    let seen = self.seen.get_mut(&tab).unwrap();
                    if job.id != 0
                        && job.state != "running"
                        && seen.job != (job.id, job.state.clone())
                    {
                        seen.job = (job.id, job.state.clone());
                        let event = json!({"kind":"file","tab":tab,"operation":job.operation,"state":job.state,"bytes":job.transferred,"items":job.item_count,
                            "detail":format!("{} {}: {}", job.operation, job.state, job.message.chars().take(300).collect::<String>())});
                        self.write(dir, &session.id, now, event);
                    }
                }
            }
        }
    }
    /// An agent's operation on a tab, when its session's choices ask for agents' actions.
    pub fn note_agent(
        &self,
        dir: &Path,
        owner: &SessionOwner,
        tab: &str,
        operation: &str,
        outcome: &Result<Value, String>,
        now: u64,
    ) {
        let Some(Some(session)) = owner.origins.get(tab) else {
            return;
        };
        if !self.settings.get(&session.id).agents {
            return;
        }
        let detail = match outcome {
            Ok(_) => format!("An agent's {operation} was done."),
            Err(e) => format!(
                "An agent's {operation} was refused: {}",
                e.chars().take(200).collect::<String>()
            ),
        };
        self.write(dir, &session.id, now, json!({"kind":"agent","tab":tab,"operation":operation,"ok":outcome.is_ok(),"detail":detail}));
    }
}

fn span(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}
