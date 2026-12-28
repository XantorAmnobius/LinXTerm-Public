//! The installed Chrome in browser tabs: one Chrome for each profile, a window of it in
//! each tab, its downloads, and control, which is on only while an agent uses a tab. The installed Firefox
//! is shown in the same way, without control.
//!
//! Nothing here waits: the window asks every tenth of a second, and each step is taken once the one
//! before it is seen to have happened.
use super::chrome_screen::Screen;
use super::*;
use linxterm_core::browser::{take, Coming};
use linxterm_core::chrome::{self, Arrivals, Keeping, Running};
use linxterm_core::chrome_agent::{Pointed, Work};
use linxterm_core::firefox;
use linxterm_core::outside_browser::{self, Here, Kind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const OPENING: Duration = Duration::from_secs(25);
const ENDING: Duration = Duration::from_secs(8);
const RETURNING: Duration = Duration::from_secs(12);
/// How long pages are given to load far enough to have their titles.
const TITLES: Duration = Duration::from_secs(6);
/// The room Chrome keeps around itself for a frame, which is left outside the tab.
const FRAME: f64 = if cfg!(windows) { 7.0 } else { 0.0 };

#[derive(Debug, Clone, PartialEq)]
enum Stage {
    Waiting,
    Open,
    /// The person closed it in Chrome, so its tab goes too.
    Closed,
    Ended(String),
}

/// Which browser, and which of its profiles.
type Key = (Kind, Keeping);

/// What people call it in a tab.
fn called(kind: Kind) -> &'static str {
    if kind == Kind::Firefox {
        "Firefox"
    } else {
        "Chrome"
    }
}

struct Tab {
    keeping: Key,
    address: String,
    stage: Stage,
    window: u64,
    title: String,
    /// Chrome's own number for the window, known while control is on and 0 until then.
    number: Arc<AtomicI64>,
    pointed: Arc<Mutex<Option<Pointed>>>,
    /// The command an agent sent last, which the next one waits for: a key must not overtake the click
    /// that says where it goes.
    before: Option<std::thread::JoinHandle<()>>,
}

enum Phase {
    Stopped,
    Running,
    /// Its windows are being set apart, before it is told to end with the one named.
    Parting(Instant, u64),
    Ending(Instant),
    /// The pages are coming back, and with control, Chrome's numbers for their windows.
    Returning(Instant, Option<mpsc::Receiver<Vec<i64>>>),
}

struct Profile {
    folder: PathBuf,
    held: PathBuf,
    program: PathBuf,
    kind: Kind,
    proxy: Vec<String>,
    /// Firefox reads its proxy from the profile.
    proxy_set: Option<String>,
    running: Option<Running>,
    /// On Windows: the Firefox that the program LinXTerm started has started in turn.
    process: Option<u32>,
    control: bool,
    wanted: bool,
    phase: Phase,
    arrivals: Arrivals,
    looked: Instant,
    /// On Windows: the Chrome whose new windows are kept out of sight until they are in their tabs, and
    /// until when.
    unseen: Option<u32>,
    unseen_until: Instant,
    coming: usize,
    /// Chrome asks the person where to save a download, and LinXTerm cannot answer for them.
    asking: bool,
    opening: Option<(String, BTreeSet<u64>, Instant)>,
    /// The windows that came back, from left to right.
    returned: Vec<u64>,
    /// On Linux, where Chrome is drawn.
    screen: Option<Screen>,
    scale: f64,
}

/// An agent's commands in Chrome, done away from the window: none while one runs, then its answer.
type Jobs = Arc<Mutex<BTreeMap<u64, Option<Value>>>>;

#[derive(Default)]
pub(super) struct ChromeState {
    profiles: BTreeMap<Key, Profile>,
    tabs: BTreeMap<String, Tab>,
    jobs: Jobs,
    next_job: u64,
    /// Temporary profiles whose Chrome is ending, removed once it has.
    leaving: Vec<(Profile, Instant)>,
    /// Screens no longer used, for the view to let go of.
    over: Vec<String>,
    /// Downloads on their way from another disk: their number and size, and the browser's name.
    moving: Vec<(u64, u64, &'static str, Coming)>,
}

struct Seen {
    window: u64,
    title: String,
    x: i64,
}

/// What a browser calls its window, without its own name at the end.
fn page_title(window: &str) -> String {
    [" - Google Chrome", " \u{2014} Mozilla Firefox"]
        .into_iter()
        .find_map(|end| window.strip_suffix(end))
        .unwrap_or(window)
        .to_string()
}

fn native(command: &str, payload: Value) -> Value {
    let answer = qobject::chrome_native_action(
        &QString::from(command),
        &QString::from(payload.to_string().as_str()),
    );
    serde_json::from_str(&answer.to_string()).unwrap_or_default()
}

fn windows_of(process: u32) -> Vec<Seen> {
    let answer = native("windows", json!({ "process": process }));
    let mut seen: Vec<Seen> = answer["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|w| Seen {
            window: w["window"]
                .as_str()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
            title: page_title(w["title"].as_str().unwrap_or("")),
            x: w["x"].as_i64().unwrap_or(0),
        })
        .collect();
    seen.sort_by_key(|w| w.x);
    seen
}

