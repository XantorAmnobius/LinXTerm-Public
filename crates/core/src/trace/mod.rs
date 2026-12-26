//! Traces for reporting a problem. A person who can make a problem happen again starts
//! a trace (Help › Record a trace), makes it happen, and stops it: LinXTerm writes one zip they can
//! attach to a report. A trace holds application details only:
//!
//! - what LinXTerm did and when: actions in the window and how long they took, connections' states,
//!   file jobs, agents' requests, notices shown, Qt's warnings, pauses of the window, and crashes;
//! - the versions of LinXTerm, Qt and the system, the screens, and the settings, with anything the
//!   person wrote only said to be set;
//! - never passwords, keys, terminal text or pictures of the screen, and no host, user, address,
//!   path or session name: each becomes a label (see [`scrub`]).
//!
//! While a trace records, its files are in `traces/active` in the data folder: `trace.json`, and one
//! file of events for each LinXTerm process that takes part (the window, agents' adapters, the
//! reports service), each kept to its first part and its latest, so a long trace stays bounded. A
//! trace started with "keep tracing after LinXTerm restarts" goes on in the next run, which notes
//! whether the last one ended normally; otherwise closing LinXTerm saves it.
pub mod crash;
pub mod scrub;
mod zip;

pub use crash::{install_crash_handler, install_panic_hook, without_error_box};
pub use scrub::{Kind, Scrubber};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const FOLDER: &str = "traces";
const ACTIVE: &str = "active";
const STATE: &str = "trace.json";
const FORMAT: &str = "linxterm-trace";
const PREFIX: &str = "LinXTerm-trace-";
/// Where problems are reported, unless the person sets another page (Configuration › Misc).
pub const DEFAULT_REPORT_PAGE: &str =
    "https://github.com/XantorAmnobius/LinXTerm-Public/issues/new";
/// Each process's events: its first part is kept, and its latest parts.
const SEGMENT_BYTES: u64 = 16 << 20;
const LATEST_SEGMENTS: u32 = 3;
const MOST_LINE: usize = 16_384;
/// The same quick action repeated within this is counted, not written each time.
const REPEAT_WINDOW: Duration = Duration::from_secs(10);
/// Slower actions are always written.
const SLOW_MS: u64 = 250;
/// How often a process looks whether the trace was stopped elsewhere.
const LOOK_EVERY: Duration = Duration::from_secs(2);

static ON: AtomicBool = AtomicBool::new(false);
static PROCESS: AtomicU8 = AtomicU8::new(0);
static SEGMENT_LIMIT: AtomicU64 = AtomicU64::new(SEGMENT_BYTES);
static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// Which LinXTerm program writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Process {
    Window,
    Adapter,
    Service,
}

impl Process {
    fn name(self) -> &'static str {
        match self {
            Process::Window => "window",
            Process::Adapter => "mcp",
            Process::Service => "service",
        }
    }
}

pub(crate) fn process_name() -> &'static str {
    match PROCESS.load(Ordering::Relaxed) {
        1 => "mcp",
        2 => "service",
        _ => "window",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    format: String,
    id: String,
    /// The key of the labels: it stays on this computer and is left out of the saved trace.
    secret: String,
    started_ms: u64,
    keep_after_restart: bool,
}

struct Repeat {
    since: Instant,
    count: u64,
    errors: u64,
    total_ms: u64,
    most_ms: u64,
}

struct Sink {
    folder: PathBuf,
    stem: String,
    segment: u32,
    file: File,
    written: u64,
    started: Instant,
    looked: Instant,
    scrub: Scrubber,
    repeats: BTreeMap<String, Repeat>,
}

/// Whether a trace is recording in this process: what every event checks first, cheaply.
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn active(data: &Path) -> PathBuf {
    data.join(FOLDER).join(ACTIVE)
}

fn read_state(folder: &Path) -> Option<State> {
    let text = fs::read_to_string(folder.join(STATE)).ok()?;
    serde_json::from_str::<State>(&text)
        .ok()
        .filter(|s| s.format == FORMAT)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect()
}

