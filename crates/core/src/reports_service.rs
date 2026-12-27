//! Polling while LinXTerm is closed. A person who switches it on in Reports
//! starts a background program, `LinXTerm --reports-service`, which the system also starts at each
//! sign-in. It has no window and does not start Qt. While LinXTerm's window is open the window polls
//! and the program waits; once the window has closed, the program runs the scheduled reports with
//! the same scheduler ([`crate::report_scheduler`]), keeps their results in the history, sends
//! their alerts, shows them as desktop notifications and keeps them for the window to list.
//!
//! It runs only while the person is signed in, polls only scheduled reports, and needs the master
//! password remembered in the system's credential store, as schedules do when LinXTerm starts.
//! Switched off, it stops by itself within seconds and is no longer started at sign-in.
use crate::report_scheduler::{AlertEntry, Host, Scheduler};
use crate::reports::{self, Saved};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What starts the background program instead of the window.
pub const ARGUMENT: &str = "--reports-service";
const WINDOW_MARK: &str = "reports-window.json";
const SERVICE_MARK: &str = "reports-service.json";
const CLOSED_ALERTS: &str = "report-alerts-closed.jsonl";
const LOG: &str = "reports-service.log";
/// A mark older than this, in seconds, is from a program that is no longer running.
pub const FRESH: u64 = 6;
/// Alerts kept for the window while it is closed, newest last.
const MOST_CLOSED_ALERTS: usize = 500;
const LONGEST_LOG: u64 = 64 * 1024;

fn wall() -> u64 {
    reports::now_seconds()
}

/// A short hash of the data folder, naming what belongs to it alone: the remembered master
/// password, the entry that starts the program at sign-in. A LinXTerm with a folder of its own, as
/// each workspace and each of LinXTerm's checks has, never touches another's.
fn folder_hash(folder: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in folder.to_string_lossy().to_lowercase().bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The credential store's name for a master password remembered for reports.
pub fn remembered_master_key(folder: &Path) -> String {
    format!("linxterm-master-for-reports-{}", folder_hash(folder))
}

/// Whether the master password remembered for this folder is there and still right.
pub fn remembered_master_ok(folder: &Path) -> Result<bool, String> {
    match crate::credentials::saved_secret(&remembered_master_key(folder))? {
        Some(password) => crate::credentials::vault::verify_master(folder, &password),
        None => Ok(false),
    }
}

fn write_replacing(path: &Path, text: &str) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, text)?;
    std::fs::rename(&part, path)
}

fn read_fresh(folder: &Path, name: &str) -> Option<Value> {
    let text = std::fs::read_to_string(folder.join(name)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let at = value["at"].as_u64()?;
    (at + FRESH >= wall()).then_some(value)
}

/// The window says it is open, at each of its steps.
pub fn mark_window(folder: &Path) {
    let _ = write_replacing(
        &folder.join(WINDOW_MARK),
        &json!({"pid":std::process::id(),"at":wall()}).to_string(),
    );
}

/// The window closes: the background program may poll at once.
pub fn clear_window(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(WINDOW_MARK));
}

pub fn window_open(folder: &Path) -> bool {
    read_fresh(folder, WINDOW_MARK).is_some()
}

/// What the background program says of itself while it runs: none once it has stopped.
pub fn status(folder: &Path) -> Option<Value> {
    read_fresh(folder, SERVICE_MARK)
}

/// Alerts raised while the window was closed, taken once: they are the window's from then on.
pub fn take_closed_alerts(folder: &Path) -> Vec<AlertEntry> {
    let path = folder.join(CLOSED_ALERTS);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(&path);
    text.lines()
        .filter_map(|line| serde_json::from_str::<AlertEntry>(line).ok())
        .map(|mut entry| {
            entry.while_closed = true;
            entry.seen = false;
            entry
        })
        .collect()
}