/// Chrome or Firefox, when it can be shown in a tab on this computer.
pub(super) fn installed(kind: Kind) -> Result<PathBuf, String> {
    let name = called(kind);
    let program = outside_browser::find(kind, &Here::this_computer())
        .ok_or_else(|| format!("{} was not found on this computer.", kind.name()))?;
    if !cfg!(windows) && linxterm_core::x11::xvnc().is_none() {
        return Err(format!("{name} in a tab needs TigerVNC's Xvnc (the tigervnc-standalone-server package), which was not found."));
    }
    Ok(program)
}

impl Profile {
    /// The X server its browser is on, on Linux.
    fn on_screen(&self) -> Option<chrome::OnScreen<'_>> {
        self.screen.as_ref().map(|s| chrome::OnScreen {
            number: s.number,
            authority: &s.authority,
            bus: self.kind == Kind::Firefox,
        })
    }
    fn start(&mut self, address: Option<&str>) -> Result<(), String> {
        let control = self.wanted;
        if self.kind == Kind::Firefox {
            // The X server knows nothing of the desktop's scale.
            let scale = (!cfg!(windows)).then_some(self.scale);
            let proxy = self.proxy_set.as_deref();
            let first = firefox::answers(&self.folder);
            firefox::prepare_profile(&self.folder, &self.held, proxy, scale, &first)?;
            let address = address.ok_or("Firefox opens with an address.")?;
            let arguments = firefox::arguments(&self.folder, address)?;
            self.process = None;
            let display = self.on_screen();
            self.running = Some(chrome::start(&self.program, &arguments, display, false)?);
            return Ok(());
        }
        chrome::prepare_profile(&self.folder, &self.held)?;
        let mut more = self.proxy.clone();
        if !cfg!(windows) {
            // The X server knows nothing of the desktop's scale.
            more.push(format!("--force-device-scale-factor={}", self.scale));
        }
        let arguments = chrome::arguments(&self.folder, address, &more, control, !cfg!(windows))?;
        let display = self.on_screen();
        self.running = Some(chrome::start(&self.program, &arguments, display, control)?);
        self.control = control;
        Ok(())
    }
    /// Tells when Chrome's windows are expected. They are put in their tabs at each LinXTerm window's next
    /// step, so it goes on a moment longer; then one that no tab took is shown.
    fn keep_unseen(&mut self) {
        if !cfg!(windows) {
            return;
        }
        // Chrome shows its windows once more as it ends, so the whole of starting again counts.
        let again = matches!(
            self.phase,
            Phase::Parting(..) | Phase::Ending(..) | Phase::Returning(..)
        );
        if self.opening.is_some() || again {
            self.unseen_until = Instant::now() + Duration::from_millis(700);
        }
        let wanted = self
            .process()
            .filter(|_| Instant::now() < self.unseen_until);
        if wanted != self.unseen {
            if let Some(process) = self.unseen {
                native("expect", json!({"process":process,"on":false}));
            }
            if let Some(process) = wanted {
                native("expect", json!({"process":process,"on":true}));
            }
            self.unseen = wanted;
        }
    }
    /// The program whose windows are shown, once it is known.
    fn process(&mut self) -> Option<u32> {
        let started = self.running.as_ref()?.pid;
        #[cfg(windows)]
        if self.kind == Kind::Firefox {
            if self.process.is_none() {
                self.process = firefox::started_by(started);
            }
            return self.process;
        }
        Some(started)
    }
    fn alive(&mut self) -> bool {
        self.running.as_mut().is_some_and(Running::alive)
    }
    /// Gives a page to the browser already running on the profile, for a window of its own.
    fn hand_over(&self, address: &str) -> Result<(), String> {
        let arguments = if self.kind == Kind::Firefox {
            firefox::arguments(&self.folder, address)?
        } else {
            // Without the line, which the running one has.
            chrome::arguments(&self.folder, Some(address), &[], false, !cfg!(windows))?
        };
        let display = self.on_screen();
        chrome::hand_over(&self.program, &arguments, display)
    }
    fn close(&mut self, window: u64) {
        match &mut self.screen {
            Some(screen) => screen.close(window as u32),
            None => {
                native("close", json!({"window":window.to_string()}));
            }
        }
    }
    fn windows(&mut self) -> Vec<Seen> {
        if let Some(screen) = &mut self.screen {
            let mut seen: Vec<Seen> = screen
                .browser_windows()
                .into_iter()
                .map(|w| Seen {
                    window: w.window.into(),
                    title: page_title(&w.title),
                    x: w.x.into(),
                })
                .collect();
            seen.sort_by_key(|w| w.x);
            return seen;
        }
        self.process().map_or_else(Vec::new, windows_of)
    }
    /// Tells Chrome to end with every window, so that all of them come back together. Firefox ends when the
    /// last of its windows is closed.
    fn end(&mut self, windows: &[u64]) {
        if self.kind == Kind::Firefox {
            let mut all: BTreeSet<u64> = self.windows().iter().map(|w| w.window).collect();
            all.extend(windows);
            for window in all {
                self.close(window);
            }
            return;
        }
        let window = windows.last().copied().unwrap_or(0);
        let Some(running) = &self.running else {
            return;
        };
        if let Some(line) = running.line.clone() {
            std::thread::spawn(move || line.end());
            return;
        }
        #[cfg(unix)]
        running.ask_to_end();
        native("end", json!({"window":window.to_string()}));
    }
}

