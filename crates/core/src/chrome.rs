//! The installed Chrome in a LinXTerm tab: its profile, starting it, catching its
//! downloads, and the line LinXTerm works it with when an agent uses the tab.
//!
//! A person browses in an ordinary Chrome that nothing controls: while a line is open Chrome tells
//! sites that it is automated, and some, such as Google's sign-in, then refuse it. The line is a pair
//! of pipes that only the program starting Chrome holds. No network port is opened, so nothing else on
//! this computer can use it.
use crate::browser::PageView;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Chrome's messages are JSON; a picture of a page is the largest of them.
const MOST_MESSAGE: usize = 64 * 1024 * 1024;
const USUAL_WAIT: Duration = Duration::from_secs(15);

/// Which profile a session's tab uses.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Keeping {
    /// LinXTerm's own, shared by every session that keeps sign-ins.
    Shared,
    /// A session with a proxy of its own: Chrome has one proxy for a whole profile.
    Session(String),
    /// A session that keeps no sign-ins: gone with its tab.
    Tab(String),
}

impl Keeping {
    pub fn of(session: &str, tab: &str, keep_signins: bool, own_proxy: bool) -> Self {
        match (keep_signins, own_proxy) {
            (false, _) => Self::Tab(tab.into()),
            (true, true) => Self::Session(session.into()),
            (true, false) => Self::Shared,
        }
    }
    pub fn temporary(&self) -> bool {
        matches!(self, Self::Tab(_))
    }
    /// Where it is kept in `root`, the browser's own folder. Temporary ones carry this run's number, and
    /// `sweep` removes those a run left.
    pub fn folder(&self, root: &Path, run: u32) -> PathBuf {
        let safe = |text: &str| -> String {
            text.chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .take(64)
                .collect()
        };
        match self {
            Self::Shared => root.join("linxterm"),
            Self::Session(id) => root.join(format!("session-{}", safe(id))),
            Self::Tab(id) => root.join(format!("tab-{run}-{}", safe(id))),
        }
    }
}

/// As LinXTerm starts: clears what tabs that keep nothing left behind when LinXTerm could not clear it itself, as after
/// a power cut or a crash.
pub fn clear_left_behind(data: &Path) {
    let here = crate::outside_browser::Here::this_computer();
    let firefox = crate::firefox::roots(data, &here);
    let folders = [
        data.join("chrome"),
        data.join("chrome-work"),
        firefox.0,
        firefox.1,
    ];
    sweep(&folders, |run| {
        run == std::process::id() || process_runs(run)
    });
}

/// Removes the temporary profiles of runs that are over from the folders given.
fn sweep(folders: &[PathBuf], alive: impl Fn(u32) -> bool) {
    let entries = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let run = name
            .strip_prefix("downloads-")
            .unwrap_or(&name)
            .strip_prefix("tab-")
            .and_then(|rest| rest.split('-').next())
            .and_then(|run| run.parse::<u32>().ok());
        if run.is_some_and(|run| !alive(run)) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether a program with this number runs.
pub fn process_runs(process: u32) -> bool {
    #[cfg(windows)]
    // SAFETY: the handle is closed again, and only asked whether its process has ended.
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
        };
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if handle.is_null() {
            return false;
        }
        let runs = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        runs
    }
    #[cfg(target_os = "linux")]
    return Path::new(&format!("/proc/{process}")).exists();
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        // macOS has no /proc. Signal 0 only asks; one that is not ours answers that it may not be asked.
        let Ok(process) = libc::pid_t::try_from(process) else {
            return false;
        };
        // SAFETY: signal 0 sends nothing. 0 itself would stand for LinXTerm's own group.
        process > 0
            && (unsafe { libc::kill(process, 0) } == 0
                || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
    }
}

/// Makes the profile and points its downloads at `held`, where LinXTerm waits for them. Everything else
/// in the person's choices is left alone.
pub fn prepare_profile(profile: &Path, held: &Path) -> Result<(), String> {
    let default = profile.join("Default");
    std::fs::create_dir_all(&default)
        .map_err(|e| format!("Cannot make Chrome's profile for LinXTerm: {e}"))?;
    std::fs::create_dir_all(held).map_err(|e| format!("Cannot make the download folder: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for folder in [profile, held] {
            let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
        }
    }
    let file = default.join("Preferences");
    let mut preferences: Value = match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "Chrome's preferences in LinXTerm's profile could not be read.")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            json!({"browser":{"check_default_browser":false,"has_seen_welcome_page":true}})
        }
        Err(error) => return Err(format!("Cannot read Chrome's preferences: {error}")),
    };
    let folder = held.to_string_lossy();
    for (group, name, value) in [
        ("download", "default_directory", json!(folder)),
        ("download", "prompt_for_download", json!(false)),
        ("download", "directory_upgrade", json!(true)),
        ("savefile", "default_directory", json!(folder)),
    ] {
        if !preferences[group].is_object() {
            preferences[group] = json!({});
        }
        preferences[group][name] = value;
    }
    let staged = default.join("Preferences.linxterm");
    std::fs::write(&staged, preferences.to_string())
        .and_then(|()| std::fs::rename(&staged, &file))
        .map_err(|e| format!("Cannot set Chrome's download folder: {e}"))
}