fn keep_closed_alerts(folder: &Path, raised: &[AlertEntry]) {
    let path = folder.join(CLOSED_ALERTS);
    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default();
    lines.extend(raised.iter().filter_map(|a| serde_json::to_string(a).ok()));
    let excess = lines.len().saturating_sub(MOST_CLOSED_ALERTS);
    lines.drain(..excess);
    let _ = write_replacing(&path, &(lines.join("\n") + "\n"));
}

/// The whole lines in the second half of `text`, which may hold letters of more than one byte.
fn newer_half(text: &str) -> &str {
    let half = text.floor_char_boundary(text.len() / 2);
    let rest = &text[half..];
    rest.find('\n').map_or(rest, |i| &rest[i + 1..])
}

/// What the program did, for a person to read; it keeps to its size by dropping its older half.
fn log(folder: &Path, line: &str) {
    crate::trace::event("service", "log", json!({"text":line}));
    let path = folder.join(LOG);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LONGEST_LOG) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let _ = std::fs::write(&path, newer_half(&text));
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{} {line}", wall());
    }
}

/// The program that is started, now and at sign-in: the AppImage itself when LinXTerm runs from one,
/// and an installation's launcher, which starts the version installed last.
pub fn program() -> Result<PathBuf, String> {
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|p| Path::new(p).is_absolute()) {
        return Ok(PathBuf::from(image));
    }
    std::env::current_exe()
        .map(|own| crate::install::launcher_for(&own))
        .map_err(|e| format!("Cannot find LinXTerm's program: {e}"))
}

/// The program this one was started from, to see when an update has replaced it.
struct Own {
    running: PathBuf,
    start: PathBuf,
    made: Option<std::time::SystemTime>,
    /// A change seen once already: a package may still be putting its files in place.
    seen: Option<std::time::SystemTime>,
}

impl Own {
    fn new() -> Option<Self> {
        let running = std::env::current_exe().ok()?;
        let start = program().ok()?;
        let made = Self::made(&start);
        Some(Self {
            running,
            start,
            made,
            seen: None,
        })
    }
    fn made(path: &Path) -> Option<std::time::SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }
    /// Whether a newer LinXTerm is there to go on in this one's place.
    fn replaced(&mut self) -> bool {
        if crate::install::superseded(&self.running) {
            return true;
        }
        // In an installation the version chosen says it all; elsewhere the file itself changes.
        if self.start != self.running && std::env::var_os("APPIMAGE").is_none() {
            return false;
        }
        let now = Self::made(&self.start);
        if now.is_none() || now == self.made {
            self.seen = None;
            return false;
        }
        let settled = self.seen == now;
        self.seen = now;
        settled
    }
}

/// At the window's start: an entry an earlier version made, naming that version's own program, is
/// written again for what is installed now. One the person has removed stays removed.
pub fn renew_autostart(folder: &Path) {
    // Windows' own startup entry for an app from the Store names no program that could be old.
    if crate::store_app::package().is_none() && autostart(folder) {
        let _ = set_autostart(folder, true);
    }
}

/// The arguments the program is started with.
pub fn arguments(folder: &Path) -> Vec<String> {
    vec![
        ARGUMENT.to_string(),
        "--data-dir".to_string(),
        folder.to_string_lossy().into_owned(),
    ]
}

/// The background program, started now on its own: it outlives the window.
pub fn start_now(folder: &Path, extra: &[String]) -> Result<(), String> {
    start_from(&program()?, folder, extra)
}