impl ChromeState {
    fn tabs_of(&self, keeping: &Key) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|(_, t)| t.keeping == *keeping)
            .map(|(id, _)| id.clone())
            .collect()
    }
    fn fail(&mut self, keeping: &Key, why: &str) {
        for tab in self.tabs.values_mut().filter(|t| t.keeping == *keeping) {
            if tab.stage != Stage::Closed {
                tab.stage = Stage::Ended(why.into());
                tab.window = 0;
            }
        }
    }
    /// Takes each profile one step on, and gives the downloads that have arrived.
    fn step(&mut self) -> Vec<(Kind, PathBuf)> {
        let mut arrived = Vec::new();
        for keeping in self.profiles.keys().cloned().collect::<Vec<Key>>() {
            let mut profile = self.profiles.remove(&keeping).unwrap();
            if profile.looked.elapsed() >= Duration::from_millis(300) {
                profile.looked = Instant::now();
                let (coming, here) = profile.arrivals.look(&profile.held);
                profile.coming = coming;
                arrived.extend(here.into_iter().map(|path| (keeping.0, path)));
                let waits = profile.arrivals.unplaced > 0;
                profile.asking = match profile.screen.as_mut() {
                    Some(screen) => screen.answer_save(waits),
                    None => {
                        waits
                            && native(
                                "answer_save",
                                json!({"held":profile.held.to_string_lossy()}),
                            )["left"]
                                == true
                    }
                };
            }
            self.step_profile(&keeping, &mut profile);
            profile.keep_unseen();
            self.profiles.insert(keeping, profile);
        }
        self.leaving.retain_mut(|(profile, since)| {
            if profile.alive() {
                if since.elapsed() > ENDING {
                    profile.running.as_mut().unwrap().kill();
                }
                return true;
            }
            if profile.kind == Kind::Firefox {
                firefox::keep_answers(&profile.folder);
            }
            // Windows lets the files go a moment after the programs that held them.
            let gone = std::fs::remove_dir_all(&profile.folder).is_ok() || !profile.folder.exists();
            let _ = std::fs::remove_dir_all(&profile.held);
            self.over
                .extend(profile.screen.take().map(|s| s.key.clone()));
            !gone && since.elapsed() < ENDING * 4
        });
        arrived
    }
    fn step_profile(&mut self, keeping: &Key, profile: &mut Profile) {
        let name = called(keeping.0);
        let tabs = self.tabs_of(keeping);
        let waiting = tabs
            .iter()
            .find(|id| self.tabs[*id].stage == Stage::Waiting)
            .cloned();
        match &mut profile.phase {
            Phase::Stopped => {
                let Some(id) = waiting else {
                    return;
                };
                if !cfg!(windows) {
                    let name = profile
                        .folder
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if profile.screen.as_mut().is_none_or(Screen::ended) {
                        self.over
                            .extend(profile.screen.take().map(|s| s.key.clone()));
                        let folder = profile.held.with_file_name("screens");
                        match Screen::start(&folder, &name) {
                            Ok(screen) => profile.screen = Some(screen),
                            Err(error) => self.fail(keeping, &error),
                        }
                        return;
                    }
                    let screen = profile.screen.as_mut().unwrap();
                    if !screen.ready() {
                        if screen.since.elapsed() > Duration::from_secs(10) {
                            profile.screen = None;
                            self.fail(keeping, &format!("{name}'s X server did not answer."));
                        }
                        return;
                    }
                }
                let address = self.tabs[&id].address.clone();
                match profile.start(Some(&address)) {
                    Ok(()) => {
                        profile.opening = Some((id, BTreeSet::new(), Instant::now()));
                        profile.phase = Phase::Running;
                    }
                    Err(error) => self.fail(keeping, &error),
                }
            }
            Phase::Running => {
                if !profile.alive() {
                    let opening = profile.opening.take().is_some();
                    profile.running = None;
                    profile.phase = Phase::Stopped;
                    let open = tabs.iter().any(|id| self.tabs[id].stage == Stage::Open);
                    if opening && !open {
                        self.fail(keeping, &format!("{name} did not open here. LinXTerm's {name} profile may be in use by another LinXTerm window: close that one, then choose Open again."));
                    } else if open {
                        self.fail(
                            keeping,
                            &format!("{name} ended. Choose Open again to bring the page back."),
                        );
                    }
                    return;
                }
                if let Some((id, before, since)) = profile.opening.clone() {
                    let new = profile
                        .windows()
                        .into_iter()
                        .find(|w| !before.contains(&w.window));
                    match (self.tabs.get_mut(&id), new) {
                        (Some(tab), Some(found)) => {
                            tab.window = found.window;
                            tab.title = found.title;
                            tab.number = Arc::default();
                            tab.stage = Stage::Open;
                            profile.opening = None;
                            // Opened while control was on already: agents need its number too.
                            let line = profile.running.as_ref().and_then(|r| r.line.clone());
                            if let Some(line) = line {
                                let number = tab.number.clone();
                                let others: Vec<i64> = tabs
                                    .iter()
                                    .filter(|other| **other != id)
                                    .map(|other| self.tabs[other].number.load(Ordering::SeqCst))
                                    .collect();
                                std::thread::spawn(move || {
                                    let end = Instant::now() + Duration::from_secs(8);
                                    while Instant::now() < end {
                                        // Chrome counts up, so the newest has the highest.
                                        let new = line
                                            .windows()
                                            .into_keys()
                                            .filter(|n| !others.contains(n))
                                            .max();
                                        if let Some(new) = new {
                                            number.store(new, Ordering::SeqCst);
                                            return;
                                        }
                                        std::thread::sleep(Duration::from_millis(100));
                                    }
                                });
                            }
                        }
                        // Its tab was closed meanwhile.
                        (None, Some(found)) => {
                            profile.close(found.window);
                            profile.opening = None;
                        }
                        (tab, None) if since.elapsed() > OPENING => {
                            if let Some(tab) = tab {
                                tab.stage = Stage::Ended(format!(
                                    "{name} did not open a window for this tab."
                                ));
                            }
                            profile.opening = None;
                        }
                        _ => {}
                    }
                    return;
                }
                if profile.wanted != profile.control {
                    let first = tabs.iter().find(|id| self.tabs[*id].stage == Stage::Open);
                    let Some(first) = first else {
                        return;
                    };
                    let window = self.tabs[first].window;
                    for (at, id) in tabs.iter().enumerate() {
                        native("let_go", json!({ "tab": id, "at": at }));
                        if let Some(screen) = &mut profile.screen {
                            screen.apart(self.tabs[id].window as u32, at);
                        }
                    }
                    profile.returned.clear();
                    profile.phase = Phase::Parting(Instant::now(), window);
                    return;
                }
                if let Some(id) = waiting {
                    let before = profile.windows().iter().map(|w| w.window).collect();
                    let address = self.tabs[&id].address.clone();
                    match profile.hand_over(&address) {
                        Ok(()) => profile.opening = Some((id, before, Instant::now())),
                        Err(error) => {
                            self.tabs.get_mut(&id).unwrap().stage = Stage::Ended(error);
                        }
                    }
                }
            }
            // A moment, in which Chrome notes where its windows are.
            Phase::Parting(since, window) => {
                if since.elapsed() > Duration::from_millis(300) {
                    let window = *window;
                    profile.end(&[window]);
                    profile.phase = Phase::Ending(Instant::now());
                }
            }
            Phase::Ending(since) => {
                let late = since.elapsed() > ENDING;
                if profile.alive() {
                    if late {
                        profile.running.as_mut().unwrap().kill();
                    }
                    return;
                }
                profile.running = None;
                match profile.start(None) {
                    Ok(()) => profile.phase = Phase::Returning(Instant::now(), None),
                    Err(error) => {
                        profile.phase = Phase::Stopped;
                        self.fail(keeping, &error);
                    }
                }
            }
            Phase::Returning(since, numbers) => {
                let (since, numbers) = (*since, numbers.take());
                let open: Vec<String> = tabs
                    .iter()
                    .filter(|id| self.tabs[*id].stage == Stage::Open)
                    .cloned()
                    .collect();
                let found = profile.windows();
                if found.len() < open.len() && since.elapsed() < RETURNING {
                    if !profile.running.as_mut().is_some_and(Running::alive) {
                        profile.running = None;
                        profile.phase = Phase::Stopped;
                        self.fail(
                            keeping,
                            "Chrome ended. Choose Open again to bring the page back.",
                        );
                    }
                    if matches!(profile.phase, Phase::Returning(..)) {
                        profile.phase = Phase::Returning(since, numbers);
                    }
                    return;
                }
                // Before control sets them anew below.
                if profile.returned.is_empty() {
                    profile.returned = found.iter().map(|w| w.window).collect();
                }
                let mut known = Vec::new();
                let line = profile.running.as_ref().and_then(|r| r.line.clone());
                if let Some(line) = line {
                    let Some(numbers) = numbers else {
                        // Set apart from left to right, so that each can be told on the screen.
                        let (tell, heard) = mpsc::channel();
                        let count = found.len();
                        std::thread::spawn(move || {
                            let end = Instant::now() + Duration::from_secs(8);
                            let mut windows = line.windows();
                            while windows.len() < count && Instant::now() < end {
                                std::thread::sleep(Duration::from_millis(100));
                                windows = line.windows();
                            }
                            for (at, window) in windows.keys().enumerate() {
                                let set = |bounds: Value| {
                                    let _ = line.ask(
                                        "Browser.setWindowBounds",
                                        json!({"windowId":window,"bounds":bounds}),
                                    );
                                };
                                set(json!({"windowState":"normal"}));
                                // On Windows it can be seen for a moment, so it is small.
                                let (width, height) =
                                    if cfg!(windows) { (160, 80) } else { (900, 600) };
                                set(
                                    json!({"left":80 + 60 * at,"top":80,"width":width,"height":height}),
                                );
                            }
                            std::thread::sleep(Duration::from_millis(200));
                            let _ = tell.send(windows.into_keys().collect::<Vec<i64>>());
                        });
                        profile.phase = Phase::Returning(since, Some(heard));
                        return;
                    };
                    match numbers.try_recv() {
                        Ok(told) => known = told,
                        Err(mpsc::TryRecvError::Empty) => {
                            profile.phase = Phase::Returning(since, Some(numbers));
                            return;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {}
                    }
                }
                // Asked again, now that they stand apart, and then in the order they came back.
                let mut found: Vec<(Seen, i64)> = profile
                    .windows()
                    .into_iter()
                    .enumerate()
                    .map(|(at, w)| (w, known.get(at).copied().unwrap_or(0)))
                    .collect();
                found.sort_by_key(|(w, _)| {
                    profile
                        .returned
                        .iter()
                        .position(|r| *r == w.window)
                        .unwrap_or(usize::MAX)
                });
                let titles: Vec<&str> =
                    open.iter().map(|id| self.tabs[id].title.as_str()).collect();
                let seen: Vec<&str> = found.iter().map(|(w, _)| w.title.as_str()).collect();
                let late = since.elapsed() > TITLES;
                let Some(told) = chrome::tell_apart(&titles, &seen, late) else {
                    // The pages are still loading. What Chrome told of its windows is kept.
                    let (tell, heard) = mpsc::channel();
                    let _ = tell.send(known);
                    profile.phase = Phase::Returning(since, Some(heard));
                    return;
                };
                let mut found: Vec<Option<(Seen, i64)>> = found.into_iter().map(Some).collect();
                for (id, at) in open.iter().zip(told) {
                    match at.and_then(|at| found[at].take()) {
                        Some(window) => self.give(id, window),
                        None => self.tabs.get_mut(id).unwrap().stage = Stage::Waiting,
                    }
                }
                profile.phase = Phase::Running;
            }
        }
    }
    fn give(&mut self, id: &str, (seen, number): (Seen, i64)) {
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.window = seen.window;
            tab.title = seen.title;
            tab.number = Arc::new(AtomicI64::new(number));
            tab.stage = Stage::Open;
        }
    }
    /// Lets a tab's window go, and Chrome with it when a temporary profile is no longer used.
    pub(super) fn forget(&mut self, id: &str) {
        let Some(tab) = self.tabs.remove(id) else {
            return;
        };
        native("let_go", json!({ "tab": id }));
        if tab.stage == Stage::Open {
            if let Some(profile) = self.profiles.get_mut(&tab.keeping) {
                profile.close(tab.window);
            }
        }
        native("drop", json!({ "tab": id }));
        if tab.keeping.1.temporary() {
            if let Some(profile) = self.profiles.remove(&tab.keeping) {
                self.leaving.push((profile, Instant::now()));
            }
        }
    }
    /// As LinXTerm closes: every Chrome it started ends, and temporary profiles go.
    pub(super) fn shut_down(&mut self) {
        let mut ending: Vec<(bool, Profile)> = self
            .leaving
            .drain(..)
            .map(|(profile, _)| (true, profile))
            .collect();
        for (keeping, mut profile) in std::mem::take(&mut self.profiles) {
            let windows: Vec<u64> = self
                .tabs
                .iter()
                .filter(|(_, t)| t.keeping == keeping && t.stage == Stage::Open)
                .map(|(id, t)| {
                    native("let_go", json!({ "tab": id }));
                    t.window
                })
                .collect();
            profile.end(&windows);
            ending.push((keeping.1.temporary(), profile));
        }
        self.tabs.clear();
        let end = Instant::now() + Duration::from_secs(4);
        for (temporary, profile) in &mut ending {
            while profile.alive() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            if profile.alive() {
                profile.running.as_mut().unwrap().kill();
            }
            if *temporary {
                if profile.kind == Kind::Firefox {
                    firefox::keep_answers(&profile.folder);
                }
                // Windows can take a while to let go of the files when the computer is busy.
                for _ in 0..80 {
                    let _ = std::fs::remove_dir_all(&profile.folder);
                    if !profile.folder.exists() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = std::fs::remove_dir_all(&profile.held);
            }
        }
    }
}