/// What Chrome is started with. `address` opens in a window of its own; without one, the pages that
/// were open when the profile was last used come back.
pub fn arguments(
    profile: &Path,
    address: Option<&str>,
    proxy: &[String],
    with_line: bool,
    x11: bool,
) -> Result<Vec<String>, String> {
    let mut made = vec![
        format!("--user-data-dir={}", profile.to_string_lossy()),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--hide-crash-restore-bubble".into(),
    ];
    if x11 {
        // Drawn by LinXTerm's own X server also where the desktop is Wayland. No keyring of the
        // desktop is asked for, as this Chrome is not on it.
        made.extend([
            "--ozone-platform=x11".into(),
            "--password-store=basic".into(),
        ]);
    }
    made.extend(proxy.iter().cloned());
    if with_line {
        made.push("--remote-debugging-pipe".into());
    }
    if with_line || !x11 {
        // Chrome stops drawing in a window that nobody sees. An agent works while LinXTerm is behind another
        // one; and on Windows Chrome does not notice that a window is seen again once it is held in a tab, where
        // it goes from out of sight, so its page would stay as it was.
        made.push("--disable-backgrounding-occluded-windows".into());
    }
    match address {
        Some(address) => {
            let checked = crate::browser::parse_address(address)?;
            made.push("--new-window".into());
            // Ends the options, so nothing after it is read as one.
            made.push("--".into());
            made.push(checked.url);
        }
        None => made.push("--restore-last-session".into()),
    }
    Ok(made)
}

/// Which of Chrome's windows belongs to which tab once they have come back, for each tab in order. The
/// windows are given from left to right, as they were set apart before Chrome ended.
///
/// A title tells a window, but a page can have another title each time, and has none while it loads. One
/// tab left over gets the one window left over; with more, `late` says whether to go by place, or to look
/// again in a moment.
pub fn tell_apart(tabs: &[&str], windows: &[&str], late: bool) -> Option<Vec<Option<usize>>> {
    let mut left: Vec<usize> = (0..windows.len()).collect();
    let mut told: Vec<Option<usize>> = tabs
        .iter()
        .map(|title| {
            let at = left
                .iter()
                .position(|w| !title.is_empty() && windows[*w] == *title)?;
            Some(left.remove(at))
        })
        .collect();
    if told.iter().filter(|t| t.is_none()).count() > 1 && !late {
        return None;
    }
    for tab in told.iter_mut().filter(|t| t.is_none()) {
        if !left.is_empty() {
            *tab = Some(left.remove(0));
        }
    }
    Some(told)
}

/// Files that arrive whole in the folder a browser downloads to. It writes under another name and gives a
/// file its own once it is complete. Firefox keeps the name meanwhile with an empty file.
#[derive(Debug, Default)]
pub struct Arrivals {
    sizes: BTreeMap<PathBuf, u64>,
    /// How many Chrome has not placed yet. They stay so while it asks where to save them.
    pub unplaced: usize,
}

impl Arrivals {
    fn unfinished(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        [".crdownload", ".tmp", ".part"]
            .iter()
            .any(|end| lower.ends_with(end))
            || lower.starts_with(".com.google.chrome.")
            || lower == "desktop.ini"
    }
    /// How many are on their way, and those that are complete: there with the same size twice.
    pub fn look(&mut self, held: &Path) -> (usize, Vec<PathBuf>) {
        let (mut coming, mut here, mut now) = (0, Vec::new(), BTreeMap::new());
        let mut part = false;
        self.unplaced = 0;
        for entry in std::fs::read_dir(held).into_iter().flatten().flatten() {
            let Ok(about) = entry.metadata() else {
                continue;
            };
            if !about.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if Self::unfinished(&name) {
                coming += 1;
                part |= name.ends_with(".part");
                self.unplaced +=
                    usize::from(name.ends_with(".tmp") || name.starts_with(".com.google.chrome."));
            } else if self.sizes.get(&entry.path()) == Some(&about.len()) {
                here.push((entry.path(), about.len()));
            } else {
                now.insert(entry.path(), about.len());
            }
        }
        if part {
            let kept;
            (kept, here) = here.into_iter().partition(|(_, size)| *size == 0);
            now.extend(kept);
        }
        self.sizes = now;
        (coming, here.into_iter().map(|(path, _)| path).collect())
    }
}