impl Sink {
    fn open(folder: &Path, state: &State, process: Process) -> Result<Self, String> {
        let stem = format!("{}-{}", process.name(), std::process::id());
        let file = Self::segment_file(folder, &stem, 0)?;
        crash::set_file(Some(&file));
        let _ = fs::write(folder.join(format!("{stem}.running")), b"");
        let mut scrub = Scrubber::new(&unhex(&state.secret));
        scrub.keep_folder(
            &folder
                .parent()
                .and_then(Path::parent)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            "‹data›",
        );
        if let Some(program) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            scrub.keep_folder(&program.display().to_string(), "‹install›");
        }
        for name in ["USERNAME", "USER", "LOGNAME"] {
            if let Some(user) = std::env::var_os(name) {
                scrub.know(Kind::User, &user.to_string_lossy());
            }
        }
        for name in ["COMPUTERNAME", "HOSTNAME", "USERDOMAIN"] {
            if let Some(machine) = std::env::var_os(name) {
                scrub.know(Kind::Host, &machine.to_string_lossy());
            }
        }
        if let Ok(machine) = fs::read_to_string("/etc/hostname") {
            scrub.know(Kind::Host, machine.trim());
        }
        Ok(Self {
            folder: folder.to_path_buf(),
            stem,
            segment: 0,
            file,
            written: 0,
            started: Instant::now(),
            looked: Instant::now(),
            scrub,
            repeats: BTreeMap::new(),
        })
    }

    fn segment_file(folder: &Path, stem: &str, segment: u32) -> Result<File, String> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join(format!("{stem}-{segment:03}.jsonl")))
            .map_err(|e| format!("Cannot write the trace: {e}"))
    }

    fn write(&mut self, category: &str, name: &str, fields: &Value) {
        if self.looked.elapsed() >= LOOK_EVERY {
            self.looked = Instant::now();
            if !self.folder.join(STATE).exists() {
                // Stopped by the window, or by another process.
                ON.store(false, Ordering::SeqCst);
                crash::set_file(None);
                return;
            }
        }
        let fields = self.scrub.value(fields);
        let mut line = json!({"t":now_ms(),"ms":self.started.elapsed().as_millis() as u64,
            "p":process_name(),"c":category,"e":name,"f":fields})
        .to_string();
        if line.len() > MOST_LINE {
            line = json!({"t":now_ms(),"p":process_name(),"c":category,"e":name,"f":{"cut":line.len()}})
                .to_string();
        }
        line.push('\n');
        if self.written + line.len() as u64 > SEGMENT_LIMIT.load(Ordering::Relaxed) {
            self.rotate();
        }
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.written += line.len() as u64;
        }
    }

    /// The next part; parts between the first and the latest few are removed.
    fn rotate(&mut self) {
        let next = self.segment + 1;
        let Ok(file) = Self::segment_file(&self.folder, &self.stem, next) else {
            return;
        };
        self.file = file;
        crash::set_file(Some(&self.file));
        self.segment = next;
        self.written = 0;
        if next > LATEST_SEGMENTS {
            let old = next - LATEST_SEGMENTS;
            let _ = fs::remove_file(self.folder.join(format!("{}-{old:03}.jsonl", self.stem)));
        }
    }

    fn flush_repeats(&mut self, all: bool) {
        let due: Vec<String> = self
            .repeats
            .iter()
            .filter(|(_, r)| all || r.since.elapsed() >= REPEAT_WINDOW)
            .map(|(k, _)| k.clone())
            .collect();
        for name in due {
            if let Some(r) = self.repeats.remove(&name) {
                if r.count > 0 {
                    self.write(
                        "action",
                        "repeated",
                        &json!({"name":name,"count":r.count,"errors":r.errors,
                            "total_ms":r.total_ms,"most_ms":r.most_ms,"over_ms":r.since.elapsed().as_millis() as u64}),
                    );
                }
            }
        }
    }

    fn close(&mut self, how: &str) {
        self.flush_repeats(true);
        self.write("trace", "process_ended", &json!({"how":how}));
        let _ = self.file.flush();
        let _ = fs::remove_file(self.folder.join(format!("{}.running", self.stem)));
    }
}

fn with_sink<R>(f: impl FnOnce(&mut Sink) -> R) -> Option<R> {
    if !enabled() {
        return None;
    }
    let mut guard = SINK.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().map(f)
}

