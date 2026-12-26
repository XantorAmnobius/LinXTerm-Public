//! Browser sessions: which addresses a tab may open, and downloads held in a private folder until
//! they have reached the place a person sent them. The page itself belongs to the desktop's engine.
use crate::agent_picture::{Region, Shot};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

const MOST_ADDRESS: usize = 2048;
const MOST_NAME: usize = 200;
const MOST_DOWNLOADS: usize = 64;
/// A staging folder this old was left by a run that ended without cleaning up.
pub const STALE_STAGING: Duration = Duration::from_secs(24 * 3600);

/// How long a screenshot can be acted on. It is as long as a held approval lasts, because a person
/// may take that long to answer.
pub const FRAME_LIFETIME: Duration = Duration::from_secs(180);
const MOST_FRAMES: usize = 16;
const MOVED: &str = "The page changed or moved since that screenshot. Take another.";
const MOST_TYPED: usize = 1024;
/// The keys an agent can press. Pasting is left out on purpose: it would hand this computer's
/// clipboard to the page.
const PAGE_KEYS: [&str; 16] = [
    "Return",
    "Tab",
    "Shift+Tab",
    "Escape",
    "Backspace",
    "Delete",
    "Up",
    "Down",
    "Left",
    "Right",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Space",
    "Ctrl+A",
];

/// A browser engine that LinXTerm carries itself is its responsibility: past this it says so.
pub const ENGINE_WARN_AFTER_DAYS: u64 = 120;

/// Before Qt 6.8 the Chromium inside is years behind.
pub fn engine_is_old(qt: &str) -> bool {
    let mut parts = qt.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) < (6, 8)
}

/// What a browser tab should say about its engine. `bundled` means LinXTerm brought it, so its age
/// is the age of this build; an engine from the system's packages is updated by the system.
pub fn engine_warning(qt: &str, bundled: bool, build_day: u64, today: u64) -> Option<String> {
    if engine_is_old(qt) {
        return Some(
            "This system's browser engine is an old Chromium without current security fixes. \
             Use it only for sites you trust, or install the LinXTerm build with a current engine."
                .into(),
        );
    }
    let age = today.saturating_sub(build_day);
    (bundled && age > ENGINE_WARN_AFTER_DAYS).then(|| {
        format!("This browser engine is {age} days old and may be missing security fixes. Install a newer LinXTerm.")
    })
}

pub fn check_key(name: &str) -> Result<(), String> {
    if PAGE_KEYS.contains(&name) {
        Ok(())
    } else {
        Err(format!(
            "Choose one of these keys: {}.",
            PAGE_KEYS.join(", ")
        ))
    }
}

/// Typing never holds a line ending or other control character: Return is a key, pressed on purpose.
pub fn check_typed(text: &str) -> Result<usize, String> {
    let count = text.chars().count();
    if count == 0 || count > MOST_TYPED {
        return Err(format!("Type between 1 and {MOST_TYPED} characters."));
    }
    if text.chars().any(char::is_control) {
        return Err("Typed text cannot hold control characters. Press Return as a key.".into());
    }
    Ok(count)
}

/// What a session in LinXTerm's own browser tells sites it is, when not itself: for sites that
/// refuse a browser built into another application, as Google's sign-in does. A person chooses it
/// for a session; such a session keeps its sign-ins apart from the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Identity {
    Chrome,
    Firefox,
}

impl Identity {
    pub fn key(self) -> &'static str {
        match self {
            Identity::Chrome => "chrome",
            Identity::Firefox => "firefox",
        }
    }
    /// From the session dialog: empty is LinXTerm's own.
    pub fn from_key(key: &str) -> Result<Option<Identity>, String> {
        match key {
            "" => Ok(None),
            "chrome" => Ok(Some(Identity::Chrome)),
            "firefox" => Ok(Some(Identity::Firefox)),
            _ => Err(
                "Choose LinXTerm's own browser, Chrome or Firefox for what sites are told.".into(),
            ),
        }
    }
}

/// What a screenshot showed. Input aimed at it is refused once any of this has changed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageView {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub scroll_x: i64,
    pub scroll_y: i64,
    pub loads: u64,
}

/// Something on a page that can be clicked or typed into, as the page's script found it. All of it
/// is what the site wrote, so it is cut to size here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageControl {
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub state: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// In the part showing now, and not under something else.
    #[serde(default)]
    pub seen: bool,
}

pub const MOST_CONTROLS: usize = 300;

