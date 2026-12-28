//! Browser tabs and their downloads. The page lives in the window's engine; what a tab has open,
//! and where each download goes, is kept here, so that the window and agents see the same thing.
use super::*;
use linxterm_core::agent_picture::{Region, Shot};
use linxterm_core::approvals::{self, Verdict};
use linxterm_core::browser::{
    self, Downloads, PageControl, PageFrames, PageView, Place, Reading, Stage, MOST_CONTROLS,
};
use linxterm_core::browser_library::{self as library, Library};
use serde_json::{json, Value};
use std::sync::mpsc::SyncSender;

/// LinXTerm's decision on one of the browser's requests, by the blocking rules of the extensions
/// switched on: 0 lets it through, 1 blocks it, 2 sends it to the address written to `out`.
/// Called by the browser hook (crates/browser-hook) for the profile that runs extensions.
///
/// # Safety
/// Each pointer with its length must be readable, and `out` writable for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn linxterm_dnr_decide(
    url: *const u8,
    url_len: usize,
    top: *const u8,
    top_len: usize,
    initiator: *const u8,
    initiator_len: usize,
    method: *const u8,
    method_len: usize,
    kind: i32,
    out: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    use linxterm_core::dnr;
    let text = |p: *const u8, n: usize| -> Option<&str> {
        if p.is_null() || n == 0 {
            return Some("");
        }
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(p, n) }).ok()
    };
    let (Some(url), Some(top), Some(initiator), Some(method)) = (
        text(url, url_len),
        text(top, top_len),
        text(initiator, initiator_len),
        text(method, method_len),
    ) else {
        return 0;
    };
    let request = dnr::Request {
        url,
        top,
        initiator,
        method,
        kind: dnr::Kind::from_qt(kind),
    };
    match dnr::decide_current(&request) {
        dnr::Decision::Pass => 0,
        dnr::Decision::Block => 1,
        dnr::Decision::Redirect(to) => {
            if out.is_null() || out_len.is_null() || to.len() > out_cap {
                return 1;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(to.as_ptr(), out, to.len());
                *out_len = to.len();
            }
            2
        }
    }
}

/// The rules in force, what was read for them, what they have done and the sites kept out.
fn blocker_status(saved: &library::ExtensionsOn) -> Value {
    use linxterm_core::dnr;
    json!({"rules":dnr::current_rules(),"loaded":dnr::loaded(),"stats":dnr::stats(),"unblocked":saved.unblocked})
}

/// How much of a page an agent is handed at once.
pub(super) const MOST_PAGE_TEXT: usize = 65536;

#[derive(Default, Clone)]
pub(super) struct TabPage {
    url: String,
    title: String,
    loading: bool,
    pages: Value,
}

/// Where Chrome's profiles are looked for.
fn chrome_root() -> Option<PathBuf> {
    library::chrome_root()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Default)]
pub(super) struct BrowserState {
    pub(super) downloads: Downloads,
    /// Shared with what agents do in Chrome, which happens away from the window.
    pub(super) frames: std::sync::Arc<std::sync::Mutex<PageFrames>>,
    tabs: BTreeMap<String, TabPage>,
    /// Holds each tab's terminal end open; a browser tab has no terminal of its own.
    logs: BTreeMap<String, SyncSender<Vec<u8>>>,
    swept: bool,
    /// The names of the extensions switched on, as the engine last gave them: agents are told that
    /// these run in the pages of sessions that keep sign-ins.
    extensions: Vec<String>,
    /// The favorites and history as last read, with the file's time and size then: asked for at each key
    /// typed in an address bar.
    library: Option<(std::time::SystemTime, u64, std::sync::Arc<Library>)>,
}

// ---- Extensions from the Chrome Web Store or a file: fetched and checked away from the window,
// then shown to the person, who adds them.

/// Extension work that waits on the network, by job number: none while running, then its answer.
type Jobs = std::sync::Mutex<BTreeMap<u64, Option<Result<Value, String>>>>;
static EXTENSION_JOBS: std::sync::OnceLock<Jobs> = std::sync::OnceLock::new();
static NEXT_JOB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn extension_jobs() -> &'static Jobs {
    EXTENSION_JOBS.get_or_init(Default::default)
}

fn start_job(work: impl FnOnce() -> Result<Value, String> + Send + 'static) -> u64 {
    let job = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut jobs) = extension_jobs().lock() {
        jobs.insert(job, None);
    }
    std::thread::spawn(move || {
        let answer = work();
        if let Ok(mut jobs) = extension_jobs().lock() {
            jobs.insert(job, Some(answer));
        }
    });
    job
}

/// The schedule as the window shows it: how often, when last, and the newer versions waiting.
fn schedule_json(saved: &linxterm_core::browser_library::ExtensionsOn) -> Value {
    json!({"days":saved.check_days,"last_checked":saved.last_checked,"waiting":saved.waiting})
}

fn store_base() -> String {
    linxterm_core::crx::STORE.to_string()
}

fn publishers() -> Vec<[u8; 32]> {
    vec![linxterm_core::crx::STORE_PUBLISHER_KEY_HASH]
}

fn prepared_json(p: &linxterm_core::crx::Prepared) -> Value {
    json!({"folder":p.folder.to_string_lossy(),"id":p.id,"signed":p.signed,"from_store":p.from_store,
        "name":p.manifest.name,"version":p.manifest.version,"description":p.manifest.description,
        "asks":p.manifest.asks,"popup":p.manifest.popup})
}

/// The store's newest version of an extension, checked and unpacked.
fn fetch_from_store(
    id: &str,
    chrome: &str,
    staging: &std::path::Path,
) -> Result<linxterm_core::crx::Prepared, String> {
    use linxterm_core::{crx, web_fetch};
    let bytes = web_fetch::get(
        &crx::download_url(&store_base(), id, chrome),
        crx::MOST_CRX_BYTES,
    )?;
    crx::prepare(&bytes, staging, &publishers(), true, Some(id))
}