fn start_from(program: &Path, folder: &Path, extra: &[String]) -> Result<(), String> {
    let mut command = std::process::Command::new(program);
    command
        .args(arguments(folder))
        .args(extra)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        // The window's own input and output stay its own: a program that started it, and waits
        // for them to close, would otherwise wait for the background program too.
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: the handle is the process's own, and only its inheritance changes.
            unsafe {
                let handle = GetStdHandle(which);
                if !handle.is_null() && handle as isize != -1 {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
        // No console, and away from the window's job.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        if command
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Out of the window's process group, so that closing a terminal it was started from does
        // not end it too.
        command.process_group(0);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot start the background program: {e}"))
}

/// Starts the background program of each data folder that asked for it. Windows' startup entry for
/// LinXTerm from the Microsoft Store names no folder, so this is what it starts.
pub fn start_listed() -> Result<(), String> {
    let mut problem = None;
    for folder in crate::store_app::folders_at_sign_in() {
        // A workspace that has gone stays in the list until its reports are switched off.
        if folder.is_dir() && status(&folder).is_none() {
            if let Err(e) = start_now(&folder, &[]) {
                problem = Some(e);
            }
        }
    }
    problem.map_or(Ok(()), Err)
}

/// Where the entry that starts it at sign-in is, as a person would look for it.
pub fn autostart_place(folder: &Path) -> String {
    if crate::store_app::package().is_some() {
        return "Windows' Settings, Apps, Startup".into();
    }
    #[cfg(windows)]
    {
        format!(
            "HKEY_CURRENT_USER\\{}\\{}",
            platform::RUN_KEY,
            autostart_name(folder)
        )
    }
    #[cfg(not(windows))]
    {
        platform::desktop_file(folder)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// The name of the entry that starts it at sign-in: one for each data folder.
pub fn autostart_name(folder: &Path) -> String {
    format!("LinXTerm reports {}", folder_hash(folder))
}

/// Starts the program at each sign-in, or no longer.
pub fn set_autostart(folder: &Path, on: bool) -> Result<(), String> {
    if let Some(package) = crate::store_app::package() {
        return crate::store_app::set_at_sign_in(package, folder, on);
    }
    platform::set(folder, on)
}

/// Whether the program is started at sign-in.
pub fn autostart(folder: &Path) -> bool {
    if let Some(package) = crate::store_app::package() {
        return crate::store_app::at_sign_in(package, folder);
    }
    platform::get(folder)
}

#[cfg(windows)]
mod platform {
    use std::path::Path;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    /// One argument as Windows' programs read their command line.
    fn quoted(text: &str) -> String {
        let mut out = String::from("\"");
        let mut slashes = 0;
        for c in text.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.push_str(&"\\".repeat(slashes * 2 + 1));
                    out.push('"');
                    slashes = 0;
                    continue;
                }
                _ => {}
            }
            if c != '\\' {
                out.push_str(&"\\".repeat(slashes));
                slashes = 0;
                out.push(c);
            }
        }
        out.push_str(&"\\".repeat(slashes * 2));
        out.push('"');
        out
    }
    pub fn set(folder: &Path, on: bool) -> Result<(), String> {
        let key = wide(RUN_KEY);
        let name = wide(&super::autostart_name(folder));
        if !on {
            // SAFETY: the strings are NUL-terminated and live for the call.
            let code =
                unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
            return match code {
                ERROR_SUCCESS | 2 => Ok(()),
                code => Err(format!(
                    "Windows did not remove the sign-in entry ({code})."
                )),
            };
        }
        let program = super::program()?;
        let line = std::iter::once(program.to_string_lossy().into_owned())
            .chain(super::arguments(folder))
            .map(|a| quoted(&a))
            .collect::<Vec<_>>()
            .join(" ");
        let value = wide(&line);
        // SAFETY: as above; the size is the value's in bytes, its NUL included.
        let code = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("Windows did not keep the sign-in entry ({code})."))
        }
    }
    pub fn get(folder: &Path) -> bool {
        let key = wide(RUN_KEY);
        let name = wide(&super::autostart_name(folder));
        let mut size = 0u32;
        // SAFETY: only the size is asked for.
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        code == ERROR_SUCCESS
    }
}