/// Records one event. Every text in `fields` is made safe first; names are LinXTerm's own.
pub fn event(category: &str, name: &str, fields: Value) {
    with_sink(|sink| sink.write(category, name, &fields));
}

/// As [`event`], but never waits: for a panic, which may come while this thread writes.
pub(crate) fn try_event(category: &str, name: &str, fields: Value) {
    if !enabled() {
        return;
    }
    if let Ok(mut guard) = SINK.try_lock() {
        if let Some(sink) = guard.as_mut() {
            sink.write(category, name, &fields);
        }
    }
}

/// Records an action of the window: slow or failed ones each time, quick repeats as a count.
pub fn action(name: &str, ms: u64, error: Option<&str>) {
    with_sink(|sink| {
        sink.flush_repeats(false);
        if error.is_some() || ms >= SLOW_MS || !sink.repeats.contains_key(name) {
            sink.write("action", name, &json!({"ms":ms,"error":error}));
            if error.is_none() && ms < SLOW_MS {
                sink.repeats.insert(
                    name.to_string(),
                    Repeat {
                        since: Instant::now(),
                        count: 0,
                        errors: 0,
                        total_ms: 0,
                        most_ms: 0,
                    },
                );
            }
            return;
        }
        if let Some(r) = sink.repeats.get_mut(name) {
            r.count += 1;
            r.total_ms += ms;
            r.most_ms = r.most_ms.max(ms);
            r.errors += u64::from(error.is_some());
        }
    });
}

/// Notes a private value of the person's, to be replaced in everything written after.
pub fn know(kind: Kind, value: &str) {
    with_sink(|sink| sink.scrub.know(kind, value));
}

/// Notes the private values of saved data: sessions, VPNs, shared lists.
pub fn know_json(value: &Value) {
    with_sink(|sink| sink.scrub.know_json(value));
}

/// The label of a private value, such as a tab's id, the same everywhere in this trace.
pub fn label(kind: Kind, value: &str) -> String {
    with_sink(|sink| sink.scrub.label(kind, value)).unwrap_or_default()
}

/// Writes a file of details beside the events, such as about.json, made safe like events.
pub fn write_details(name: &str, value: &Value, settings: bool) {
    with_sink(|sink| {
        let safe = if settings {
            sink.scrub.settings(value)
        } else {
            sink.scrub.value(value)
        };
        let _ = fs::write(
            sink.folder.join(name),
            serde_json::to_string_pretty(&safe).unwrap_or_default(),
        );
    });
}

fn begin(folder: &Path, state: &State, process: Process) -> Result<(), String> {
    PROCESS.store(
        match process {
            Process::Window => 0,
            Process::Adapter => 1,
            Process::Service => 2,
        },
        Ordering::Relaxed,
    );
    let sink = Sink::open(folder, state, process)?;
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    ON.store(true, Ordering::SeqCst);
    Ok(())
}

/// Starts a trace in the data folder, recording from this process.
pub fn start(data: &Path, keep_after_restart: bool, process: Process) -> Result<Value, String> {
    let folder = active(data);
    if read_state(&folder).is_some() {
        return Err("A trace is recording already.".into());
    }
    crate::create_private_folder(&folder)
        .map_err(|e| format!("Cannot make the trace folder: {e}"))?;
    let mut id = [0u8; 8];
    let mut secret = [0u8; 32];
    getrandom::fill(&mut id).map_err(|_| "Cannot start a trace.")?;
    getrandom::fill(&mut secret).map_err(|_| "Cannot start a trace.")?;
    let state = State {
        format: FORMAT.into(),
        id: hex(&id),
        secret: hex(&secret),
        started_ms: now_ms(),
        keep_after_restart,
    };
    fs::write(
        folder.join(STATE),
        serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Cannot start a trace: {e}"))?;
    begin(&folder, &state, process)?;
    event(
        "trace",
        "started",
        json!({"keep_after_restart":keep_after_restart,"version":crate::package_version(),
            "os":std::env::consts::OS,"arch":std::env::consts::ARCH}),
    );
    Ok(status(data))
}

/// What a process found as it started while a trace recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    pub keep_after_restart: bool,
    /// Earlier runs of the window that did not end normally.
    pub unclean: usize,
}