/// LinXTerm's own folder for downloads on their way somewhere, beside the sessions.
pub(super) fn staging_root(sessions: Option<&std::path::Path>) -> Option<PathBuf> {
    Some(sessions?.parent()?.join("browser-staging"))
}

/// Windows, the Mac app and the Linux build with its own Qt carry the engine themselves. The Qt of
/// the last two has a qt.conf.
fn engine_is_bundled() -> bool {
    cfg!(windows) || linxterm_core::mac_app::own_file("qt.conf").is_some()
}

fn engine_warning() -> Option<String> {
    let today = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86400);
    let built: u64 = env!("LINXTERM_BUILD_DAY").parse().unwrap_or(today);
    browser::engine_warning(
        &qobject::qt_runtime_version().to_string(),
        engine_is_bundled(),
        built,
        today,
    )
}

fn downloads_folder() -> String {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|home| PathBuf::from(home).join("Downloads"))
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default()
}

impl qobject::SessionManager {
    pub(super) fn note_browser_tab(mut self: Pin<&mut Self>, key: &str, log: SyncSender<Vec<u8>>) {
        self.as_mut()
            .rust_mut()
            .browser
            .logs
            .insert(key.to_string(), log);
    }

    pub(super) fn forget_browser_tab(mut self: Pin<&mut Self>, key: &str) {
        let mut owner = self.as_mut().rust_mut();
        owner.browser.logs.remove(key);
        owner.browser.tabs.remove(key);
        owner.chrome.forget(key);
    }

    fn browser_session(&self, tab: &str) -> Result<(String, String, bool), String> {
        match self.rust().origins.get(tab).and_then(Option::as_ref) {
            Some(Session {
                name,
                settings:
                    Settings::Browser {
                        url, keep_signins, ..
                    },
                ..
            }) => Ok((name.clone(), url.clone(), *keep_signins)),
            _ => Err("Choose an open browser tab.".into()),
        }
    }

    fn browser_keeps_history(&self, tab: &str) -> bool {
        matches!(self.rust().origins.get(tab), Some(Some(session)) if session.settings.keeps_history())
    }

    /// The favorites and history, read from their file only when it has changed.
    fn browser_library(mut self: Pin<&mut Self>) -> Result<std::sync::Arc<Library>, String> {
        let path = self.browser_library_path()?;
        let now = std::fs::metadata(&path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if let (Some((time, size)), Some((seen, length, library))) =
            (now, &self.rust().browser.library)
        {
            if time == *seen && size == *length {
                return Ok(library.clone());
            }
        }
        let library = std::sync::Arc::new(Library::load(&path));
        self.as_mut().rust_mut().browser.library =
            now.map(|(time, size)| (time, size, library.clone()));
        Ok(library)
    }

    /// Open file connections a download can be sent to.
    pub(super) fn browser_targets(&self) -> Vec<Value> {
        self.rust()
            .files
            .iter()
            .filter_map(|(tab, connection)| {
                let snapshot = connection.snapshot();
                if !matches!(snapshot.phase.as_str(), "ready" | "busy") {
                    return None;
                }
                let (name, protocol, _) = self.rust().terminals.get(tab)?;
                Some(json!({
                    "tab":tab,"name":name,"protocol":protocol,
                    "folder":if snapshot.path.is_empty() { &snapshot.home } else { &snapshot.path },
                    "home":snapshot.home,"as_root":snapshot.as_root,
                    "can_fetch":matches!(protocol.as_str(), "ssh" | "sftp") && !snapshot.as_root,
                }))
            })
            .collect()
    }

    /// Moves each download along: saving, joining a transfer queue, or noticing that it arrived.
    fn browser_advance(mut self: Pin<&mut Self>) {
        {
            let mut owner = self.as_mut().rust_mut();
            owner.browser.downloads.collect_local_moves();
            owner.browser.downloads.start_local_moves();
        }
        for due in self.rust().browser.downloads.due_uploads() {
            let operation = json!({"op":"upload_batch","locals":[due.local.to_string_lossy()],"remote":due.folder,"conflicts":"ask"});
            let added = if self.rust().files.contains_key(&due.tab) {
                self.as_mut()
                    .queue_action("queue_add", &due.tab, &json!({"operation":operation}))
            } else {
                Err("That tab's file connection has closed.".to_string())
            };
            let downloads = &mut self.as_mut().rust_mut().browser.downloads;
            let _ = match added {
                Ok(value) => downloads.mark_sending(due.id, value["item"].as_u64().unwrap_or(0)),
                Err(error) => downloads.delivery_failed(due.id, error),
            };
        }
        for (id, tab, item) in self.rust().browser.downloads.sending() {
            let view = self.rust().queues.get(&tab).map(|queue| queue.view());
            let entry = view.as_ref().and_then(|view| {
                view["items"]
                    .as_array()?
                    .iter()
                    .find(|entry| entry["id"].as_u64() == Some(item))
            });
            let conflict = self
                .rust()
                .files
                .get(&tab)
                .is_some_and(|connection| connection.snapshot().conflict.is_some());
            let (place, _) = self
                .rust()
                .browser
                .downloads
                .get(id)
                .map(|d| (d.place.clone(), ()))
                .unwrap_or((Place::Undecided, ()));
            let Place::Remote { label, folder, .. } = place else {
                continue;
            };
            let state = entry.map(|e| e["state"].as_str().unwrap_or("").to_string());
            let message = entry.map(|e| e["message"].as_str().unwrap_or("").to_string());
            let skipped = entry.is_some_and(|e| {
                e["skipped"].as_u64().unwrap_or(0) > 0 && e["completed"].as_u64().unwrap_or(0) == 0
            });
            let downloads = &mut self.as_mut().rust_mut().browser.downloads;
            let _ = match state.as_deref() {
                None => downloads.delivery_failed(id, "That tab has closed.".into()),
                Some("complete") if skipped => downloads.sent(
                    id,
                    format!("Already in {folder} on {label}, and left as it was."),
                ),
                Some("complete") => downloads.sent(id, format!("Sent to {folder} on {label}.")),
                Some("cancelled") => {
                    downloads.delivery_failed(id, "The transfer was cancelled.".into())
                }
                Some("failed") => downloads.delivery_failed(
                    id,
                    message
                        .filter(|m| !m.is_empty())
                        .unwrap_or_else(|| format!("It could not be sent to {folder} on {label}.")),
                ),
                Some(_) if conflict => downloads.note(
                    id,
                    format!("That file is already in {folder}. Answer on the {label} tab."),
                ),
                Some(_) => downloads.note(id, String::new()),
            };
        }
    }

    pub(super) fn browser_choose(
        mut self: Pin<&mut Self>,
        id: u64,
        place: &Value,
    ) -> Result<(), String> {
        let folder = place["folder"]
            .as_str()
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .ok_or("Choose a folder.")?
            .to_string();
        if folder.chars().any(char::is_control) || folder.chars().count() > 1024 {
            return Err("Check the folder name.".into());
        }
        let place = match place["kind"].as_str() {
            Some("here") => {
                let path = std::path::Path::new(&folder);
                if !path.is_absolute() || !path.is_dir() {
                    return Err("Choose a folder that exists on this computer.".into());
                }
                Place::Here { folder }
            }
            Some("remote") => {
                let tab = place["tab"].as_str().ok_or("Choose a connected system.")?;
                let target = self
                    .browser_targets()
                    .into_iter()
                    .find(|t| t["tab"] == tab)
                    .ok_or("That system's file connection is not open.")?;
                Place::Remote {
                    tab: tab.to_string(),
                    label: target["name"].as_str().unwrap_or("").to_string(),
                    folder,
                }
            }
            _ => return Err("Choose where this download goes.".into()),
        };
        self.as_mut().rust_mut().browser.downloads.choose(id, place)
    }

    /// What a tab's session tells sites it is: empty for LinXTerm's own browser.
    fn browser_identity(&self, tab: &str) -> &'static str {
        match self.rust().origins.get(tab).and_then(Option::as_ref) {
            Some(Session {
                settings:
                    Settings::Browser {
                        identity: Some(identity),
                        ..
                    },
                ..
            }) => identity.key(),
            _ => "",
        }
    }