/// One of Chrome's tabs, as the line tells of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub target: String,
    session: String,
    pub url: String,
    pub title: String,
    pub loads: u64,
    pub loading: bool,
    /// What a dialog of the page's own asks; until a person answers it, the page does nothing else.
    pub dialog: Option<String>,
}

type Waiting = Mutex<HashMap<u64, mpsc::SyncSender<Result<Value, String>>>>;

/// Until when an agent's doings are looked at, and whether an address may be opened.
type Guard = (
    Instant,
    Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>,
);

/// LinXTerm's side of the line. Asking waits for Chrome's answer, so it is done away from the window.
pub struct Line {
    out: Mutex<Box<dyn Write + Send>>,
    next: AtomicU64,
    waiting: Waiting,
    pages: Mutex<Vec<Page>>,
    ended: AtomicBool,
    guard: Mutex<Option<Guard>>,
    refused: Mutex<Option<String>>,
}

impl Line {
    pub fn open(
        from: Box<dyn Read + Send>,
        to: Box<dyn Write + Send>,
    ) -> Result<Arc<Line>, String> {
        let line = Arc::new(Line {
            out: Mutex::new(to),
            next: AtomicU64::new(1),
            waiting: Mutex::default(),
            pages: Mutex::default(),
            ended: AtomicBool::new(false),
            guard: Mutex::default(),
            refused: Mutex::default(),
        });
        let reader = line.clone();
        std::thread::Builder::new()
            .name("linxterm-chrome".into())
            .spawn(move || reader.listen(from))
            .map_err(|e| e.to_string())?;
        // Titles and addresses are told of only when asked for.
        line.tell(None, "Target.setDiscoverTargets", json!({"discover":true}))?;
        // Each tab is followed as it opens, without stopping it.
        line.tell(
            None,
            "Target.setAutoAttach",
            json!({"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true}),
        )?;
        Ok(line)
    }
    fn listen(&self, mut from: Box<dyn Read + Send>) {
        let (mut held, mut part) = (Vec::<u8>::new(), vec![0u8; 1 << 16]);
        while let Ok(size) = from.read(&mut part) {
            if size == 0 || held.len() + size > MOST_MESSAGE {
                break;
            }
            let mut looked = held.len();
            held.extend_from_slice(&part[..size]);
            let mut done = 0;
            while let Some(at) = held[looked..].iter().position(|b| *b == 0) {
                let end = looked + at;
                if let Ok(message) = serde_json::from_slice(&held[done..end]) {
                    self.heard(message);
                }
                done = end + 1;
                looked = done;
            }
            held.drain(..done);
        }
        self.ended.store(true, Ordering::SeqCst);
        self.waiting.lock().unwrap().clear();
    }
    fn heard(&self, message: Value) {
        if let Some(id) = message["id"].as_u64() {
            if let Some(answer) = self.waiting.lock().unwrap().remove(&id) {
                let _ = answer.send(match message["error"]["message"].as_str() {
                    Some(error) => Err(error.chars().take(300).collect()),
                    None => Ok(message["result"].clone()),
                });
            }
            return;
        }
        let about = &message["params"];
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        let mut pages = self.pages.lock().unwrap();
        match message["method"].as_str().unwrap_or("") {
            "Target.attachedToTarget" if about["targetInfo"]["type"] == "page" => {
                let info = &about["targetInfo"];
                let session = text(&about["sessionId"]);
                pages.push(Page {
                    target: text(&info["targetId"]),
                    session: session.clone(),
                    url: text(&info["url"]),
                    title: text(&info["title"]),
                    loads: 1,
                    ..Page::default()
                });
                drop(pages);
                let _ = self.tell(Some(&session), "Page.enable", json!({}));
                // A page about to be opened is told of first, for what an agent may not open.
                let _ = self.tell(
                    Some(&session),
                    "Fetch.enable",
                    json!({"patterns":[{"urlPattern":"*","resourceType":"Document","requestStage":"Request"}]}),
                );
            }
            "Fetch.requestPaused" => {
                // The page itself, and not what it holds from other sites: its frame has the tab's number.
                let session = text(&message["sessionId"]);
                let whole = pages
                    .iter()
                    .any(|p| p.session == session && about["frameId"] == *p.target);
                drop(pages);
                let to = text(&about["request"]["url"]);
                let guard = self.guard.lock().unwrap().clone();
                let refusal = guard
                    .filter(|(until, _)| whole && Instant::now() < *until)
                    .and_then(|(_, allowed)| allowed(&to).err());
                let id = &about["requestId"];
                let _ = match refusal {
                    Some(why) => {
                        *self.refused.lock().unwrap() = Some(why);
                        self.tell(
                            Some(&session),
                            // An answer without a page: the one open stays.
                            "Fetch.fulfillRequest",
                            json!({"requestId":id,"responseCode":204}),
                        )
                    }
                    None => self.tell(
                        Some(&session),
                        "Fetch.continueRequest",
                        json!({"requestId":id}),
                    ),
                };
            }
            "Target.detachedFromTarget" => {
                let session = text(&about["sessionId"]);
                pages.retain(|p| p.session != session);
            }
            "Target.targetInfoChanged" => {
                let info = &about["targetInfo"];
                if let Some(page) = pages.iter_mut().find(|p| info["targetId"] == *p.target) {
                    page.title = text(&info["title"]);
                    page.url = text(&info["url"]);
                }
            }
            method => {
                let session = message["sessionId"].as_str().unwrap_or("");
                let Some(page) = pages.iter_mut().find(|p| p.session == session) else {
                    return;
                };
                let whole = about["frame"]["parentId"].is_null();
                match method {
                    "Page.frameNavigated" if whole => {
                        page.loads += 1;
                        page.url = text(&about["frame"]["url"]);
                    }
                    "Page.frameStartedLoading" => page.loading = true,
                    "Page.loadEventFired" | "Page.frameStoppedLoading" => page.loading = false,
                    "Page.javascriptDialogOpening" => page.dialog = Some(text(&about["message"])),
                    "Page.javascriptDialogClosed" => page.dialog = None,
                    _ => {}
                }
            }
        }
    }
    fn tell(&self, session: Option<&str>, method: &str, params: Value) -> Result<u64, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        self.send(id, session, method, params)?;
        Ok(id)
    }
    fn send(
        &self,
        id: u64,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<(), String> {
        let mut message = json!({"id":id,"method":method,"params":params});
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        let mut out = self.out.lock().unwrap();
        out.write_all(&bytes)
            .and_then(|()| out.flush())
            .map_err(|_| "Chrome has closed.".to_string())
    }
    /// Looks at where pages go from now on, for an agent's doings.
    pub fn guard(&self, guard: Option<Guard>) {
        *self.refused.lock().unwrap() = None;
        *self.guard.lock().unwrap() = guard;
    }
    /// Why a page was not opened since the guard was set, if one was not.
    pub fn refused(&self) -> Option<String> {
        self.refused.lock().unwrap().take()
    }
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }
    fn ask_within(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, String> {
        let (answer, heard) = mpsc::sync_channel(1);
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        self.waiting.lock().unwrap().insert(id, answer);
        if self.ended() {
            self.waiting.lock().unwrap().remove(&id);
            return Err("Chrome has closed.".into());
        }
        let result = self.send(id, session, method, params).and_then(|()| {
            let end = Instant::now() + wait;
            loop {
                let left = end.saturating_duration_since(Instant::now());
                match heard.recv_timeout(left.min(Duration::from_millis(100))) {
                    Ok(answer) => return answer,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("Chrome has closed.".into())
                    }
                    // Input that makes the page ask something is answered only once a person has.
                    Err(_) if method.starts_with("Input.") && self.asks(session) => {
                        return Ok(Value::Null)
                    }
                    Err(_) if left.is_zero() => {
                        return Err("Chrome did not answer. The page may be busy: try again.".into())
                    }
                    Err(_) => {}
                }
            }
        });
        self.waiting.lock().unwrap().remove(&id);
        result
    }
    fn asks(&self, session: Option<&str>) -> bool {
        self.pages
            .lock()
            .unwrap()
            .iter()
            .any(|p| Some(p.session.as_str()) == session && p.dialog.is_some())
    }
    /// Asks Chrome itself.
    pub fn ask(&self, method: &str, params: Value) -> Result<Value, String> {
        self.ask_within(None, method, params, USUAL_WAIT)
    }
    pub fn ask_page(&self, page: &Page, method: &str, params: Value) -> Result<Value, String> {
        self.ask_within(Some(&page.session), method, params, USUAL_WAIT)
    }
    pub fn pages(&self) -> Vec<Page> {
        self.pages.lock().unwrap().clone()
    }
    pub fn page(&self, target: &str) -> Option<Page> {
        self.pages().into_iter().find(|p| p.target == target)
    }
    /// Chrome's windows by its own numbers, each with its tabs in the order they opened.
    pub fn windows(&self) -> BTreeMap<i64, Vec<Page>> {
        let mut windows = BTreeMap::<i64, Vec<Page>>::new();
        for page in self.pages() {
            let found = self.ask(
                "Browser.getWindowForTarget",
                json!({"targetId":page.target}),
            );
            if let Some(id) = found.ok().and_then(|w| w["windowId"].as_i64()) {
                windows.entry(id).or_default().push(page);
            }
        }
        windows
    }
    /// Whether Chrome draws this page.
    pub fn drawn(&self, page: &Page) -> bool {
        self.run(page, "document.visibilityState")
            .is_ok_and(|v| v == "visible")
    }
    /// The tab in front among these: the one Chrome draws.
    pub fn showing(&self, pages: &[Page]) -> Option<Page> {
        pages
            .iter()
            .find(|p| p.dialog.is_some())
            .or_else(|| pages.iter().find(|p| self.drawn(p)))
            .or(pages.last())
            .cloned()
    }
    /// Runs LinXTerm's script on a page in a world of its own, which the page can neither see nor
    /// change, and returns its value.
    pub fn run(&self, page: &Page, script: &str) -> Result<Value, String> {
        if let Some(asks) = self.page(&page.target).and_then(|p| p.dialog) {
            return Err(format!(
                "The page shows a message that a person has to answer in the window first: \"{}\"",
                crate::browser::page_words(&asks, 200)
            ));
        }
        let tree = self.ask_page(page, "Page.getFrameTree", json!({}))?;
        let world = self.ask_page(
            page,
            "Page.createIsolatedWorld",
            json!({"frameId":tree["frameTree"]["frame"]["id"],"worldName":"LinXTerm"}),
        )?;
        let answer = self.ask_page(
            page,
            "Runtime.evaluate",
            json!({"expression":script,"contextId":world["executionContextId"],"returnByValue":true,"awaitPromise":true,"timeout":8000}),
        )?;
        if answer.get("exceptionDetails").is_some() {
            return Err("The page did not answer. It may be busy: try again.".into());
        }
        Ok(answer["result"]["value"].clone())
    }
    /// Runs something in the page's own world, as if a person had just clicked there: for opening a page.
    pub fn run_as_person(&self, page: &Page, script: &str) -> Result<(), String> {
        self.ask_page(
            page,
            "Runtime.evaluate",
            json!({"expression":script,"userGesture":true}),
        )
        .map(drop)
    }
    /// The page's title now. Chrome tells of a new one late, so it is asked; a page too busy to say keeps
    /// the last one known.
    pub fn title(&self, page: &Page) -> String {
        match self.run(page, "document.title") {
            Ok(Value::String(title)) if !title.is_empty() => title,
            _ => page.title.clone(),
        }
    }
    /// What a picture of the page shows now; input aimed at the picture is refused once it changed.
    pub fn view(&self, page: &Page) -> Result<PageView, String> {
        let seen = self.run(page, "({width:innerWidth,height:innerHeight,x:Math.round(scrollX),y:Math.round(scrollY),url:location.href})")?;
        let loads = self.page(&page.target).ok_or("The page has gone.")?.loads;
        Ok(PageView {
            url: seen["url"].as_str().unwrap_or("").into(),
            width: seen["width"].as_u64().unwrap_or(0) as u32,
            height: seen["height"].as_u64().unwrap_or(0) as u32,
            scroll_x: seen["x"].as_i64().unwrap_or(0),
            scroll_y: seen["y"].as_i64().unwrap_or(0),
            loads,
        })
    }
    /// A PNG, in base64, of a part of what the page shows, `scale` times its size.
    pub fn picture(&self, page: &Page, part: [f64; 4], scale: f64) -> Result<String, String> {
        // The part is counted from the page's top, so it moves with what is scrolled to.
        let view = self.view(page)?;
        let shot = self.ask_page(
            page,
            "Page.captureScreenshot",
            json!({"format":"png","captureBeyondViewport":false,
                "clip":{"x":part[0] + view.scroll_x as f64,"y":part[1] + view.scroll_y as f64,"width":part[2],"height":part[3],"scale":scale}}),
        )?;
        match shot["data"].as_str() {
            Some(data) if !data.is_empty() => Ok(data.into()),
            _ => Err("Chrome gave no picture of the page.".into()),
        }
    }
    fn mouse(&self, page: &Page, kind: &str, at: (f64, f64), more: Value) -> Result<(), String> {
        let mut event = json!({"type":kind,"x":at.0,"y":at.1});
        for (name, value) in more.as_object().into_iter().flatten() {
            event[name] = value.clone();
        }
        self.ask_page(page, "Input.dispatchMouseEvent", event)
            .map(drop)
    }
    pub fn point(&self, page: &Page, at: (f64, f64)) -> Result<(), String> {
        self.mouse(page, "mouseMoved", at, json!({}))
    }
    pub fn click(&self, page: &Page, at: (f64, f64), times: u32) -> Result<(), String> {
        self.point(page, at)?;
        for count in 1..=times {
            let held = json!({"button":"left","clickCount":count});
            self.mouse(page, "mousePressed", at, held.clone())?;
            self.mouse(page, "mouseReleased", at, held)?;
        }
        Ok(())
    }
    /// Ticks are positive up, as on a wheel.
    pub fn scroll(&self, page: &Page, at: (f64, f64), ticks: i64) -> Result<(), String> {
        self.mouse(
            page,
            "mouseWheel",
            at,
            json!({"deltaX":0,"deltaY":-120 * ticks}),
        )
    }
    pub fn write(&self, page: &Page, text: &str) -> Result<(), String> {
        self.ask_page(page, "Input.insertText", json!({"text":text}))
            .map(drop)
    }
    pub fn key(&self, page: &Page, name: &str) -> Result<(), String> {
        let pressed = key_event(name).ok_or("That key cannot be pressed here.")?;
        for kind in ["keyDown", "keyUp"] {
            let mut event = pressed.clone();
            event["type"] = json!(kind);
            if kind == "keyUp" {
                for only in ["text", "commands"] {
                    event.as_object_mut().unwrap().remove(only);
                }
            }
            self.ask_page(page, "Input.dispatchKeyEvent", event)?;
        }
        Ok(())
    }
    /// Ends Chrome with all its windows, so that they come back together.
    pub fn end(&self) {
        let _ = self.ask_within(None, "Browser.close", json!({}), Duration::from_secs(5));
    }
    /// Waits for what a click or an address began: a moment for it to start, then until it is loaded.
    pub fn settle(&self, target: &str, most: Duration) {
        let end = Instant::now() + most;
        std::thread::sleep(Duration::from_millis(150));
        while Instant::now() < end && self.page(target).is_some_and(|p| p.loading) {
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

/// A key by the name agents use for it, as Chrome takes it.
fn key_event(name: &str) -> Option<Value> {
    let key = |key: &str, code: &str, number: u32| json!({"key":key,"code":code,"windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number});
    let with = |mut event: Value, name: &str, value: Value| {
        event[name] = value;
        event
    };
    Some(match name {
        "Return" => with(key("Enter", "Enter", 13), "text", json!("\r")),
        "Tab" => key("Tab", "Tab", 9),
        "Shift+Tab" => with(key("Tab", "Tab", 9), "modifiers", json!(8)),
        "Escape" => key("Escape", "Escape", 27),
        "Backspace" => key("Backspace", "Backspace", 8),
        "Delete" => key("Delete", "Delete", 46),
        "Up" => key("ArrowUp", "ArrowUp", 38),
        "Down" => key("ArrowDown", "ArrowDown", 40),
        "Left" => key("ArrowLeft", "ArrowLeft", 37),
        "Right" => key("ArrowRight", "ArrowRight", 39),
        "Home" => key("Home", "Home", 36),
        "End" => key("End", "End", 35),
        "PageUp" => key("PageUp", "PageUp", 33),
        "PageDown" => key("PageDown", "PageDown", 34),
        "Space" => with(key(" ", "Space", 32), "text", json!(" ")),
        "Ctrl+A" => with(
            with(key("a", "KeyA", 65), "modifiers", json!(2)),
            "commands",
            json!(["selectAll"]),
        ),
        _ => return None,
    })
}

/// A Chrome that LinXTerm started.
pub struct Running {
    pub pid: u32,
    pub line: Option<Arc<Line>>,
    process: Process,
}

enum Process {
    // Chrome on Windows is always started by CreateProcessW, as a held process.
    #[cfg_attr(windows, allow(dead_code))]
    Plain(std::process::Child),
    #[cfg(windows)]
    Held(std::os::windows::io::OwnedHandle),
}

impl Running {
    pub fn alive(&mut self) -> bool {
        match &mut self.process {
            Process::Plain(child) => matches!(child.try_wait(), Ok(None)),
            #[cfg(windows)]
            Process::Held(handle) => {
                use std::os::windows::io::AsRawHandle;
                // SAFETY: the handle is owned and open for as long as `self` is.
                unsafe {
                    windows_sys::Win32::System::Threading::WaitForSingleObject(
                        handle.as_raw_handle() as _,
                        0,
                    ) == windows_sys::Win32::Foundation::WAIT_TIMEOUT
                }
            }
        }
    }
    /// For a Chrome that does not end when told to. Its pages still come back, as after a crash.
    pub fn kill(&mut self) {
        match &mut self.process {
            Process::Plain(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(windows)]
            Process::Held(handle) => {
                use std::os::windows::io::AsRawHandle;
                // SAFETY: as above; the process is one LinXTerm started.
                unsafe {
                    windows_sys::Win32::System::Threading::TerminateProcess(
                        handle.as_raw_handle() as _,
                        1,
                    );
                }
            }
        }
    }
    /// Asks a Chrome without a line to end with all its windows (on Windows, one of them is told).
    #[cfg(unix)]
    pub fn ask_to_end(&self) {
        // SAFETY: the process is LinXTerm's own child and has not been waited for.
        unsafe {
            libc::kill(self.pid as libc::pid_t, libc::SIGTERM);
        }
    }
}

/// The X server a browser is started on, on Linux.
#[derive(Clone, Copy)]
pub struct OnScreen<'a> {
    pub number: u32,
    pub authority: &'a Path,
    /// Firefox: Ubuntu's is a snap, and a snap starts only with the desktop's bus. Its settings keep its
    /// questions about files on this screen.
    pub bus: bool,
}

/// Starts Chrome, with the line when asked, or Firefox.
pub fn start(
    program: &Path,
    arguments: &[String],
    display: Option<OnScreen>,
    with_line: bool,
) -> Result<Running, String> {
    if with_line {
        return start_with_line(program, arguments, display);
    }
    start_plain(program, arguments, display)
}

// On Windows its window starts minimized and behind, so it never shows outside its tab.
#[cfg(windows)]
fn start_plain(
    program: &Path,
    arguments: &[String],
    _display: Option<OnScreen>,
) -> Result<Running, String> {
    let (pid, process) = create_minimized(program, arguments, &[])?;
    Ok(Running {
        pid,
        line: None,
        process: Process::Held(process),
    })
}

#[cfg(not(windows))]
fn start_plain(
    program: &Path,
    arguments: &[String],
    display: Option<OnScreen>,
) -> Result<Running, String> {
    let child = plain_command(program, arguments, display)
        .spawn()
        .map_err(|e| format!("The browser could not be started: {e}"))?;
    Ok(Running {
        pid: child.id(),
        line: None,
        process: Process::Plain(child),
    })
}

/// Hands an address to the Chrome already running on the profile. The program started for it ends by
/// itself. On Windows, Chrome opens the new window as that program was asked to: minimized and behind.
#[cfg(windows)]
pub fn hand_over(
    program: &Path,
    arguments: &[String],
    _display: Option<OnScreen>,
) -> Result<(), String> {
    create_minimized(program, arguments, &[]).map(|_| ())
}

/// Hands an address to the Chrome already running on the profile. The program started for it ends by
/// itself.
#[cfg(not(windows))]
pub fn hand_over(
    program: &Path,
    arguments: &[String],
    display: Option<OnScreen>,
) -> Result<(), String> {
    let mut child = plain_command(program, arguments, display)
        .spawn()
        .map_err(|e| format!("The browser could not be started: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(not(windows))]
fn plain_command(
    program: &Path,
    arguments: &[String],
    display: Option<OnScreen>,
) -> std::process::Command {
    use std::process::Stdio;
    let mut command = std::process::Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(screen) = display {
        command
            .env("DISPLAY", format!(":{}", screen.number))
            .env("XAUTHORITY", screen.authority)
            .env_remove("WAYLAND_DISPLAY")
            .env("GDK_BACKEND", "x11")
            // A snap finds a Wayland desktop by itself, and would open there.
            .env("DISABLE_WAYLAND", "1")
            .env("MOZ_ENABLE_WAYLAND", "0");
        if !screen.bus {
            // Its questions about files stay on this screen, and so in the tab: through the desktop's bus, or
            // as a program of KDE's, they would open as windows elsewhere.
            command.env("DBUS_SESSION_BUS_ADDRESS", "disabled:");
        }
        for name in [
            "XDG_CURRENT_DESKTOP",
            "DESKTOP_SESSION",
            "KDE_FULL_SESSION",
            "KDE_SESSION_VERSION",
        ] {
            command.env_remove(name);
        }
    }
    command
}

#[cfg(unix)]
fn start_with_line(
    program: &Path,
    arguments: &[String],
    display: Option<OnScreen>,
) -> Result<Running, String> {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    let failed = |e: std::io::Error| format!("The browser could not be started: {e}");
    let (its_in, our_out) = std::io::pipe().map_err(failed)?;
    let (our_in, its_out) = std::io::pipe().map_err(failed)?;
    let (from, to) = (its_in.as_raw_fd(), its_out.as_raw_fd());
    let mut command = plain_command(program, arguments, display);
    // SAFETY: only calls that are safe between fork and exec. Chrome reads from descriptor 3 and writes
    // to 4; both are copied out of the way first, as either may be one of the two.
    unsafe {
        command.pre_exec(move || {
            let first = libc::fcntl(from, libc::F_DUPFD, 10);
            let second = libc::fcntl(to, libc::F_DUPFD, 10);
            if first < 0 || second < 0 || libc::dup2(first, 3) < 0 || libc::dup2(second, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::close(first);
            libc::close(second);
            Ok(())
        });
    }
    let child = command.spawn().map_err(failed)?;
    drop((its_in, its_out));
    Ok(Running {
        pid: child.id(),
        line: Some(Line::open(Box::new(our_in), Box::new(our_out))?),
        process: Process::Plain(child),
    })
}

#[cfg(windows)]
fn start_with_line(
    program: &Path,
    arguments: &[String],
    _display: Option<OnScreen>,
) -> Result<Running, String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    let failed = |e: std::io::Error| format!("The browser could not be started: {e}");
    let (its_in, our_out) = std::io::pipe().map_err(failed)?;
    let (our_in, its_out) = std::io::pipe().map_err(failed)?;
    let handles: [HANDLE; 2] = [its_in.as_raw_handle() as _, its_out.as_raw_handle() as _];
    let (pid, process) = create_minimized(program, arguments, &handles)?;
    drop((its_in, its_out));
    Ok(Running {
        pid,
        line: Some(Line::open(Box::new(our_in), Box::new(our_out))?),
        process: Process::Held(process),
    })
}

/// Starts Chrome on Windows with its window minimized and not in front, passing on only the given
/// handles, which become its line when there are two.
#[cfg(windows)]
fn create_minimized(
    program: &Path,
    arguments: &[String],
    handles: &[windows_sys::Win32::Foundation::HANDLE],
) -> Result<(u32, std::os::windows::io::OwnedHandle), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{CloseHandle, SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        UpdateProcThreadAttribute, EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESHOWWINDOW, STARTUPINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;
    let failed = |e: std::io::Error| format!("The browser could not be started: {e}");
    let mut line = quoted(&program.to_string_lossy());
    for argument in arguments {
        // Before the address, which ends the options.
        if argument == "--remote-debugging-pipe" && handles.len() == 2 {
            line.push_str(&format!(
                " --remote-debugging-io-pipes={},{}",
                handles[0] as usize, handles[1] as usize
            ));
        }
        line.push(' ');
        line.push_str(&quoted(argument));
    }
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let name: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the handles are open until the process has started and only they are passed on; the
    // attribute list is sized by Windows, initialized before use and deleted after.
    unsafe {
        for &handle in handles {
            if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(failed(std::io::Error::last_os_error()));
            }
        }
        let mut start: STARTUPINFOEXW = std::mem::zeroed();
        start.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        start.StartupInfo.dwFlags = STARTF_USESHOWWINDOW;
        start.StartupInfo.wShowWindow = SW_SHOWMINNOACTIVE as u16;
        let mut room = Vec::<usize>::new();
        if !handles.is_empty() {
            let mut size = 0;
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
            room = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
            let list = room.as_mut_ptr().cast();
            if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0
                || UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    handles.as_ptr().cast(),
                    std::mem::size_of_val(handles),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                ) == 0
            {
                return Err(failed(std::io::Error::last_os_error()));
            }
            start.lpAttributeList = list;
        }
        let mut made: PROCESS_INFORMATION = std::mem::zeroed();
        let started = CreateProcessW(
            name.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            i32::from(!handles.is_empty()),
            EXTENDED_STARTUPINFO_PRESENT,
            std::ptr::null(),
            std::ptr::null(),
            &start.StartupInfo,
            &mut made,
        );
        let error = std::io::Error::last_os_error();
        if !handles.is_empty() {
            DeleteProcThreadAttributeList(start.lpAttributeList);
        }
        drop(room);
        if started == 0 {
            return Err(failed(error));
        }
        CloseHandle(made.hThread);
        Ok((
            made.dwProcessId,
            OwnedHandle::from_raw_handle(made.hProcess as _),
        ))
    }
}

/// One argument of a Windows command line, as programs read it back.
#[cfg(windows)]
fn quoted(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.into();
    }
    let (mut made, mut slashes) = (String::from("\""), 0);
    for c in argument.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        let repeat = if c == '"' { slashes * 2 + 1 } else { slashes };
        made.extend(std::iter::repeat_n('\\', repeat));
        slashes = 0;
        made.push(c);
    }
    made.extend(std::iter::repeat_n('\\', slashes * 2));
    made.push('"');
    made
}