/// On a Mac, a LaunchAgent of the person's own: macOS reads it at each sign-in, and lists it under
/// Login Items, where it can be turned off as well.
#[cfg(target_os = "macos")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod launch_agent {
    use std::path::{Path, PathBuf};
    pub fn label(folder: &Path) -> String {
        format!(
            "{}.reports-{}",
            crate::mac_app::IDENTIFIER,
            &super::autostart_name(folder)["LinXTerm reports ".len()..]
        )
    }
    pub fn desktop_file(folder: &Path) -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        Some(
            home.join("Library/LaunchAgents")
                .join(format!("{}.plist", label(folder))),
        )
    }
    fn escaped(text: &str) -> String {
        text.chars()
            .filter(|c| !c.is_control())
            .map(|c| match c {
                '&' => "&amp;".into(),
                '<' => "&lt;".into(),
                '>' => "&gt;".into(),
                c => c.to_string(),
            })
            .collect()
    }
    pub fn text(folder: &Path, program: &Path) -> String {
        let arguments: String = std::iter::once(program.to_string_lossy().into_owned())
            .chain(super::arguments(folder))
            .map(|a| format!("        <string>{}</string>\n", escaped(&a)))
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{}</string>
    <key>AssociatedBundleIdentifiers</key>
    <string>{}</string>
    <key>ProgramArguments</key>
    <array>
{arguments}    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Background</string>
</dict>
</plist>
"#,
            escaped(&label(folder)),
            crate::mac_app::IDENTIFIER
        )
    }
    pub fn set(folder: &Path, on: bool) -> Result<(), String> {
        let file = desktop_file(folder).ok_or("The home folder is not known.")?;
        if !on {
            return match std::fs::remove_file(&file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("Cannot remove {}: {e}", file.display())),
            };
        }
        let program = super::program()?;
        if let Some(problem) = crate::mac_app::passing_place(&program) {
            return Err(problem.into());
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&file, text(folder, &program))
            .map_err(|e| format!("Cannot write {}: {e}", file.display()))
    }
    pub fn get(folder: &Path) -> bool {
        desktop_file(folder).is_some_and(|f| f.is_file())
    }
}
#[cfg(target_os = "macos")]
use launch_agent as platform;

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use std::path::{Path, PathBuf};
    pub fn desktop_file(folder: &Path) -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config.join("autostart").join(format!(
            "linxterm-reports-{}.desktop",
            &super::autostart_name(folder)["LinXTerm reports ".len()..]
        )))
    }
    /// One argument of a desktop entry's Exec line, quoted as the specification says, then
    /// escaped as its strings are.
    pub fn quoted(text: &str) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '"' | '`' | '$' | '\\' => {
                    out.push('\\');
                    out.push(c);
                }
                '%' => out.push_str("%%"),
                '\n' | '\r' | '\t' => out.push(' '),
                _ => out.push(c),
            }
        }
        out.push('"');
        out.replace('\\', "\\\\")
    }
    pub fn set(folder: &Path, on: bool) -> Result<(), String> {
        let file =
            desktop_file(folder).ok_or("Cannot find the folder of programs started at sign-in.")?;
        if !on {
            return match std::fs::remove_file(&file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("Cannot remove {}: {e}", file.display())),
            };
        }
        let program = super::program()?;
        let exec = std::iter::once(program.to_string_lossy().into_owned())
            .chain(super::arguments(folder))
            .map(|a| quoted(&a))
            .collect::<Vec<_>>()
            .join(" ");
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=LinXTerm reports\nComment=Polls LinXTerm's scheduled reports while LinXTerm is closed\nExec={exec}\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n"
        );
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&file, text).map_err(|e| format!("Cannot write {}: {e}", file.display()))
    }
    pub fn get(folder: &Path) -> bool {
        desktop_file(folder).is_some_and(|f| f.is_file())
    }
}

/// How the program runs: its data folder.
pub struct Options {
    pub folder: PathBuf,
}

impl Options {
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let folder = match args.iter().position(|a| a == "--data-dir") {
            Some(i) => PathBuf::from(args.get(i + 1).ok_or("Name the data folder.")?),
            None => crate::default_store_path()?
                .parent()
                .ok_or("Cannot locate application data directory")?
                .to_path_buf(),
        };
        if !folder.is_absolute() {
            return Err("The data folder must be absolute.".into());
        }
        Ok(Self { folder })
    }
}