/// Whether an agent's text may go to a page, from where its script (`typing` in browser_controls.js)
/// says the focus is. Anything it does not say is refused.
pub fn may_type(focus: Option<&str>) -> Result<(), &'static str> {
    match focus {
        Some("") => Ok(()),
        Some("password") => {
            Err("Refused: this is a password field, which a person has to fill in.")
        }
        Some("frame") => Err("Refused: the focus is in a part of the page from another site, where LinXTerm cannot see whether it is a password field. A person has to type there."),
        _ => Err("The page did not answer, so nothing was typed. It may be busy: try again."),
    }
}

/// Text from a page, on one line and no longer than `most` characters.
pub fn page_words(text: &str, most: usize) -> String {
    let mut words = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        if word.is_empty() {
            continue;
        }
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(word);
        if words.chars().count() > most {
            return words
                .chars()
                .take(most.saturating_sub(1))
                .collect::<String>()
                + "…";
        }
    }
    words
}

impl PageControl {
    /// "button "Save"", for the list, the question a person is asked and what a click hit.
    pub fn label(&self) -> String {
        let name = page_words(&self.name, 80);
        let kind = page_words(&self.kind, 30);
        if name.is_empty() {
            format!("{kind} without a name")
        } else {
            format!("{kind} \"{name}\"")
        }
    }
    /// For the agent, with its place in the picture's pixels.
    pub fn told(&self, n: usize, shot: &Shot) -> Value {
        let mut value = json!({"n":n,"kind":page_words(&self.kind, 30),"name":page_words(&self.name, 100),
            "at":shot.place(self.x, self.y, self.width, self.height)});
        let state: Vec<_> = self
            .state
            .iter()
            .take(8)
            .map(|s| page_words(s, 80))
            .collect();
        if !state.is_empty() {
            value["state"] = json!(state.join(", "));
        }
        value
    }
}

/// What was numbered when a picture was taken: the page's script knows the elements by `reading`.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub id: String,
    pub controls: Vec<PageControl>,
}

struct PageFrame {
    id: String,
    tab: String,
    view: PageView,
    shot: Shot,
    reading: Reading,
    taken: Instant,
}

/// The screenshots agents may still act on.
#[derive(Default)]
pub struct PageFrames {
    next: u64,
    frames: Vec<PageFrame>,
}

impl PageFrames {
    pub fn issue(
        &mut self,
        tab: &str,
        view: PageView,
        shot: Shot,
        reading: Reading,
        now: Instant,
    ) -> String {
        self.next += 1;
        let id = format!("page-{}", self.next);
        if self.frames.len() == MOST_FRAMES {
            self.frames.remove(0);
        }
        self.frames.push(PageFrame {
            id: id.clone(),
            tab: tab.to_string(),
            view,
            shot,
            reading,
            taken: now,
        });
        id
    }

    fn fresh(&self, id: &str, tab: &str, now: Instant) -> Result<&PageFrame, String> {
        let frame = self
            .frames
            .iter()
            .find(|f| f.id == id)
            .ok_or("Take a screenshot first: that frame_id is unknown or too old.")?;
        if frame.tab != tab {
            return Err("That frame_id belongs to another tab.".into());
        }
        if now.saturating_duration_since(frame.taken) >= FRAME_LIFETIME {
            return Err("That screenshot is too old. Take another.".into());
        }
        Ok(frame)
    }

    /// The part of a screenshot to enlarge, on the page.
    pub fn part(
        &self,
        id: &str,
        tab: &str,
        view: &PageView,
        part: [u32; 4],
        now: Instant,
    ) -> Result<Region, String> {
        let frame = self.fresh(id, tab, now)?;
        if &frame.view != view {
            return Err(MOVED.into());
        }
        let [x, y, width, height] = part;
        frame.shot.part(x, y, width, height)
    }

    /// A numbered control, while the page it was read from is still open. Scrolling does not matter:
    /// the page's script finds the control itself, where it is now.
    pub fn control(
        &self,
        id: &str,
        tab: &str,
        n: usize,
        now: Instant,
    ) -> Result<(&PageView, &str, &PageControl), String> {
        let frame = self.fresh(id, tab, now)?;
        if frame.reading.controls.is_empty() {
            return Err("Nothing is numbered in that picture. Use read_controls, or a screenshot with overlay marks.".into());
        }
        let control = n
            .checked_sub(1)
            .and_then(|at| frame.reading.controls.get(at))
            .ok_or_else(|| {
                format!(
                    "Choose a control from 1 to {}.",
                    frame.reading.controls.len()
                )
            })?;
        Ok((&frame.view, &frame.reading.id, control))
    }