/// Joins a trace that is recording, as a process starts. For the window it also says whether the
/// trace goes on (kept after restart) and how earlier runs ended.
pub fn resume(data: &Path, process: Process) -> Option<Resumed> {
    let folder = active(data);
    let state = read_state(&folder)?;
    let mine = format!("{}-{}.running", process.name(), std::process::id());
    let mut unclean = 0;
    if process == Process::Window {
        for entry in fs::read_dir(&folder).ok()?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("window-") && name.ends_with(".running") && name != mine {
                unclean += 1;
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    begin(&folder, &state, process).ok()?;
    event(
        "trace",
        "process_started",
        json!({"earlier_runs_ended_without_closing":unclean,"version":crate::package_version()}),
    );
    Some(Resumed {
        keep_after_restart: state.keep_after_restart,
        unclean,
    })
}

/// For a process that runs long, such as an agent's adapter: joins a trace started after it began.
/// It looks at most every two seconds.
pub fn join_if_recording(data: &Path, process: Process) {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    if enabled() {
        return;
    }
    {
        let mut looked = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
        if looked.is_some_and(|at| at.elapsed() < LOOK_EVERY) {
            return;
        }
        *looked = Some(Instant::now());
    }
    if active(data).join(STATE).exists() {
        let _ = resume(data, process);
    }
}

/// This process stops writing, as it ends normally; the trace goes on in the others.
pub fn end_process() {
    let mut guard = SINK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut sink) = guard.take() {
        if enabled() {
            sink.close("normally");
        }
    }
    ON.store(false, Ordering::SeqCst);
    crash::set_file(None);
}

/// Whether the trace recording should go on after this run, or be saved as LinXTerm closes.
pub fn kept_after_restart(data: &Path) -> Option<bool> {
    read_state(&active(data)).map(|s| s.keep_after_restart)
}

const README: &str = "LinXTerm trace\n\
\n\
This file records what LinXTerm did while the trace was recording, to find the cause of a problem.\n\
It holds application details only: LinXTerm's actions and how long they took, connections' states,\n\
file jobs, requests from AI agents, notices, Qt's warnings, pauses of the window and crashes; the\n\
versions of LinXTerm, Qt and the system, the screens, and the settings.\n\
\n\
It holds no passwords, keys, terminal text or pictures of the screen. Host names, user names,\n\
addresses, paths and the names of sessions were replaced by labels such as <host-3f2a1c>: the same\n\
host has the same label throughout, so events can be followed, but the label cannot be turned back\n\
into the name. Settings that hold something written by a person say only that they are set.\n\
\n\
Files: trace.json (when it started and stopped), about.json (versions and system), settings.json,\n\
and one .jsonl file of events for each LinXTerm program that took part (window, mcp, service),\n\
one JSON object a line: t (time, ms since 1970), ms (since that program joined), p (program),\n\
c (category), e (event) and f (its details).\n";

/// Stops the trace and saves it as a zip in `traces`: its path.
pub fn stop(data: &Path) -> Result<PathBuf, String> {
    let folder = active(data);
    let state = read_state(&folder).ok_or("No trace is recording.")?;
    event("trace", "stopped", json!({}));
    {
        let mut guard = SINK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut sink) = guard.take() {
            sink.close("trace stopped");
        }
        ON.store(false, Ordering::SeqCst);
        crash::set_file(None);
    }
    // Other processes see this and stop writing.
    let _ = fs::remove_file(folder.join(STATE));
    let stopped = now_ms();
    let mut files = vec![
        ("README.txt".to_string(), README.as_bytes().to_vec()),
        (
            "trace.json".to_string(),
            serde_json::to_vec_pretty(&json!({"format":FORMAT,"id":state.id,
                "started_ms":state.started_ms,"stopped_ms":stopped,
                "keep_after_restart":state.keep_after_restart}))
            .map_err(|e| e.to_string())?,
        ),
    ];
    let mut names: Vec<PathBuf> = fs::read_dir(&folder)
        .map_err(|e| format!("Cannot read the trace: {e}"))?
        .flatten()
        .map(|e| e.path())
        .collect();
    names.sort();
    let mut used = Vec::new();
    for path in names {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.ends_with(".running") {
            used.push(path);
            continue;
        }
        if !(name.ends_with(".jsonl") || name.ends_with(".json")) || name == STATE {
            continue;
        }
        if let Ok(bytes) = fs::read(&path) {
            files.push((name, bytes));
            used.push(path);
        }
    }
    let saved_dir = data.join(FOLDER);
    let seconds = stopped / 1000;
    let (year, month, day) = zip::civil((seconds / 86_400) as i64);
    let in_day = seconds % 86_400;
    let base = format!(
        "{PREFIX}{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        in_day / 3600,
        (in_day % 3600) / 60,
        in_day % 60
    );
    let mut target = saved_dir.join(format!("{base}.zip"));
    let mut n = 2;
    while target.exists() {
        target = saved_dir.join(format!("{base}-{n}.zip"));
        n += 1;
    }
    let bytes = zip::write(&files, seconds).map_err(|e| e.to_string())?;
    fs::write(&target, bytes).map_err(|e| format!("Cannot save the trace: {e}"))?;
    for path in used {
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_file(folder.join("about.json"));
    let _ = fs::remove_file(folder.join("settings.json"));
    let _ = fs::remove_dir(&folder);
    Ok(target)
}

fn valid_name(name: &str) -> bool {
    name.starts_with(PREFIX)
        && name.ends_with(".zip")
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// The saved traces, newest first: name and size.
pub fn saved(data: &Path) -> Vec<Value> {
    let mut found: Vec<(String, u64)> = fs::read_dir(data.join(FOLDER))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let bytes = e.metadata().ok()?.len();
                    valid_name(&name).then_some((name, bytes))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .map(|(name, bytes)| json!({"name":name,"bytes":bytes}))
        .collect()
}

/// Where a saved trace is, by its name.
pub fn saved_path(data: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err("Choose one of the saved traces.".into());
    }
    let path = data.join(FOLDER).join(name);
    if !path.is_file() {
        return Err("That trace is no longer there.".into());
    }
    Ok(path)
}

/// What a saved trace holds, each file cut at `most` bytes, for the person to read before sending.
pub fn review(data: &Path, name: &str, most: usize) -> Result<Value, String> {
    let path = saved_path(data, name)?;
    let bytes = fs::read(&path).map_err(|e| format!("Cannot read the trace: {e}"))?;
    let files = zip::read(&bytes, most)?;
    Ok(
        json!({"name":name,"files":files.into_iter().map(|(name, text)| {
        let cut = text.len() >= most;
        json!({"name":name,"text":String::from_utf8_lossy(&text),"cut":cut})
    }).collect::<Vec<_>>()}),
    )
}

/// Removes a saved trace.
pub fn delete_saved(data: &Path, name: &str) -> Result<(), String> {
    let path = saved_path(data, name)?;
    fs::remove_file(path).map_err(|e| format!("Cannot remove the trace: {e}"))
}

/// Whether a trace records, since when, and the saved ones.
pub fn status(data: &Path) -> Value {
    let state = read_state(&active(data));
    json!({"recording":state.is_some(),"here":enabled(),
        "started_ms":state.as_ref().map(|s| s.started_ms),
        "keep_after_restart":state.as_ref().map(|s| s.keep_after_restart),
        "saved":saved(data)})
}

/// The address a report opens: the page given, or the project's.
pub fn report_address(page: &str, title: &str, body: &str) -> String {
    let page = page.trim();
    let page = if page.is_empty() {
        DEFAULT_REPORT_PAGE
    } else {
        page
    };
    let encode = |text: &str| -> String {
        text.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    let joiner = if page.contains('?') { '&' } else { '?' };
    format!(
        "{page}{joiner}title={}&body={}",
        encode(title),
        encode(body)
    )
}

/// Checks the report page setting: an https address, or empty for the project's.
pub fn check_report_page(page: &str) -> Result<(), String> {
    let page = page.trim();
    if page.is_empty() {
        return Ok(());
    }
    if !page.starts_with("https://")
        || page.len() > 2048
        || page.chars().any(|c| c.is_control() || c == ' ')
    {
        return Err("Give the problem report page's https address, or leave it empty.".into());
    }
    Ok(())
}