    /// The web address a tab is showing, when it is one the approval list can apply to.
    /// The name of a control an agent asks to click, for the question a person is asked.
    pub(super) fn browser_control_label(
        &self,
        tab: &str,
        frame_id: &str,
        control: u32,
    ) -> Result<String, String> {
        let now = std::time::Instant::now();
        let frames = self.rust().browser.frames.lock().unwrap();
        let (_, _, found) = frames.control(frame_id, tab, control as usize, now)?;
        Ok(found.label())
    }

    pub(super) fn browser_page_address(&self, tab: &str) -> Option<browser::WebAddress> {
        let page = self.rust().browser.tabs.get(tab)?;
        browser::parse_address(&page.url).ok()
    }

    /// Where a Chrome tab is, as far as Chrome has told.
    pub(super) fn browser_page_named(
        mut self: Pin<&mut Self>,
        tab: &str,
        url: Option<&str>,
        title: &str,
        pages: Option<Value>,
    ) {
        let start = self
            .browser_session(tab)
            .map(|(_, url, _)| url)
            .unwrap_or_default();
        let mut owner = self.as_mut().rust_mut();
        let page = owner.browser.tabs.entry(tab.into()).or_default();
        page.title = title.into();
        match url {
            Some(url) => page.url = url.into(),
            None if page.url.is_empty() => page.url = start,
            None => {}
        }
        if let Some(pages) = pages {
            page.pages = pages;
        }
    }

    /// What agents may see of the browser tabs: addresses and titles, and no staging paths.
    pub(super) fn browser_list(&self) -> Value {
        let tabs: Vec<Value> = self
            .rust()
            .terminals
            .iter()
            .filter(|(_, (_, protocol, _))| protocol == "browser")
            .map(|(id, (name, ..))| {
                let page = self.rust().browser.tabs.get(id).cloned().unwrap_or_default();
                // Extensions run in sessions that keep sign-ins and tell sites they are LinXTerm's own
                // browser, and can change what a page shows.
                let identity = self.browser_identity(id);
                let extensions: &[String] = match self.browser_session(id) {
                    Ok((_, _, true)) if identity.is_empty() => &self.rust().browser.extensions,
                    _ => &[],
                };
                let mut tab = json!({"tab_id":id,"name":name,"url":page.url,"title":page.title,"loading":page.loading,"pages":page.pages,"extensions":extensions});
                if !identity.is_empty() {
                    // Sites see another browser's name in this tab, by the person's choice.
                    tab["tells_sites"] = json!(identity);
                }
                if let Some(chrome) = self.chrome_told(id) {
                    for (key, value) in chrome.as_object().into_iter().flatten() {
                        tab[key] = value.clone();
                    }
                }
                tab
            })
            .collect();
        json!({"browsers":tabs,"downloads":self.rust().browser.downloads.view(),
            "targets":self.browser_targets(),"proxies":self.browser_proxy_view(),"untrusted":true})
    }

    /// The built-in browser's routes, from the saved sessions and Settings, as they stand now.
    fn browser_routes(&self) -> linxterm_core::browser_router::Routes {
        linxterm_core::browser_router::Routes::from_sessions(
            &self.rust().store.sessions,
            self.rust().workspace.preferences.browser_proxy.as_ref(),
        )
    }