/// The program's whole run. It returns when switched off, or at once when another already runs
/// for the same folder.
pub fn run(options: Options) -> Result<(), String> {
    let folder = options.folder.clone();
    if !folder.is_dir() {
        return Err("The data folder does not exist.".into());
    }
    let me = std::process::id();
    if status(&folder).is_some_and(|s| s["pid"].as_u64() != Some(u64::from(me))) {
        return Ok(());
    }
    let started = wall();
    let mut scheduler = Scheduler::default();
    let mut saved = Saved::default();
    let mut sessions = Vec::new();
    let mut loaded: Option<Instant> = None;
    let mut allowed = false;
    let mut master_checked: Option<Instant> = None;
    let mut raised_total = 0usize;
    log(&folder, "started");
    let mut own = Own::new();
    let mut successor = None;
    let outcome = loop {
        // A trace recording takes in what this program does too.
        crate::trace::join_if_recording(&folder, crate::trace::Process::Service);
        if loaded.is_none_or(|at| at.elapsed() >= Duration::from_secs(5)) {
            loaded = Some(Instant::now());
            match Saved::load(&folder.join("reports.json")) {
                Ok(s) => saved = s,
                Err(problem) => log(&folder, &problem),
            }
            if !saved.background {
                log(&folder, "switched off: stopping");
                break Ok(());
            }
            if own.as_mut().is_some_and(Own::replaced) {
                log(&folder, "LinXTerm was updated: the new version goes on");
                successor = own.take().map(|own| own.start);
                break Ok(());
            }
            match crate::SessionStore::load(&folder.join("sessions.json")) {
                Ok(store) => sessions = store.sessions,
                Err(problem) => log(&folder, &problem),
            }
            // Another started for this folder at the same moment: the one written last stays.
            if status(&folder).is_some_and(|s| s["pid"].as_u64() != Some(u64::from(me))) {
                break Ok(());
            }
        }
        if !allowed && master_checked.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
            master_checked = Some(Instant::now());
            match remembered_master_ok(&folder) {
                Ok(true) => allowed = true,
                Ok(false) => log(
                    &folder,
                    "waiting: the master password is not remembered for reports",
                ),
                Err(problem) => log(&folder, &problem),
            }
        }
        let host = Host {
            now: wall(),
            sessions: sessions.clone(),
            history: Some(folder.join("report-results")),
        };
        let state = if window_open(&folder) {
            if !scheduler.runs.is_empty() {
                scheduler.end_scheduled(&host, &saved);
                log(&folder, "the window opened: it polls now");
            }
            "window"
        } else if !allowed {
            "master"
        } else {
            let tick = scheduler.tick(&host, &saved, true);
            if !tick.raised.is_empty() {
                raised_total += tick.raised.len();
                keep_closed_alerts(&folder, &tick.raised);
                let pairs: Vec<(String, reports::Alert)> = tick
                    .raised
                    .iter()
                    .map(|a| (a.report.clone(), a.alert.clone()))
                    .collect();
                if let Some((title, body)) = crate::report_scheduler::notification(&pairs) {
                    let _ = crate::notify::notify(&title, &body);
                }
            }
            "polling"
        };
        let scheduled = saved.reports.iter().filter(|r| r.period.is_some()).count();
        let mark = json!({"pid":me,"started":started,"at":wall(),"state":state,"scheduled":scheduled,
            "running":scheduler.runs.len(),"polling":scheduler.polling(),"alerts":raised_total,"now":host.now});
        let _ = write_replacing(&folder.join(SERVICE_MARK), &mark.to_string());
        std::thread::sleep(Duration::from_secs(1));
    };
    // What a period had polled is kept, as when the window opens.
    let host = Host {
        now: wall(),
        sessions,
        history: Some(folder.join("report-results")),
    };
    scheduler.end_scheduled(&host, &saved);
    let _ = std::fs::remove_file(folder.join(SERVICE_MARK));
    crate::notify::finish();
    if let Some(next) = successor {
        if let Err(problem) = start_from(&next, &folder, &[]) {
            log(&folder, &problem);
        }
    }
    outcome
}