    /// Whether a screenshot is still what the tab shows, and where a point in it is on the page.
    /// Without a point, for keys and text, the same page is enough, wherever it is scrolled to.
    pub fn locate(
        &self,
        id: &str,
        tab: &str,
        view: &PageView,
        point: Option<(u32, u32)>,
        now: Instant,
    ) -> Result<(f64, f64), String> {
        let frame = self.fresh(id, tab, now)?;
        let Some((x, y)) = point else {
            if (&frame.view.url, frame.view.loads) != (&view.url, view.loads) {
                return Err(MOVED.into());
            }
            return Ok((0.0, 0.0));
        };
        if &frame.view != view {
            return Err(MOVED.into());
        }
        frame
            .shot
            .locate(x, y)
            .ok_or_else(|| "Those coordinates are outside the screenshot.".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAddress {
    pub url: String,
    pub host: String,
    pub port: u16,
}

/// What a person typed, as an address a tab may open. A missing scheme means `https`. Only `http`
/// and `https` are allowed, and an address cannot carry a sign-in, as sessions never hold passwords.
pub fn parse_address(text: &str) -> Result<WebAddress, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Enter a web address.".into());
    }
    if text.chars().count() > MOST_ADDRESS {
        return Err(format!(
            "A web address can be up to {MOST_ADDRESS} characters."
        ));
    }
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("A web address cannot hold spaces or control characters.".into());
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".to_string(), text),
    };
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return Err("Only http and https addresses can be opened.".into()),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.contains('@') {
        return Err("Sign in on the page: a saved address cannot hold a user or password.".into());
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, after) = bracketed
            .split_once(']')
            .ok_or("Check the address: its IPv6 part is not closed.")?;
        (host, after.strip_prefix(':'))
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    if !valid {
        return Err("Check the address: it has no valid host name.".into());
    }
    let port = match port {
        None => default_port,
        Some(port) => port
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("Check the address: its port must be from 1 to 65535.")?,
    };
    Ok(WebAddress {
        url: format!("{scheme}://{authority}{path}"),
        host: host.to_string(),
        port,
    })
}

/// A name a web server suggested, as one harmless file name on any system. It never climbs out
/// of a folder, and never becomes a hidden file, such as a shell's startup file.
pub fn safe_file_name(name: &str) -> String {
    let leaf = name.replace('\\', "/");
    let leaf = leaf.rsplit('/').next().unwrap_or("");
    let cleaned: String = leaf
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    let cleaned = cleaned
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' ']);
    let mut result = if cleaned.is_empty() {
        "download".to_string()
    } else {
        cleaned.to_string()
    };
    if result.chars().count() > MOST_NAME {
        let extension: String = match result.rsplit_once('.') {
            Some((_, extension)) if extension.chars().count() <= 16 => format!(".{extension}"),
            _ => String::new(),
        };
        let keep = MOST_NAME - extension.chars().count();
        result = result.chars().take(keep).collect::<String>() + &extension;
    }
    let stem = result.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        result.insert(0, '_');
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Held until someone says where it goes.
    Choosing,
    /// Coming from the web into the private folder.
    Fetching,
    /// Moving from the private folder to where it was sent.
    Sending,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Place {
    Undecided,
    Here {
        folder: String,
    },
    Remote {
        tab: String,
        label: String,
        folder: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Download {
    pub id: u64,
    pub name: String,
    pub source: String,
    pub stage: Stage,
    pub place: Place,
    pub received: u64,
    pub total: Option<u64>,
    pub message: String,
    pub fetched: bool,
    #[serde(skip)]
    pub staged: PathBuf,
    /// The transfer queue's item, once it has one.
    #[serde(skip)]
    pub queue_item: u64,
}

impl Download {
    fn folder(&self) -> Option<&Path> {
        self.staged.parent()
    }
    fn remove_staged(&self) {
        if let Some(folder) = self.folder() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
    fn finished(&self) -> bool {
        matches!(self.stage, Stage::Done | Stage::Cancelled)
    }
}

/// A file due to be sent to a connected system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueUpload {
    pub id: u64,
    pub tab: String,
    pub folder: String,
    pub local: PathBuf,
}

type Moved = (u64, Result<PathBuf, String>);

pub struct Downloads {
    items: Vec<Download>,
    next: u64,
    moved: (mpsc::Sender<Moved>, mpsc::Receiver<Moved>),
}

impl Default for Downloads {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next: 1,
            moved: mpsc::channel(),
        }
    }
}

/// Makes a folder that only this user can read.
fn private_folder(path: &Path, parents: bool) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(parents);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(path)
        .map_err(|e| format!("Cannot make a folder to hold the download: {e}"))
}