    /// Keeps the router's routes as the sessions and Settings are.
    pub(super) fn refresh_browser_routes(&self) {
        if let Some(router) = linxterm_core::browser_router::running() {
            let wanted = self.browser_routes();
            if router.routes() != wanted {
                router.set_routes(wanted);
            }
        }
    }

    /// How the built-in browser's proxies stand, for Settings, the session form and agents.
    pub(super) fn browser_proxy_view(&self) -> Value {
        let routes = self.browser_routes();
        let shown =
            |p: &linxterm_core::proxy::Proxy| format!("{} {}:{}", p.kind.name(), p.host, p.port);
        let sessions: Vec<Value> = routes
            .sessions
            .iter()
            .map(|r| json!({"session":r.session,"host":r.host,"proxy":shown(&r.proxy)}))
            .collect();
        let running = linxterm_core::browser_router::running();
        json!({
            "running": running.is_some(),
            "restart_needed": running.is_none() && !routes.is_empty(),
            "sessions": sessions,
            "everything": routes.everything.as_ref().map(shown),
            "status": running.map(|r| r.status()),
        })
    }

    pub(super) fn browser_library_path(&self) -> Result<PathBuf, String> {
        self.rust()
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(|folder| folder.join("browser-library.json"))
            .ok_or_else(|| "LinXTerm has no data folder.".to_string())
    }
    pub fn browser_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
    ) -> QString {
        let command = command.to_string();
        let result = (|| -> Result<Value, String> {
            let value: Value =
                serde_json::from_str(&payload.to_string()).map_err(|e| e.to_string())?;
            let download = || value["download"].as_u64().ok_or("Choose a download.");
            let tab = || value["id"].as_str().ok_or("Choose a browser tab.");
            match command.as_str() {
                "info" => {
                    let data = self
                        .rust()
                        .path
                        .as_deref()
                        .and_then(std::path::Path::parent)
                        .ok_or("LinXTerm has no data folder.")?;
                    Ok(
                        json!({"profile":data.join("browser-profile").to_string_lossy(),
                        "downloads":downloads_folder(),
                        "engine_warning":engine_warning().unwrap_or_default()}),
                    )
                }
                // A chooser's own view of a connected system: the file panel stays where it is.
                "folder_list" => {
                    let connection = self
                        .rust()
                        .files
                        .get(tab()?)
                        .ok_or("That tab's file connection has closed.")?;
                    let job = connection.submit(linxterm_core::sftp::Operation::ListFolders {
                        path: value["path"].as_str().unwrap_or("").to_string(),
                    })?;
                    Ok(json!({ "job": job }))
                }
                "folder_status" => {
                    let snapshot = self
                        .rust()
                        .files
                        .get(tab()?)
                        .ok_or("That tab's file connection has closed.")?
                        .snapshot();
                    if snapshot.job.id != value["job"].as_u64().unwrap_or(0) {
                        return Err(
                            "Another operation started on that connection. Try again.".into()
                        );
                    }
                    match snapshot.job.state.as_str() {
                        "running" => Ok(json!({ "pending": true })),
                        "complete" => {
                            let view = snapshot
                                .folder_view
                                .ok_or("The folder could not be read.")?;
                            Ok(json!({ "path": view.path, "folders": view.folders }))
                        }
                        _ => Err(snapshot.job.message),
                    }
                }
                "frame_issue" => {
                    let view: PageView = serde_json::from_value(value["view"].clone())
                        .map_err(|_| "The page's state could not be read.")?;
                    let size = |key: &str| value[key].as_u64().unwrap_or(1).max(1) as u32;
                    let id = tab()?.to_string();
                    let region = serde_json::from_value(value["region"].clone())
                        .unwrap_or(Region::whole(f64::from(view.width), f64::from(view.height)));
                    let shot = Shot {
                        region,
                        image: (size("image_width"), size("image_height")),
                    };
                    // What the page's script read is the site's, so one oddity loses that one only.
                    let controls: Vec<PageControl> = value["controls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(MOST_CONTROLS)
                        .map(|c| serde_json::from_value(c.clone()))
                        .collect::<Result<_, _>>()
                        .map_err(|_| "The page's controls could not be read.")?;
                    let mut answer = json!({});
                    if value["controls"].is_array() {
                        let told: Vec<Value> = controls
                            .iter()
                            .enumerate()
                            // In an enlarged part, only what it shows.
                            .filter(|(_, c)| {
                                value["part"] != true
                                    || (c.seen
                                        && c.x + c.width > region.x
                                        && c.y + c.height > region.y
                                        && c.x < region.x + region.width
                                        && c.y < region.y + region.height)
                            })
                            .map(|(at, c)| c.told(at + 1, &shot))
                            .collect();
                        answer["controls"] = json!(told);
                    }
                    let reading = Reading {
                        id: value["reading"].as_str().unwrap_or("").into(),
                        controls,
                    };
                    let frame = self.rust().browser.frames.lock().unwrap().issue(
                        &id,
                        view,
                        shot,
                        reading,
                        std::time::Instant::now(),
                    );
                    answer["frame_id"] = json!(frame);
                    if let Some((x, y)) = value["pointer"]["x"]
                        .as_f64()
                        .zip(value["pointer"]["y"].as_f64())
                    {
                        let [x, y, ..] = shot.place(x, y, 0.0, 0.0);
                        answer["pointer"] = json!({"x":x,"y":y});
                    }
                    Ok(answer)
                }
                // The part of an earlier screenshot an agent asks to have enlarged.
                "frame_part" => {
                    let view: PageView = serde_json::from_value(value["view"].clone())
                        .map_err(|_| "The page's state could not be read.")?;
                    let part = linxterm_core::agent_picture::zoom_asked(&value)?
                        .ok_or("Choose the part to enlarge.")?;
                    let region = self.rust().browser.frames.lock().unwrap().part(
                        value["frame_id"].as_str().unwrap_or(""),
                        tab()?,
                        &view,
                        part,
                        std::time::Instant::now(),
                    )?;
                    Ok(json!({ "region": region }))
                }
                // A numbered control: the same page has to be open, wherever it is scrolled to.
                "frame_control" => {
                    let view: PageView = serde_json::from_value(value["view"].clone())
                        .map_err(|_| "The page's state could not be read.")?;
                    let frames = self.rust().browser.frames.lock().unwrap();
                    let (seen, reading, _) = frames.control(
                        value["frame_id"].as_str().unwrap_or(""),
                        tab()?,
                        value["control"].as_u64().unwrap_or(0) as usize,
                        std::time::Instant::now(),
                    )?;
                    if (&seen.url, seen.loads) != (&view.url, view.loads) {
                        return Err(
                            "The page changed since its controls were read. Read them again."
                                .into(),
                        );
                    }
                    Ok(json!({ "reading": reading }))
                }
                "may_type" => {
                    linxterm_core::browser::may_type(value["where"].as_str())?;
                    Ok(json!(true))
                }
                "page_script" => Ok(json!({ "script": include_str!("browser_controls.js") })),
                "frame_check" => {
                    let view: PageView = serde_json::from_value(value["view"].clone())
                        .map_err(|_| "The page's state could not be read.")?;
                    let point = value["x"].as_u64().zip(value["y"].as_u64());
                    let (x, y) = self.rust().browser.frames.lock().unwrap().locate(
                        value["frame_id"].as_str().unwrap_or(""),
                        tab()?,
                        &view,
                        point.map(|(x, y)| (x as u32, y as u32)),
                        std::time::Instant::now(),
                    )?;
                    Ok(json!({"x":x,"y":y}))
                }
                // Where an agent's click led. The list cannot be asked about anything but the web.
                "may_open" => {
                    let Ok(address) = browser::parse_address(value["url"].as_str().unwrap_or(""))
                    else {
                        return Ok(json!({}));
                    };
                    let policy = self.rust().live.approvals.policy()?;
                    let decision = approvals::decide_connection(&policy, "browser", &address.host);
                    if decision.verdict == Verdict::Block {
                        return Err(format!("Refused: {}", decision.reason));
                    }
                    Ok(json!({}))
                }
                "check_address" => {
                    let address = browser::parse_address(value["text"].as_str().unwrap_or(""))?;
                    Ok(json!({"url":address.url,"host":address.host}))
                }
                "tab_open" => {
                    // Chrome in the tab, or why LinXTerm's own browser shows the page instead.
                    let instead = match self.chrome_wanted(tab()?) {
                        Some(Ok(_)) => return Ok(json!({"chrome":true})),
                        Some(Err(why)) => why,
                        None => String::new(),
                    };
                    let (_, url, keep_signins) = self.browser_session(tab()?)?;
                    let last = self
                        .rust()
                        .browser
                        .tabs
                        .get(tab()?)
                        .map(|page| page.url.clone())
                        .filter(|url| !url.is_empty());
                    Ok(
                        json!({"instead":instead,"url":last.unwrap_or(url),"keep_signins":keep_signins,"keeps_history":self.browser_keeps_history(tab()?),"identity":self.browser_identity(tab()?)}),
                    )
                }
                "tab_state" => {
                    let id = tab()?.to_string();
                    self.browser_session(&id)?;
                    let url = value["url"].as_str().unwrap_or("");
                    let page = TabPage {
                        // Only what an address may be is kept, to reopen when a tab changes window.
                        url: if url.starts_with("http") {
                            url.chars().take(4096).collect()
                        } else {
                            String::new()
                        },
                        title: value["title"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(512)
                            .collect(),
                        loading: value["loading"].as_bool().unwrap_or(false),
                        pages: value["pages"].clone(),
                    };
                    self.as_mut().rust_mut().browser.tabs.insert(id, page);
                    Ok(json!({}))
                }
                "remote_fetch" => {
                    let connection = self
                        .rust()
                        .files
                        .get(tab()?)
                        .ok_or("That system's file connection is not open.")?;
                    let job = connection.submit(linxterm_core::sftp::Operation::FetchRemote {
                        url: value["url"].as_str().unwrap_or("").to_string(),
                        folder: value["folder"].as_str().unwrap_or("").to_string(),
                        name: value["name"].as_str().unwrap_or("").to_string(),
                    })?;
                    Ok(json!({"job":job}))
                }
                "proxy_status" => Ok(self.browser_proxy_view()),
                "library" => {
                    let path = self.browser_library_path()?;
                    let saved = Library::load(&path);
                    let query = value["query"].as_str().unwrap_or("");
                    let items = if value["kind"] == "favorites" {
                        json!(saved.search_favorites(query, 500))
                    } else {
                        json!(saved.search_history(query, 500))
                    };
                    Ok(json!({"items":items}))
                }
                // Extensions: which are switched on is kept beside the favorites; adding, switching
                // and removing them is done by a person in the window, never by an agent.
                "extensions" => {
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let saved = linxterm_core::browser_library::ExtensionsOn::load(&path);
                    Ok(
                        json!({"on":saved.on,"sources":saved.sources,"schedule":schedule_json(&saved)}),
                    )
                }
                // How often the store is asked by itself: never (the default), or every day, week
                // or month. Only what is newer is found; nothing is fetched or changed until a
                // person reviews it.
                // The blocking rules of the extensions switched on, from the engine's own copies:
                // read on a thread of their own, then put in force for the browser's requests.
                "blocker_rules" => {
                    use linxterm_core::dnr;
                    let saved = library::ExtensionsOn::load(
                        &self
                            .browser_library_path()?
                            .with_file_name("browser-extensions.json"),
                    );
                    dnr::set_unblocked(&saved.unblocked);
                    let extensions: Vec<dnr::Extension> = value["extensions"]
                        .as_array()
                        .map(|list| {
                            list.iter()
                                .filter_map(|e| {
                                    Some(dnr::Extension {
                                        id: e["id"].as_str()?.to_string(),
                                        name: e["name"].as_str().unwrap_or("").to_string(),
                                        folder: PathBuf::from(
                                            e["path"].as_str().filter(|p| !p.is_empty())?,
                                        ),
                                    })
                                })
                                .take(library::MOST_EXTENSIONS)
                                .collect()
                        })
                        .unwrap_or_default();
                    let job = start_job(move || {
                        if extensions.is_empty() {
                            dnr::set_current(None, Vec::new());
                        } else {
                            let (engine, loaded) = dnr::Engine::build(&extensions, &[]);
                            dnr::set_current(Some(engine), loaded);
                        }
                        Ok(blocker_status(&saved))
                    });
                    Ok(json!({"job":job}))
                }
                "blocker_status" => {
                    let saved = library::ExtensionsOn::load(
                        &self
                            .browser_library_path()?
                            .with_file_name("browser-extensions.json"),
                    );
                    Ok(blocker_status(&saved))
                }
                // A person keeps a site out of the extensions' blocking, or lets it be blocked again.
                "blocker_site" => {
                    use linxterm_core::dnr;
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let mut saved = library::ExtensionsOn::load(&path);
                    let host = dnr::host_of(value["url"].as_str().unwrap_or(""));
                    if saved.set_unblocked(&host, !value["blocking"].as_bool().unwrap_or(true))? {
                        saved.save(&path)?;
                    }
                    dnr::set_unblocked(&saved.unblocked);
                    Ok(blocker_status(&saved))
                }
                "extension_schedule_set" => {
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let mut saved = library::ExtensionsOn::load(&path);
                    saved.set_check_days(
                        value["days"]
                            .as_u64()
                            .unwrap_or(u64::MAX)
                            .min(u64::from(u32::MAX)) as u32,
                    )?;
                    saved.save(&path)?;
                    Ok(schedule_json(&saved))
                }
                // Asked by the window now and then: when the schedule is due, the store is asked for
                // newer versions on a thread of its own, and what it names is kept to show.
                "extension_schedule" => {
                    use linxterm_core::crx;
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let mut saved = library::ExtensionsOn::load(&path);
                    if saved.set_chrome(value["chrome"].as_str().unwrap_or("")) {
                        saved.save(&path)?;
                    }
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let Some(asked) = saved.due(now) else {
                        return Ok(json!({"due":false,"schedule":schedule_json(&saved)}));
                    };
                    let chrome = saved.chrome.clone();
                    let job = start_job(move || {
                        let mut newer = std::collections::BTreeMap::new();
                        let mut problems = Vec::new();
                        for (id, version) in &asked {
                            let answer = linxterm_core::web_fetch::get(
                                &crx::update_url(&store_base(), id, version, &chrome),
                                1 << 20,
                            )
                            .and_then(|xml| crx::read_update(&String::from_utf8_lossy(&xml), id));
                            match answer {
                                Ok(crx::Update::New { version: found, .. })
                                    if crx::newer(&found, version) =>
                                {
                                    newer.insert(id.clone(), found);
                                }
                                Ok(_) => {}
                                Err(problem) => problems.push(problem),
                            }
                        }
                        // When the store could not be reached at all, it is asked again next time.
                        let mut kept = library::ExtensionsOn::load(&path);
                        if problems.len() < asked.len() {
                            kept.checked(now, newer.clone());
                            kept.save(&path)?;
                        }
                        Ok(
                            json!({"newer":newer,"checked":asked.len(),"problems":problems,"schedule":schedule_json(&kept)}),
                        )
                    });
                    Ok(json!({"due":true,"job":job}))
                }
                // An extension file a person chose (.crx or .zip), or a folder: checked and described.
                "extension_prepare" => {
                    use linxterm_core::crx;
                    let path = PathBuf::from(value["path"].as_str().unwrap_or(""));
                    let staging = self
                        .browser_library_path()?
                        .with_file_name("browser-extension-staging");
                    if path.is_dir() {
                        let (manifest, _) = crx::read_manifest(&path)?;
                        return Ok(json!({"folder":path.to_string_lossy(),"id":null,
                            "signed":false,"from_store":false,"name":manifest.name,"version":manifest.version,
                            "description":manifest.description,"asks":manifest.asks,"popup":manifest.popup}));
                    }
                    let size = std::fs::metadata(&path)
                        .map_err(|_| "That file cannot be read.".to_string())?
                        .len();
                    if size > crx::MOST_CRX_BYTES as u64 {
                        return Err("The extension file is larger than 128 MiB.".into());
                    }
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let prepared = crx::prepare(&bytes, &staging, &publishers(), false, None)?;
                    Ok(prepared_json(&prepared))
                }
                // From a Chrome Web Store link or id: fetched and checked away from the window.
                "extension_fetch" => {
                    let id = linxterm_core::crx::store_id(value["link"].as_str().unwrap_or(""))
                        .ok_or(
                            "Paste a link to an extension in the Chrome Web Store, or its id.",
                        )?;
                    let chrome = value["chrome"].as_str().unwrap_or("").to_string();
                    let staging = self
                        .browser_library_path()?
                        .with_file_name("browser-extension-staging");
                    let job = start_job(move || {
                        fetch_from_store(&id, &chrome, &staging).map(|p| prepared_json(&p))
                    });
                    Ok(json!({"job":job}))
                }
                // Newer versions of the extensions that came from the store, each checked, with what
                // it would newly be allowed to do.
                "extension_updates" => {
                    use linxterm_core::crx;
                    let library = self.browser_library_path()?;
                    let staging = library.with_file_name("browser-extension-staging");
                    let saved = library::ExtensionsOn::load(
                        &library.with_file_name("browser-extensions.json"),
                    );
                    let chrome = value["chrome"].as_str().unwrap_or("").to_string();
                    let installed: Vec<(String, String, PathBuf)> = value["installed"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|e| {
                                    Some((
                                        e["id"].as_str()?.to_string(),
                                        e["name"].as_str().unwrap_or("").to_string(),
                                        PathBuf::from(e["path"].as_str()?),
                                    ))
                                })
                                .take(100)
                                .collect()
                        })
                        .unwrap_or_default();
                    let job = start_job(move || {
                        let mut updates = Vec::new();
                        let mut problems = Vec::new();
                        let mut checked = 0;
                        for (id, name, path) in installed {
                            let Some(source) = saved.sources.get(&id).filter(|s| s.store) else {
                                continue;
                            };
                            checked += 1;
                            let answer = (|| -> Result<Option<Value>, String> {
                                let xml = linxterm_core::web_fetch::get(
                                    &crx::update_url(&store_base(), &id, &source.version, &chrome),
                                    1 << 20,
                                )?;
                                let crx::Update::New { version, url } =
                                    crx::read_update(&String::from_utf8_lossy(&xml), &id)?
                                else {
                                    return Ok(None);
                                };
                                if !crx::newer(&version, &source.version) {
                                    return Ok(None);
                                }
                                let bytes =
                                    linxterm_core::web_fetch::get(&url, crx::MOST_CRX_BYTES)?;
                                let prepared =
                                    crx::prepare(&bytes, &staging, &publishers(), true, Some(&id))?;
                                let old = crx::read_manifest(&path)
                                    .map(|(m, _)| m.asks)
                                    .unwrap_or_default();
                                let added = crx::new_asks(&old, &prepared.manifest.asks);
                                Ok(Some(json!({"id":id,"name":name,"from":source.version,
                                    "to":prepared.manifest.version,"prepared":prepared_json(&prepared),"added":added})))
                            })();
                            match answer {
                                Ok(Some(update)) => updates.push(update),
                                Ok(None) => {}
                                Err(problem) => problems.push(format!("{name}: {problem}")),
                            }
                        }
                        Ok(json!({"updates":updates,"problems":problems,"checked":checked}))
                    });
                    Ok(json!({"job":job}))
                }
                "extension_job" => {
                    let job = value["job"].as_u64().ok_or("Choose a job.")?;
                    let mut jobs = extension_jobs().lock().map_err(|e| e.to_string())?;
                    match jobs.get(&job) {
                        None => Err("No such job.".into()),
                        Some(None) => Ok(json!({"done":false})),
                        Some(Some(_)) => match jobs.remove(&job).flatten() {
                            Some(Ok(result)) => Ok(json!({"done":true,"result":result})),
                            Some(Err(problem)) => Ok(json!({"done":true,"problem":problem})),
                            None => Err("No such job.".into()),
                        },
                    }
                }
                // A checked extension's folder, once the engine has its own copy or it was not wanted.
                "extension_discard" => {
                    let staging = self
                        .browser_library_path()?
                        .with_file_name("browser-extension-staging");
                    let folder = PathBuf::from(value["folder"].as_str().unwrap_or(""));
                    if folder.parent() == Some(staging.as_path())
                        && folder
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("ext-"))
                    {
                        let _ = std::fs::remove_dir_all(&folder);
                    }
                    Ok(json!({}))
                }
                "extension_source" => {
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let mut saved = library::ExtensionsOn::load(&path);
                    let id = value["id"].as_str().unwrap_or("");
                    let source = (value["remove"] != true).then(|| library::ExtensionSource {
                        store: value["store"] == true,
                        version: value["version"].as_str().unwrap_or("").to_string(),
                    });
                    saved.set_source(id, source)?;
                    saved.save(&path)?;
                    Ok(json!({"sources":saved.sources,"schedule":schedule_json(&saved)}))
                }
                // The icon an extension shows on its button, from its manifest.
                "extension_icon" => {
                    let path = PathBuf::from(value["path"].as_str().unwrap_or(""));
                    let icon = linxterm_core::crx::read_manifest(&path)
                        .ok()
                        .and_then(|(m, _)| m.icon)
                        .map(|icon| super::theme_bridge::file_url(&path.join(icon)))
                        .unwrap_or_default();
                    Ok(json!({"icon":icon}))
                }
                "extension_set" => {
                    let path = self
                        .browser_library_path()?
                        .with_file_name("browser-extensions.json");
                    let mut saved = linxterm_core::browser_library::ExtensionsOn::load(&path);
                    if saved.set(value["id"].as_str().unwrap_or(""), value["on"] == true)? {
                        saved.save(&path)?;
                    }
                    Ok(json!({"on":saved.on}))
                }
                "extensions_state" => {
                    let names: Vec<String> = value["names"]
                        .as_array()
                        .map(|names| {
                            names
                                .iter()
                                .filter_map(|n| n.as_str())
                                .take(100)
                                .map(|n| n.chars().filter(|c| !c.is_control()).take(80).collect())
                                .collect()
                        })
                        .unwrap_or_default();
                    self.as_mut().rust_mut().browser.extensions = names;
                    Ok(json!({}))
                }
                "favorite_state" => {
                    let path = self.browser_library_path()?;
                    Ok(json!(
                        Library::load(&path).is_favorite(value["url"].as_str().unwrap_or(""))
                    ))
                }
                "favorite_toggle" => {
                    let path = self.browser_library_path()?;
                    let mut saved = Library::load(&path);
                    let now = saved.toggle_favorite(
                        value["url"].as_str().unwrap_or(""),
                        value["title"].as_str().unwrap_or(""),
                    )?;
                    saved.save(&path)?;
                    Ok(json!({"favorite":now}))
                }
                "favorite_remove" => {
                    let path = self.browser_library_path()?;
                    let mut saved = Library::load(&path);
                    saved.remove_favorite(value["url"].as_str().unwrap_or(""));
                    saved.save(&path)?;
                    Ok(json!({}))
                }
                // For the address bar, as it is typed in. A session that keeps no history is offered
                // favorites only.
                "suggest" => {
                    let history = self.browser_keeps_history(tab()?);
                    let typed = value["text"].as_str().unwrap_or("");
                    let saved = self.as_mut().browser_library()?;
                    Ok(json!(saved.suggest(typed, history, 8, unix_now())))
                }
                "history_remove" => {
                    let path = self.browser_library_path()?;
                    let mut saved = Library::load(&path);
                    saved.remove_visit(value["url"].as_str().unwrap_or(""));
                    saved.save(&path)?;
                    Ok(json!({}))
                }
                "history_clear" => {
                    let path = self.browser_library_path()?;
                    let mut saved = Library::load(&path);
                    saved.clear_history();
                    saved.save(&path)?;
                    Ok(json!({}))
                }
                // A session set to keep no history leaves no trace of its pages.
                "page_visited" => {
                    if self.browser_keeps_history(tab()?) {
                        let path = self.browser_library_path()?;
                        let mut saved = Library::load(&path);
                        saved.record(
                            value["url"].as_str().unwrap_or(""),
                            value["title"].as_str().unwrap_or(""),
                            unix_now(),
                        );
                        saved.save(&path)?;
                    }
                    Ok(json!({}))
                }
                "chrome_profiles" => {
                    let root = chrome_root().ok_or("This computer's home folder is not known.")?;
                    Ok(json!({"profiles":library::chrome_profiles(&root)}))
                }
                "chrome_import" => {
                    let root = chrome_root().ok_or("This computer's home folder is not known.")?;
                    let folder = value["folder"].as_str().unwrap_or("");
                    if !library::chrome_profiles(&root)
                        .iter()
                        .any(|p| p.folder == folder)
                    {
                        return Err("Choose a Chrome profile.".into());
                    }
                    let path = self.browser_library_path()?;
                    let mut saved = Library::load(&path);
                    let scratch = staging_root(self.rust().path.as_deref())
                        .ok_or("LinXTerm has no data folder.")?;
                    let done = library::import_chrome(
                        &mut saved,
                        &root.join(folder),
                        value["favorites"].as_bool().unwrap_or(false),
                        value["history"].as_bool().unwrap_or(false),
                        &scratch,
                    )?;
                    saved.save(&path)?;
                    Ok(json!(done))
                }
                "begin" => {
                    let root = staging_root(self.rust().path.as_deref())
                        .ok_or("LinXTerm has no data folder to hold downloads.")?;
                    let mut owner = self.as_mut().rust_mut();
                    if !owner.browser.swept {
                        owner.browser.swept = true;
                        browser::sweep(&root, browser::STALE_STAGING);
                    }
                    let item = owner.browser.downloads.begin(
                        &root,
                        value["name"].as_str().unwrap_or(""),
                        value["source"].as_str().unwrap_or(""),
                    )?;
                    Ok(json!({"download":item.id,"name":item.name,
                        "directory":item.staged.parent().map(|p| p.to_string_lossy().to_string())}))
                }
                "progress" => {
                    self.as_mut().rust_mut().browser.downloads.progress(
                        download()?,
                        value["received"].as_u64().unwrap_or(0),
                        value["total"].as_u64(),
                    )?;
                    Ok(json!({}))
                }
                "fetched" => {
                    self.as_mut().rust_mut().browser.downloads.fetched(
                        download()?,
                        value["ok"].as_bool().unwrap_or(false),
                        value["message"].as_str().unwrap_or(""),
                    )?;
                    Ok(json!({}))
                }
                "choose" => {
                    self.as_mut().browser_choose(download()?, &value["place"])?;
                    Ok(json!({}))
                }
                "choose_again" => {
                    self.as_mut()
                        .rust_mut()
                        .browser
                        .downloads
                        .choose_again(download()?)?;
                    Ok(json!({}))
                }
                "discard" => {
                    self.as_mut()
                        .rust_mut()
                        .browser
                        .downloads
                        .discard(download()?)?;
                    Ok(json!({}))
                }
                "clear" => {
                    self.as_mut().rust_mut().browser.downloads.clear_finished();
                    Ok(json!({}))
                }
                "shutdown" => {
                    self.as_mut().rust_mut().chrome.shut_down();
                    self.as_mut().rust_mut().browser.downloads.shut_down();
                    Ok(json!({}))
                }
                "status" => {
                    self.as_mut().browser_advance();
                    let downloads = self.rust().browser.downloads.view();
                    let waiting = downloads.iter().any(|d| d.stage == Stage::Choosing);
                    let targets = if waiting || !downloads.is_empty() {
                        self.browser_targets()
                    } else {
                        Vec::new()
                    };
                    Ok(json!({"downloads":downloads,"targets":targets,
                        "idle":self.rust().browser.downloads.is_idle()}))
                }
                chrome if chrome.starts_with("chrome_") => {
                    self.as_mut().chrome_action(chrome, &value)
                }
                _ => Err("Unknown browser action.".into()),
            }
        })();
        QString::from(
            match result {
                Ok(value) => json!({"ok":true,"value":value}).to_string(),
                Err(error) => json!({"ok":false,"error":error}).to_string(),
            }
            .as_str(),
        )
    }
}