impl Drop for ChromeState {
    fn drop(&mut self) {
        self.shut_down();
    }
}

fn not_taken(from: &str, error: &str) -> String {
    format!("It could not be taken from {from}: {error}")
}

impl qobject::SessionManager {
    /// Whether a session's tab shows the installed Chrome or Firefox, and why not when it was to.
    pub(super) fn chrome_wanted(&self, tab: &str) -> Option<Result<PathBuf, String>> {
        match self.rust().origins.get(tab).and_then(Option::as_ref) {
            Some(Session {
                settings: Settings::Browser { chrome: true, .. },
                ..
            }) => Some(installed(Kind::Chrome)),
            Some(Session {
                settings: Settings::Browser { firefox: true, .. },
                ..
            }) => Some(installed(Kind::Firefox)),
            _ => None,
        }
    }
    fn chrome_open(mut self: Pin<&mut Self>, id: &str, scale: f64) -> Result<(), String> {
        let data = self
            .browser_library_path()?
            .parent()
            .map(Path::to_path_buf)
            .ok_or("LinXTerm has no data folder.")?;
        let session = self
            .rust()
            .origins
            .get(id)
            .cloned()
            .flatten()
            .ok_or("Choose an open browser tab.")?;
        let Settings::Browser {
            url,
            keep_signins,
            proxy,
            firefox,
            ..
        } = &session.settings
        else {
            return Err("Choose an open browser tab.".into());
        };
        let kind = if *firefox {
            Kind::Firefox
        } else {
            Kind::Chrome
        };
        let program = installed(kind)?;
        let keeping = (
            kind,
            Keeping::of(&session.id, id, *keep_signins, proxy.is_some()),
        );
        let (proxy, proxy_set) = proxy
            .as_ref()
            .or(self.rust().workspace.preferences.browser_proxy.as_ref())
            .map(|p| outside_browser::proxy_setup(kind, p))
            .unwrap_or_default();
        let firefoxes = firefox::roots(&data, &Here::this_computer());
        let chromes = (data.join("chrome"), data.join("chrome-work"));
        let mut owner = self.as_mut().rust_mut();
        let state = &mut owner.chrome;
        if let Some(tab) = state.tabs.get_mut(id) {
            // Open again, after it ended.
            if matches!(tab.stage, Stage::Ended(_)) {
                tab.stage = Stage::Waiting;
            }
            return Ok(());
        }
        let (root, work) = if kind == Kind::Firefox {
            firefoxes
        } else {
            chromes
        };
        let folder = keeping.1.folder(&root, std::process::id());
        // An earlier run with this one's process number can have left a profile behind.
        if keeping.1.temporary() && !state.profiles.contains_key(&keeping) {
            let _ = std::fs::remove_dir_all(&folder);
        }
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        state
            .profiles
            .entry(keeping.clone())
            .or_insert_with(|| Profile {
                held: work.join("downloads-".to_string() + &name),
                folder,
                program,
                kind,
                proxy,
                proxy_set,
                running: None,
                process: None,
                control: false,
                wanted: false,
                phase: Phase::Stopped,
                arrivals: Arrivals::default(),
                looked: Instant::now(),
                unseen: None,
                unseen_until: Instant::now(),
                coming: 0,
                asking: false,
                opening: None,
                returned: Vec::new(),
                screen: None,
                scale,
            });
        state.tabs.insert(
            id.into(),
            Tab {
                keeping,
                address: url.clone(),
                stage: Stage::Waiting,
                window: 0,
                title: String::new(),
                number: Arc::default(),
                pointed: Arc::default(),
                before: None,
            },
        );
        Ok(())
    }
    /// A download that is whole joins LinXTerm's own, to be sent where a person chooses.
    fn chrome_arrived(
        mut self: Pin<&mut Self>,
        path: &Path,
        from: &'static str,
    ) -> Result<(), String> {
        let root = super::browser_bridge::staging_root(self.rust().path.as_deref())
            .ok_or("LinXTerm has no data folder to hold downloads.")?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mut owner = self.as_mut().rust_mut();
        let owner = &mut *owner;
        let downloads = &mut owner.browser.downloads;
        let item = downloads.begin(&root, &name, from)?;
        // Named as a temporary profile is, so that one a run leaves behind goes with those.
        let aside = format!("tab-{}-taken-{}", std::process::id(), item.id);
        let work = path.parent().and_then(Path::parent).unwrap_or(path);
        match take(path, &item.staged, &work.join(aside)) {
            Ok(None) => {
                downloads.progress(item.id, size, Some(size))?;
                downloads.fetched(item.id, true, "")
            }
            Ok(Some(coming)) => {
                downloads.progress(item.id, 0, Some(size))?;
                owner.chrome.moving.push((item.id, size, from, coming));
                Ok(())
            }
            Err(error) => downloads.fetched(item.id, false, &not_taken(from, &error)),
        }
    }
    /// Notes the downloads that have come over from another disk since, and says how many.
    fn chrome_moved(mut self: Pin<&mut Self>) -> usize {
        let mut owner = self.as_mut().rust_mut();
        let owner = &mut *owner;
        let downloads = &mut owner.browser.downloads;
        let before = owner.chrome.moving.len();
        owner.chrome.moving.retain(|(id, size, from, coming)| {
            let came = match coming.try_recv() {
                Ok(came) => came,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err("the copy stopped".into()),
            };
            // One discarded meanwhile has its file removed by this too.
            let _ = match came {
                Ok(()) => downloads
                    .progress(*id, *size, Some(*size))
                    .and_then(|()| downloads.fetched(*id, true, "")),
                Err(error) => downloads.fetched(*id, false, &not_taken(from, &error)),
            };
            false
        });
        before - owner.chrome.moving.len()
    }
    /// What agents are told of a Chrome tab beside its name.
    pub(super) fn chrome_told(&self, id: &str) -> Option<Value> {
        let state = &self.rust().chrome;
        let tab = state.tabs.get(id)?;
        let profile = state.profiles.get(&tab.keeping);
        if tab.keeping.0 == Kind::Firefox {
            return Some(
                json!({"browser":"Firefox","control":"not available: a person uses this tab. For a page an agent is to use, choose Chrome or LinXTerm's own browser for the session"}),
            );
        }
        let control = profile.is_some_and(|p| p.control);
        let mut told = json!({"browser":"Chrome","control":if control {"on"} else {"off: it comes on, and Chrome opens its pages again, when you first use this tab"}});
        // Every tab of the profile, as Chrome does not say which one a file is from.
        if let Some(profile) = profile.filter(|p| p.coming > 0) {
            told["downloads_coming"] = json!(profile.coming);
            if profile.asking {
                told["downloads_wait"] = json!("Chrome asks the person where to save a download. Ask them to press Save there, in the folder it offers.");
            }
        }
        Some(told)
    }
    pub(super) fn chrome_action(
        mut self: Pin<&mut Self>,
        command: &str,
        value: &Value,
    ) -> Result<Value, String> {
        let id = value["id"].as_str().unwrap_or("").to_string();
        match command {
            "chrome_ready" => installed(if value["firefox"] == true {
                Kind::Firefox
            } else {
                Kind::Chrome
            })
            .map(|_| json!({})),
            "chrome_open" => {
                let scale = value["scale"].as_f64().filter(|s| *s > 0.0);
                self.as_mut().chrome_open(&id, scale.unwrap_or(1.0))?;
                let tab = self.rust().chrome.tabs.get(&id);
                Ok(json!({"browser":tab.map(|t| called(t.keeping.0))}))
            }
            // One step on, and the windows of this LinXTerm window's tabs put where they belong.
            "chrome_tick" => {
                let arrived = self.as_mut().rust_mut().chrome.step();
                let mut new = Vec::new();
                for profile in self.as_mut().rust_mut().chrome.profiles.values_mut() {
                    if let Some(screen) = profile.screen.as_mut().filter(|s| s.plan.is_some()) {
                        if screen.ready() {
                            new.extend(screen.plan.take().map(|p| (screen.key.clone(), p)));
                        }
                    }
                }
                for (key, plan) in new {
                    self.as_mut().start_own_vnc(&key, plan, true)?;
                }
                let over = std::mem::take(&mut self.as_mut().rust_mut().chrome.over);
                for key in over {
                    self.as_mut().stop_vnc(&key);
                }
                let mut taken = self.as_mut().chrome_moved();
                for (kind, path) in &arrived {
                    if self.as_mut().chrome_arrived(path, called(*kind)).is_ok() {
                        taken += 1;
                    }
                }
                let mut told = json!({});
                let mut titles = Vec::new();
                let mut owner = self.as_mut().rust_mut();
                let ChromeState { profiles, tabs, .. } = &mut owner.chrome;
                for asked in value["tabs"].as_array().into_iter().flatten() {
                    let Some(id) = asked.as_str() else {
                        continue;
                    };
                    let Some(tab) = tabs.get_mut(id) else {
                        continue;
                    };
                    let mut profile = profiles.get_mut(&tab.keeping);
                    let settled = profile
                        .as_ref()
                        .is_some_and(|p| matches!(p.phase, Phase::Running));
                    let name = called(tab.keeping.0);
                    let opening = format!("Opening {name}…");
                    let mut state = json!({"stage":"opening","message":opening});
                    if tab.stage == Stage::Open && settled {
                        let mut place = value["place"].clone();
                        place["tab"] = json!(id);
                        place["window"] = json!(tab.window.to_string());
                        place["visible"] =
                            json!(value["place"]["visible"] == true && value["active"] == id);
                        let shown = match profile.as_mut().and_then(|p| p.screen.as_mut()) {
                            Some(screen) => screen.show(id, tab.window as u32, &place),
                            None => native("show", place),
                        };
                        if shown["gone"] == true {
                            tab.stage = Stage::Closed;
                            native("drop", json!({ "tab": id }));
                        } else {
                            tab.title = page_title(shown["title"].as_str().unwrap_or(""));
                            titles.push((id.to_string(), tab.title.clone()));
                            state = json!({"stage":"open","message":"","title":tab.title,"fullscreen":shown["fullscreen"],"focus":shown["focus"],"screen":shown["key"],"picture":shown["picture"],"again":shown["again"]});
                            // Until its screen is drawn, a click would go nowhere.
                            if shown["key"]
                                .as_str()
                                .is_some_and(|key| !super::vnc_bridge::drawn(key))
                            {
                                state["stage"] = json!("opening");
                                state["message"] = json!(opening);
                            }
                            if shown["behind"] == true {
                                state["stage"] = json!("behind");
                                state["message"] = json!(format!("This {name} window is behind another tab's. On Linux, tabs that share a profile are shown one at a time."));
                            }
                        }
                    } else if tab.stage == Stage::Open {
                        state["message"] = json!(if profile.as_ref().is_some_and(|p| p.wanted) {
                            "Chrome is starting again with control for an agent. Your pages are coming back…"
                        } else {
                            "Chrome is starting again without control. Your pages are coming back…"
                        });
                    }
                    match &tab.stage {
                        Stage::Closed => state = json!({"stage":"closed","message":""}),
                        Stage::Ended(why) => state = json!({"stage":"ended","message":why}),
                        _ => {}
                    }
                    state["browser"] = json!(name);
                    state["control"] = json!(profile
                        .as_ref()
                        .is_some_and(|p| p.control && p.wanted && settled));
                    state["asking"] = json!(profile.as_ref().is_some_and(|p| p.asking));
                    state["coming"] = json!(profile.map_or(0, |p| p.coming));
                    told[id] = state;
                }
                let busy = !owner.chrome.leaving.is_empty()
                    || !owner.chrome.over.is_empty()
                    || !owner.chrome.moving.is_empty();
                for (id, title) in titles {
                    self.as_mut().browser_page_named(&id, None, &title, None);
                }
                Ok(json!({"tabs":told,"arrived":taken,"busy":busy}))
            }
            // Only the front tab's window put where it belongs, with holes for what is open over it:
            // asked while a dialog is dragged, so that its hole keeps up with it.
            "chrome_place" => {
                let mut shown = Value::Null;
                let owner = self.as_mut().rust_mut();
                let ChromeState { profiles, tabs, .. } = &owner.chrome;
                if let Some((id, tab)) = value["active"]
                    .as_str()
                    .and_then(|id| tabs.get(id).map(|tab| (id, tab)))
                {
                    let ready = profiles
                        .get(&tab.keeping)
                        .is_some_and(|p| matches!(p.phase, Phase::Running) && p.screen.is_none());
                    if tab.stage == Stage::Open && ready {
                        let mut place = value["place"].clone();
                        place["tab"] = json!(id);
                        place["window"] = json!(tab.window.to_string());
                        shown = native("show", place);
                    }
                }
                Ok(json!({"picture":shown["picture"],"again":shown["again"]}))
            }
            "chrome_park" => {
                native("park", json!({ "tab": id }));
                Ok(json!({}))
            }
            "chrome_control" => {
                let on = value["on"] == true;
                let mut owner = self.as_mut().rust_mut();
                let state = &mut owner.chrome;
                let keeping = state
                    .tabs
                    .get(&id)
                    .map(|t| t.keeping.clone())
                    .ok_or("Choose an open Chrome tab.")?;
                if keeping.0 == Kind::Firefox {
                    return Err("Agents cannot use Firefox in a tab: Firefox can be worked from outside only through a network port that any program on this computer could use, so LinXTerm does not open one. Choose Chrome or LinXTerm's own browser for this session.".into());
                }
                let sharing = state.tabs_of(&keeping).len();
                state
                    .profiles
                    .get_mut(&keeping)
                    .ok_or("Choose an open Chrome tab.")?
                    .wanted = on;
                Ok(json!({ "tabs": sharing }))
            }
            "chrome_agent" => {
                let policy = self.rust().live.approvals.policy()?;
                let mut owner = self.as_mut().rust_mut();
                let frames = owner.browser.frames.clone();
                let state = &mut owner.chrome;
                let tab = state.tabs.get(&id).ok_or("Choose an open Chrome tab.")?;
                let line = state
                    .profiles
                    .get(&tab.keeping)
                    .filter(|p| p.control && matches!(p.phase, Phase::Running))
                    .and_then(|p| p.running.as_ref())
                    .and_then(|r| r.line.clone())
                    .ok_or("Chrome is not ready for agents yet. Try again in a moment.")?;
                let (window, pointed) = (tab.number.clone(), tab.pointed.clone());
                let work = Work {
                    line,
                    window,
                    tab: id,
                    frames,
                    pointed,
                    script: include_str!("browser_controls.js"),
                    draw: Arc::new(|png, notes| {
                        let drawn =
                            qobject::chrome_notes(&QString::from(png), &QString::from(notes))
                                .to_string();
                        serde_json::from_str(&drawn).ok()
                    }),
                    allowed: Arc::new(move |to| {
                        let Ok(address) = linxterm_core::browser::parse_address(to) else {
                            return Ok(());
                        };
                        let decision = linxterm_core::approvals::decide_connection(
                            &policy,
                            "browser",
                            &address.host,
                        );
                        match decision.verdict {
                            linxterm_core::approvals::Verdict::Block => {
                                Err(format!("Refused: {}", decision.reason))
                            }
                            _ => Ok(()),
                        }
                    }),
                    scale: value["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0),
                    frame: FRAME,
                };
                state.next_job += 1;
                let (job, jobs) = (state.next_job, state.jobs.clone());
                jobs.lock().unwrap().insert(job, None);
                let command = value["command"].clone();
                if let Some(tab) = state.tabs.get_mut(&work.tab) {
                    let before = tab.before.take();
                    tab.before = Some(std::thread::spawn(move || {
                        if let Some(before) = before {
                            let _ = before.join();
                        }
                        let answer = work.run(&command);
                        jobs.lock().unwrap().insert(job, Some(answer));
                    }));
                }
                Ok(json!({ "job": job }))
            }
            "chrome_job" => {
                let job = value["job"].as_u64().unwrap_or(0);
                let jobs = self.rust().chrome.jobs.clone();
                let mut jobs = jobs.lock().unwrap();
                match jobs.get(&job) {
                    None => Err("That command has gone.".into()),
                    Some(None) => Ok(json!({"done":false})),
                    Some(Some(_)) => {
                        let answer = jobs.remove(&job).flatten().unwrap_or_default();
                        drop(jobs);
                        // Where the tab is now, for the list agents see and what is asked of a person.
                        let front = answer["pages"]
                            .as_array()
                            .and_then(|pages| pages.iter().find(|p| p["current"] == true))
                            .cloned()
                            .unwrap_or_default();
                        self.as_mut().browser_page_named(
                            &id,
                            front["url"].as_str(),
                            front["title"].as_str().unwrap_or(""),
                            Some(answer["pages"].clone()),
                        );
                        Ok(json!({"done":true,"answer":answer}))
                    }
                }
            }
            _ => Err("Unknown browser action.".into()),
        }
    }
}