fn numbered(name: &str, number: u32) -> String {
    if number == 0 {
        return name.to_string();
    }
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} ({number}).{extension}"),
        _ => format!("{name} ({number})"),
    }
}

/// Moves a finished download into a folder under a name nothing else has, so that it replaces
/// nothing. The name is claimed first, so another program cannot slip in between.
pub fn move_into(staged: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    for number in 0..1000 {
        let target = folder.join(numbered(name, number));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(file) => {
                drop(file);
                let moved = std::fs::rename(staged, &target).or_else(|_| {
                    std::fs::copy(staged, &target)?;
                    std::fs::remove_file(staged)
                });
                return match moved {
                    Ok(()) => Ok(target),
                    Err(error) => {
                        let _ = std::fs::remove_file(&target);
                        Err(format!("Could not save it in that folder: {error}"))
                    }
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("Could not save it in that folder: {error}")),
        }
    }
    Err("That folder already holds too many files of this name.".into())
}

/// How a file is brought over from another disk; it says once whether it came whole.
pub type Coming = std::sync::mpsc::Receiver<Result<(), String>>;

/// Takes a file that another program has finished to `staged`. From another disk it is copied, away from the
/// caller, as it can be large. It waits in `aside` for that, a folder of its own beside it, so that it is not
/// found a second time.
pub fn take(path: &Path, staged: &Path, aside: &Path) -> Result<Option<Coming>, String> {
    if std::fs::rename(path, staged).is_ok() {
        return Ok(None);
    }
    let waiting = aside.join(path.file_name().ok_or("That file has no name.")?);
    std::fs::create_dir_all(aside)
        .and_then(|()| std::fs::rename(path, &waiting))
        .map_err(|e| e.to_string())?;
    let (staged, aside) = (staged.to_path_buf(), aside.to_path_buf());
    let (sender, coming) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let copied = std::fs::copy(&waiting, &staged);
        let _ = std::fs::remove_dir_all(&aside);
        let _ = sender.send(copied.map(|_| ()).map_err(|e| e.to_string()));
    });
    Ok(Some(coming))
}

/// Removes what earlier runs left behind. Only folders named as `begin` names them are touched.
pub fn sweep(root: &Path, older_than: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.len() != 32 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age >= older_than);
        if stale && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

impl Downloads {
    pub fn view(&self) -> Vec<Download> {
        self.items
            .iter()
            .filter(|item| item.stage != Stage::Cancelled)
            .cloned()
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<&Download> {
        self.items.iter().find(|item| item.id == id)
    }

    fn item(&mut self, id: u64) -> Result<&mut Download, String> {
        self.items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "That download has gone.".to_string())
    }

    /// Makes a fresh private folder for a download the browser has just announced.
    pub fn begin(&mut self, root: &Path, name: &str, source: &str) -> Result<Download, String> {
        self.items.retain(|item| !item.finished());
        if self.items.len() >= MOST_DOWNLOADS {
            return Err("Too many downloads are waiting. Finish or discard some first.".into());
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|e| e.to_string())?;
        let folder: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let folder = root.join(folder);
        private_folder(root, true)?;
        private_folder(&folder, false)?;
        let name = safe_file_name(name);
        let download = Download {
            id: self.next,
            staged: folder.join(&name),
            name,
            source: source.chars().take(255).collect(),
            stage: Stage::Choosing,
            place: Place::Undecided,
            received: 0,
            total: None,
            message: String::new(),
            fetched: false,
            queue_item: 0,
        };
        self.next += 1;
        self.items.push(download.clone());
        Ok(download)
    }

    /// Where it goes. A failed delivery can be sent somewhere else, if its file is still here.
    pub fn choose(&mut self, id: u64, place: Place) -> Result<(), String> {
        if place == Place::Undecided {
            return Err("Choose where this download goes.".into());
        }
        let item = self.item(id)?;
        match item.stage {
            Stage::Choosing => {}
            Stage::Failed if item.fetched => {}
            _ => return Err("This download cannot be sent anywhere now.".into()),
        }
        item.place = place;
        item.stage = Stage::Fetching;
        item.message.clear();
        Ok(())
    }

    /// Asks again where a download that could not be delivered should go.
    pub fn choose_again(&mut self, id: u64) -> Result<(), String> {
        let item = self.item(id)?;
        if item.stage != Stage::Failed || !item.fetched {
            return Err("This download cannot be sent anywhere now.".into());
        }
        item.stage = Stage::Choosing;
        item.place = Place::Undecided;
        Ok(())
    }

    pub fn progress(&mut self, id: u64, received: u64, total: Option<u64>) -> Result<(), String> {
        let item = self.item(id)?;
        item.received = received;
        item.total = total.filter(|t| *t > 0);
        Ok(())
    }

    /// The browser has stopped writing: finished, or not.
    pub fn fetched(&mut self, id: u64, ok: bool, message: &str) -> Result<(), String> {
        let item = self.item(id)?;
        item.fetched = ok;
        if item.stage == Stage::Cancelled {
            item.remove_staged();
        } else if !ok {
            item.remove_staged();
            item.stage = Stage::Failed;
            item.message = if message.is_empty() {
                "The download did not finish.".into()
            } else {
                message.chars().take(300).collect()
            };
        }
        Ok(())
    }

    /// Stops caring about this download. A file still being written goes when `fetched` arrives.
    pub fn discard(&mut self, id: u64) -> Result<(), String> {
        let item = self.item(id)?;
        if item.stage == Stage::Sending {
            return Err("It is being delivered. Cancel the transfer instead.".into());
        }
        item.remove_staged();
        item.stage = Stage::Cancelled;
        Ok(())
    }

    pub fn clear_finished(&mut self) {
        self.items.retain(|item| !item.finished());
    }

    pub fn is_idle(&self) -> bool {
        self.items.is_empty()
    }

    /// Removes every file still held here, as LinXTerm closes.
    pub fn shut_down(&mut self) {
        for item in &self.items {
            item.remove_staged();
        }
        self.items.clear();
    }

    /// Starts moving what is ready to be saved on this computer, away from the window's thread.
    pub fn start_local_moves(&mut self) {
        for item in &mut self.items {
            let Place::Here { folder } = &item.place else {
                continue;
            };
            if item.stage != Stage::Fetching || !item.fetched {
                continue;
            }
            item.stage = Stage::Sending;
            let (id, staged, folder, name) = (
                item.id,
                item.staged.clone(),
                PathBuf::from(folder),
                item.name.clone(),
            );
            let sender = self.moved.0.clone();
            std::thread::spawn(move || {
                let _ = sender.send((id, move_into(&staged, &folder, &name)));
            });
        }
    }

    pub fn collect_local_moves(&mut self) {
        while let Ok((id, result)) = self.moved.1.try_recv() {
            let Ok(item) = self.item(id) else { continue };
            match result {
                Ok(path) => {
                    item.remove_staged();
                    item.stage = Stage::Done;
                    item.message = format!("Saved as {}", path.display());
                }
                Err(error) => {
                    item.stage = Stage::Failed;
                    item.message = error;
                }
            }
        }
    }

    /// What is ready to join a connected system's transfer queue.
    pub fn due_uploads(&self) -> Vec<DueUpload> {
        self.items
            .iter()
            .filter(|item| item.stage == Stage::Fetching && item.fetched)
            .filter_map(|item| match &item.place {
                Place::Remote { tab, folder, .. } => Some(DueUpload {
                    id: item.id,
                    tab: tab.clone(),
                    folder: folder.clone(),
                    local: item.staged.clone(),
                }),
                _ => None,
            })
            .collect()
    }

    pub fn sending(&self) -> Vec<(u64, String, u64)> {
        self.items
            .iter()
            .filter(|item| item.stage == Stage::Sending)
            .filter_map(|item| match &item.place {
                Place::Remote { tab, .. } => Some((item.id, tab.clone(), item.queue_item)),
                _ => None,
            })
            .collect()
    }

    pub fn mark_sending(&mut self, id: u64, queue_item: u64) -> Result<(), String> {
        let item = self.item(id)?;
        item.stage = Stage::Sending;
        item.queue_item = queue_item;
        Ok(())
    }

    /// Delivered, or deliberately skipped: either way the private copy has done its work.
    pub fn sent(&mut self, id: u64, message: String) -> Result<(), String> {
        let item = self.item(id)?;
        item.remove_staged();
        item.stage = Stage::Done;
        item.message = message;
        Ok(())
    }

    pub fn note(&mut self, id: u64, message: String) -> Result<(), String> {
        self.item(id)?.message = message;
        Ok(())
    }

    /// Delivery failed. The private copy stays, so that it can be sent elsewhere or discarded.
    pub fn delivery_failed(&mut self, id: u64, message: String) -> Result<(), String> {
        let item = self.item(id)?;
        item.stage = Stage::Failed;
        item.queue_item = 0;
        item.message = message;
        Ok(())
    }
}
