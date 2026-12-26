//! Approved workspace changes an agent asks the window to make: opening a saved session, closing
//! or reconnecting a tab, saving or opening a named layout, running a saved macro on a tab,
//! starting or stopping a saved tunnel, running or stopping a report, saving or deleting a saved
//! session or macro, running ping, trace route or Wake on LAN, and connecting, disconnecting or
//! forwarding a port through a saved VPN; arranging the window's panes, tabs and
//! tab groups, and starting or stopping a local server or the X server; starting or stopping a trace;
//! naming a tab, and saving or deleting a report, a set of highlighting or the editor's own languages. The window carries each one out, so sign-in and host-key
//! questions, and a VPN's password, stay where a person answers them.
use super::*;
use linxterm_core::{
    agent_bridge::Profile,
    approvals::{self, Decision, Gate, Verdict},
    layout::NamedLayouts,
    session_words,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    OpenSession,
    CloseTab,
    ReconnectTab,
    OpenLayout,
    SaveLayout,
    DeleteLayout,
    BrowserNavigate,
    BrowserBack,
    BrowserForward,
    BrowserReload,
    BrowserNewPage,
    BrowserSelectPage,
    BrowserClosePage,
    BrowserReadText,
    BrowserReadControls,
    BrowserSendDownload,
    BrowserScreenshot,
    BrowserClick,
    BrowserDoubleClick,
    BrowserMove,
    BrowserScroll,
    BrowserType,
    BrowserKey,
    RunMacro,
    StopMacro,
    StartTunnel,
    StopTunnel,
    RunReport,
    StopReport,
    SaveSession,
    DeleteSession,
    SaveMacro,
    DeleteMacro,
    SaveReport,
    DeleteReport,
    SaveHighlighting,
    DeleteHighlighting,
    SaveEditorLanguages,
    Ping,
    TraceRoute,
    WakeOnLan,
    VpnConnect,
    VpnDisconnect,
    VpnForward,
    VpnUnforward,
    ArrangePanes,
    SelectTab,
    MoveTab,
    NameTab,
    GroupTabs,
    UngroupTabs,
    StartServer,
    StopServer,
    StartXServer,
    StopXServer,
    StartTrace,
    StopTrace,
}

impl Action {
    /// What the result calls the id of what was saved or deleted.
    fn saved_id(self) -> &'static str {
        match self {
            Self::SaveSession | Self::DeleteSession => "session_id",
            Self::SaveReport | Self::DeleteReport => "report_id",
            Self::SaveHighlighting | Self::DeleteHighlighting => "highlighting_id",
            Self::SaveEditorLanguages => "saved",
            _ => "macro_id",
        }
    }
    /// Changes to what is saved, which LinXTerm makes itself once a person agrees.
    fn saves(self) -> bool {
        matches!(
            self,
            Self::SaveSession
                | Self::DeleteSession
                | Self::SaveMacro
                | Self::DeleteMacro
                | Self::SaveReport
                | Self::DeleteReport
                | Self::SaveHighlighting
                | Self::DeleteHighlighting
                | Self::SaveEditorLanguages
        )
    }
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tab_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    download_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ticks: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_height: Option<u32>,
    /// The part of an earlier screenshot to enlarge, from x and y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
    /// A numbered control, instead of x and y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    control: Option<u32>,
    /// What is drawn on a screenshot: none, grid or marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    overlay: Option<String>,
    /// False leaves the agent's pointer out of a screenshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    macro_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    report_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    for_seconds: Option<u64>,
    /// A saved session as the session file keeps it: connection details, never a password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<Value>,
    #[serde(default, rename = "macro", skip_serializing_if = "Option::is_none")]
    macro_value: Option<Value>,
    /// A report as read_gui_reports shows it, but for its schedule and where its alerts go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    report: Option<Value>,
    /// One set of words and patterns coloured in terminals, as read_gui_tools shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    highlighting: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    highlighting_id: Option<String>,
    /// The person's own file of the editor's languages, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    editor_languages: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vpn_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_port: Option<u16>,
    /// A window's panes: single, side, stacked or grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<String>,
    /// Where a tab moves: "new", "main" or a window from read_gui_workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tab_ids: Option<Vec<String>>,
    /// A local server: http, tftp or ftp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    everyone: Option<bool>,
}

pub(super) struct HeldWorkspace {
    request: Request,
    profile: Profile,
    expires: Instant,
}

/// Waiting for the window's next look, and what it reported afterwards.
pub(super) struct WorkspaceCommands {
    next: u64,
    queued: Vec<(u64, Request, Profile)>,
    /// Taken by the window and not reported yet: some wait on the page.
    running: std::collections::BTreeSet<u64>,
    finished: BTreeMap<u64, Value>,
}

impl Default for WorkspaceCommands {
    fn default() -> Self {
        Self {
            next: 1,
            queued: Vec::new(),
            running: Default::default(),
            finished: BTreeMap::new(),
        }
    }
}

const REMEMBERED_RESULTS: usize = 32;

/// The session an agent asks to save, with a new id when it has none.
fn requested_session(request: &Request, store: &SessionStore) -> Result<Session, String> {
    let mut value = request
        .session
        .clone()
        .ok_or("Choose the session to save, as list_sessions returns it.")?;
    if let Some(fields) = value.as_object_mut() {
        fields.entry("id").or_insert(json!(""));
        fields.entry("folder").or_insert(json!(""));
    }
    let mut session: Session =
        serde_json::from_value(value).map_err(|e| format!("Check the session: {e}"))?;
    if session.id.trim().is_empty() {
        session.id = store.next_id();
    }
    session.validate()?;
    Ok(session)
}

fn requested_macro(
    request: &Request,
    saved: &linxterm_core::workspace::WorkspaceStore,
) -> Result<linxterm_core::workspace::TerminalMacro, String> {
    let mut value = request
        .macro_value
        .clone()
        .ok_or("Choose the macro to save: its name and steps.")?;
    if let Some(fields) = value.as_object_mut() {
        fields.entry("id").or_insert(json!(""));
        fields.entry("hotkey").or_insert(json!(""));
    }
    let mut item: linxterm_core::workspace::TerminalMacro =
        serde_json::from_value(value).map_err(|e| format!("Check the macro: {e}"))?;
    if item.id.trim().is_empty() {
        item.id = saved.next_macro_id();
    }
    item.validate()?;
    Ok(item)
}

/// The set of highlighting an agent asks to save, with an id made from its name when it has none.
fn requested_highlighting(
    request: &Request,
    kept: &linxterm_core::highlight::Highlighting,
) -> Result<linxterm_core::highlight::RuleSet, String> {
    let mut value = request
        .highlighting
        .clone()
        .ok_or("Choose the set to save: its name and rules, as read_gui_tools shows one.")?;
    if let Some(fields) = value.as_object_mut() {
        fields.entry("id").or_insert(json!(""));
        fields.entry("on").or_insert(json!(true));
    }
    let mut set: linxterm_core::highlight::RuleSet =
        serde_json::from_value(value).map_err(|e| format!("Check the set: {e}"))?;
    if set.id.trim().is_empty() {
        set.id = (1..)
            .map(|n| format!("agent-{n}"))
            .find(|id| !kept.sets.iter().any(|s| s.id == *id))
            .unwrap_or_default();
    }
    Ok(set)
}

fn with_highlighting(
    kept: &linxterm_core::highlight::Highlighting,
    set: linxterm_core::highlight::RuleSet,
) -> Result<linxterm_core::highlight::Highlighting, String> {
    let mut all = kept.clone();
    match all.sets.iter_mut().find(|s| s.id == set.id) {
        Some(before) => *before = set,
        None => all.sets.push(set),
    }
    all.validate()?;
    Ok(all)
}

/// Where a session connects, for a person to read: the account, host and port.
fn session_place(session: &Session) -> String {
    let settings = serde_json::to_value(&session.settings).unwrap_or_default();
    let user = settings["username"].as_str().unwrap_or_default();
    let at = if user.is_empty() {
        String::new()
    } else {
        format!("{user}@")
    };
    format!("{at}{}:{}", session.host, session.port)
}

/// The servers an agent may ask to start: those that need no account a person sets.
const AGENT_SERVERS: [(&str, &str); 3] = [("http", "HTTP"), ("tftp", "TFTP"), ("ftp", "FTP")];

fn server_name(kind: &str) -> Option<&'static str> {
    AGENT_SERVERS
        .iter()
        .chain([("ssh", "SSH"), ("telnet", "Telnet")].iter())
        .find(|(k, _)| *k == kind)
        .map(|(_, name)| *name)
}

fn layout_name(request: &Request) -> Result<&str, String> {
    request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty() && n.chars().count() <= 80)
        .ok_or_else(|| "Choose a layout name of up to 80 characters.".to_string())
}

impl qobject::SessionManager {
    pub(super) fn prune_agent_workspace(mut self: Pin<&mut Self>) {
        let mut owner = self.as_mut().rust_mut();
        let owner = &mut *owner;
        owner.agent_state.workspace_held.retain(|id, held| {
            owner.agent_state.profile.as_ref() == Some(&held.profile)
                && Instant::now() < held.expires
                && matches!(
                    owner.live.approvals.status(*id),
                    Some("waiting" | "approved")
                )
        });
    }

    /// The window's saved sessions as the session file keeps them, for an agent to change and
    /// save back. Connection details only: passwords and keys' contents are never in this file.
    pub(super) fn saved_list(&self) -> Result<Value, String> {
        if self.rust().live.desktop_permission().is_none() {
            return Err("Enable global agent access in the window.".into());
        }
        let sessions: Vec<Value> = self
            .rust()
            .store
            .sessions
            .iter()
            .filter_map(|s| serde_json::to_value(s).ok())
            .collect();
        Ok(json!({"sessions":sessions,
            "next":"Change one and save it with edit_gui_saved action save_session; omit id for a new one. Macros are listed with read_gui_tools."}))
    }

    fn workspace_profile(&self) -> Result<Profile, String> {
        self.rust()
            .agent_state
            .profile
            .as_ref()
            .filter(|p| p.enabled && p.input && self.rust().live.desktop_permission() == Some(true))
            .cloned()
            .ok_or_else(|| {
                "Workspace control needs global agent input access in the window.".into()
            })
    }

    fn listed_session(&self, id: &str) -> Result<Session, String> {
        self.rust()
            .store
            .sessions
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| "Choose a saved session from list_sessions.".to_string())
    }

    /// The name of the macro a session's terminal runs once it is signed in.
    fn startup_macro_of(&self, session: &Session) -> Option<&str> {
        let id = session.terminal.startup_macro.as_deref()?;
        self.rust()
            .workspace
            .macros
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.name.as_str())
    }

    fn tab_session(&self, id: &str) -> Result<Option<Session>, String> {
        self.rust()
            .origins
            .get(id)
            .cloned()
            .ok_or_else(|| "Choose an open tab.".to_string())
    }

    /// What a person is asked about, and every connection the request would open.
    fn workspace_target(
        self: Pin<&Self>,
        request: &Request,
    ) -> Result<(String, String, String, Vec<Session>), String> {
        let tab = |r: &Request| {
            r.tab_id
                .clone()
                .ok_or_else(|| "Choose a tab_id.".to_string())
        };
        Ok(match request.action {
            Action::BrowserNavigate
            | Action::BrowserBack
            | Action::BrowserForward
            | Action::BrowserReload
            | Action::BrowserNewPage
            | Action::BrowserSelectPage
            | Action::BrowserClosePage
            | Action::BrowserReadText => {
                let id = tab(request)?;
                let session = self
                    .tab_session(&id)?
                    .filter(|s| matches!(s.settings, Settings::Browser { .. }))
                    .ok_or("Choose an open browser tab.")?;
                let name = session.name.clone();
                match request.action {
                    Action::BrowserNavigate | Action::BrowserNewPage => {
                        let address = linxterm_core::browser::parse_address(
                            request.url.as_deref().unwrap_or(""),
                        )?;
                        let mut target = session;
                        target.host = address.host.clone();
                        (
                            name.clone(),
                            address.host,
                            format!("open {} in browser tab {name}", address.url),
                            vec![target],
                        )
                    }
                    Action::BrowserSelectPage | Action::BrowserClosePage => {
                        if request.page_id.as_deref().unwrap_or("").is_empty() {
                            return Err("Choose a page_id from list_gui_browsers.".into());
                        }
                        (
                            name.clone(),
                            session.host.clone(),
                            format!(
                                "{} a page in browser tab {name}",
                                if request.action == Action::BrowserClosePage {
                                    "close"
                                } else {
                                    "switch to"
                                }
                            ),
                            Vec::new(),
                        )
                    }
                    Action::BrowserReadText => (
                        name.clone(),
                        session.host.clone(),
                        format!("read the text of the page in browser tab {name}"),
                        Vec::new(),
                    ),
                    _ => (
                        name.clone(),
                        session.host.clone(),
                        format!("go back, forward or reload in browser tab {name}"),
                        Vec::new(),
                    ),
                }
            }
            Action::BrowserScreenshot
            | Action::BrowserReadControls
            | Action::BrowserClick
            | Action::BrowserDoubleClick
            | Action::BrowserMove
            | Action::BrowserScroll
            | Action::BrowserType
            | Action::BrowserKey => {
                let id = tab(request)?;
                let mut session = self
                    .tab_session(&id)?
                    .filter(|s| matches!(s.settings, Settings::Browser { .. }))
                    .ok_or("Choose an open browser tab.")?;
                let name = session.name.clone();
                if !matches!(
                    request.action,
                    Action::BrowserScreenshot | Action::BrowserReadControls
                ) && request.frame_id.as_deref().unwrap_or("").is_empty()
                {
                    return Err("Take a screenshot first, and pass its frame_id.".into());
                }
                // Where it points: a place in the screenshot, or a control by its number, which a
                // person is asked about by the name the page gives it.
                let point = || match request.control {
                    Some(_) if request.x.is_some() || request.y.is_some() => {
                        Err("Choose a control, or x and y, not both.".to_string())
                    }
                    Some(control) => self
                        .browser_control_label(
                            &id,
                            request.frame_id.as_deref().unwrap_or(""),
                            control,
                        )
                        .map(|label| format!("control {control}, {label},")),
                    None => request
                        .x
                        .zip(request.y)
                        .map(|(x, y)| format!("{x}, {y}"))
                        .ok_or_else(|| {
                            "Choose a control by its number, or x and y in the screenshot's pixels."
                                .to_string()
                        }),
                };
                // Typed text stays out of this: what a person is asked is also written to the log.
                let what = match request.action {
                    Action::BrowserScreenshot => {
                        let asked = json!({"x":request.x,"y":request.y,"width":request.width,
                            "height":request.height,"overlay":request.overlay});
                        linxterm_core::agent_picture::Overlay::asked(&asked)?;
                        let part = linxterm_core::agent_picture::zoom_asked(&asked)?;
                        if part.is_some() && request.frame_id.as_deref().unwrap_or("").is_empty() {
                            return Err(
                                "To enlarge a part, pass the frame_id of the screenshot it is in."
                                    .into(),
                            );
                        }
                        format!("take a screenshot of the page in browser tab {name}")
                    }
                    Action::BrowserReadControls => {
                        format!(
                            "read the buttons, links and fields of the page in browser tab {name}"
                        )
                    }
                    Action::BrowserClick => {
                        format!("click at {} on the page in browser tab {name}", point()?)
                    }
                    Action::BrowserDoubleClick => {
                        format!(
                            "double-click at {} on the page in browser tab {name}",
                            point()?
                        )
                    }
                    Action::BrowserMove => {
                        format!(
                            "move the pointer to {} on the page in browser tab {name}",
                            point()?
                        )
                    }
                    Action::BrowserScroll => {
                        if request.control.is_some() {
                            return Err("Scroll at x and y. Clicking a control by its number scrolls to it by itself.".into());
                        }
                        let at = point()?;
                        let ticks = request.ticks.unwrap_or(0);
                        if ticks == 0 || ticks.abs() > 20 {
                            return Err("Choose ticks from -20 to 20, and not 0.".into());
                        }
                        format!("scroll the page at {at} in browser tab {name}")
                    }
                    Action::BrowserType => {
                        let count = linxterm_core::browser::check_typed(
                            request.text.as_deref().unwrap_or(""),
                        )?;
                        format!("type {count} characters into the page in browser tab {name}")
                    }
                    _ => {
                        let key = request.key.as_deref().unwrap_or("");
                        linxterm_core::browser::check_key(key)?;
                        format!("press {key} on the page in browser tab {name}")
                    }
                };
                // A site the approval list blocks stays blocked, however an agent reaches it.
                if let Some(page) = self.browser_page_address(&id) {
                    session.host = page.host;
                }
                (name, session.host.clone(), what, vec![session])
            }
            Action::BrowserSendDownload => {
                let id = tab(request)?;
                let (label, ..) = self
                    .rust()
                    .terminals
                    .get(&id)
                    .ok_or("Choose an open tab with a file connection.")?;
                let label = label.clone();
                let folder = request.folder.as_deref().ok_or("Choose a folder.")?;
                let host = self
                    .tab_session(&id)?
                    .map(|s| s.host)
                    .unwrap_or_else(|| "local".into());
                (
                    label.clone(),
                    host,
                    format!(
                        "send browser download {} to {folder} on {label}",
                        request.download_id.ok_or("Choose a download_id.")?
                    ),
                    Vec::new(),
                )
            }
            Action::RunMacro => {
                let id = tab(request)?;
                let wanted = request.macro_id.as_deref().ok_or("Choose a macro_id.")?;
                let item = self
                    .rust()
                    .workspace
                    .macros
                    .iter()
                    .find(|m| m.id == wanted)
                    .cloned()
                    .ok_or("Choose a saved macro from read_gui_tools.")?;
                let (name, host) = self
                    .tab_session(&id)?
                    .map(|s| (s.name, s.host))
                    .unwrap_or_else(|| ("Local shell".into(), "local".into()));
                // What the macro types is held to the approval list like an agent's own lines:
                // a Block rule refuses it before anyone is asked.
                let on = if host == "local" { "localhost" } else { &host };
                let policy = self.rust().live.approvals.policy()?.for_host(Some(on));
                let decision = approvals::decide_macro(&policy, &item.steps);
                if decision.verdict == Verdict::Block {
                    return Err(format!("Refused: {}", decision.reason));
                }
                (
                    name.clone(),
                    host,
                    format!(
                        "run macro {} ({} steps) on tab {name}. It types:\n{}",
                        item.name,
                        item.steps.len(),
                        item.written_out()
                    ),
                    Vec::new(),
                )
            }
            Action::StopMacro => {
                if self.rust().playing_target.is_empty() {
                    return Err("No macro is running.".into());
                }
                (
                    "Macro".into(),
                    "local".into(),
                    "stop the macro that is running".into(),
                    Vec::new(),
                )
            }
            Action::StartTunnel | Action::StopTunnel => {
                let id = request
                    .session_id
                    .as_deref()
                    .ok_or("Choose a session_id.")?;
                let session = self.listed_session(id)?;
                let wanted = request.name.as_deref().ok_or("Choose the tunnel's name.")?;
                let tunnel = session
                    .tunnels
                    .iter()
                    .find(|t| t.name == wanted)
                    .cloned()
                    .ok_or("Choose a saved tunnel from read_gui_tools.")?;
                let starting = request.action == Action::StartTunnel;
                if starting {
                    // A tunnel the approval list blocks on this host stays blocked.
                    let kind = serde_json::to_value(&tunnel.forward)
                        .ok()
                        .and_then(|v| v["kind"].as_str().map(str::to_string))
                        .unwrap_or_default();
                    let policy = self.rust().live.approvals.policy()?;
                    let decision = approvals::decide_tunnel(&policy, &kind, &session.host);
                    if decision.verdict == Verdict::Block {
                        return Err(format!("Refused: {}", decision.reason));
                    }
                }
                let what = if starting {
                    format!(
                        "start tunnel {} on {}{}",
                        tunnel.name,
                        session.name,
                        if tunnel.forward.external() {
                            " (other computers can use it)"
                        } else {
                            ""
                        }
                    )
                } else {
                    format!("stop tunnel {} on {}", tunnel.name, session.name)
                };
                let host = session.host.clone();
                (
                    session.name.clone(),
                    host,
                    what,
                    if starting { vec![session] } else { Vec::new() },
                )
            }
            Action::RunReport | Action::StopReport => {
                let wanted = request.report_id.as_deref().ok_or("Choose a report_id.")?;
                let saved = match &self.rust().reports.saved {
                    Some(saved) => saved.clone(),
                    None => linxterm_core::reports::Saved::load(&self.reports_path()?)?,
                };
                let report = saved
                    .reports
                    .iter()
                    .find(|r| r.id == wanted)
                    .cloned()
                    .ok_or("Choose a report from read_gui_reports.")?;
                if request.action == Action::StopReport {
                    (
                        format!("Report {}", report.name),
                        "local".into(),
                        format!("stop report {}", report.name),
                        Vec::new(),
                    )
                } else {
                    let lasting = request.for_seconds.unwrap_or(0);
                    if lasting > u64::from(linxterm_core::reports::LONGEST_RUN) {
                        return Err("Run a report for a day at most.".into());
                    }
                    let systems: Vec<Session> = report
                        .systems
                        .iter()
                        .filter_map(|id| self.listed_session(id).ok())
                        .collect();
                    let hosts = systems
                        .iter()
                        .map(|s| s.host.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    (
                        format!("Report {}", report.name),
                        if hosts.is_empty() {
                            "local".into()
                        } else {
                            hosts
                        },
                        if lasting == 0 {
                            format!(
                                "run report {} once ({} systems)",
                                report.name,
                                systems.len()
                            )
                        } else {
                            format!(
                                "run report {} for {} minutes ({} systems)",
                                report.name,
                                lasting.div_ceil(60),
                                systems.len()
                            )
                        },
                        systems,
                    )
                }
            }
            Action::SaveSession => {
                let session = requested_session(request, &self.rust().store)?;
                let mut candidate = self.rust().store.clone();
                let kept = candidate.sessions.iter_mut().find(|s| s.id == session.id);
                let before = kept.map(|kept| std::mem::replace(kept, session.clone()));
                if before.is_none() {
                    candidate.sessions.push(session.clone());
                }
                candidate.validate()?;
                // The one a person knows, and all that would be different about it: a session
                // can run a command, open tunnels, or lose a guard its name does not tell of.
                let shown = before.as_ref().unwrap_or(&session);
                let folder = if shown.folder.is_empty() {
                    String::new()
                } else {
                    format!(" in folder {}", shown.folder)
                };
                let (does, heading, lines) = match &before {
                    None => ("add", "With:", session_words::written_out(&session)),
                    Some(before) => (
                        "change",
                        "What changes:",
                        session_words::changes(before, &session),
                    ),
                };
                let details = match lines.is_empty() {
                    true if before.is_some() => "\nNothing changes.".into(),
                    true => String::new(),
                    false => format!("\n{heading}\n{}", lines.join("\n")),
                };
                (
                    session.name.clone(),
                    session.host.clone(),
                    format!(
                        "{does} saved {} session {} ({}){folder}{details}",
                        shown.settings.protocol_name(),
                        shown.name,
                        session_place(shown)
                    ),
                    vec![session],
                )
            }
            Action::DeleteSession => {
                let id = request
                    .session_id
                    .as_deref()
                    .ok_or("Choose a session_id.")?;
                let session = self.listed_session(id)?;
                if self
                    .rust()
                    .origins
                    .values()
                    .any(|o| o.as_ref().is_some_and(|o| o.id == session.id))
                {
                    return Err("Close the session's tabs before deleting it.".into());
                }
                (
                    session.name.clone(),
                    session.host.clone(),
                    format!(
                        "delete saved {} session {} ({})",
                        session.settings.protocol_name(),
                        session.name,
                        session_place(&session)
                    ),
                    Vec::new(),
                )
            }
            Action::SaveMacro => {
                let item = requested_macro(request, &self.rust().workspace)?;
                // A macro is saved to be run later: a Block rule on what it types refuses it now.
                let policy = self.rust().live.approvals.policy()?;
                let decision = approvals::decide_macro(&policy, &item.steps);
                if decision.verdict == Verdict::Block {
                    return Err(format!("Refused: {}", decision.reason));
                }
                let replacing = self.rust().workspace.macros.iter().any(|m| m.id == item.id);
                let mut candidate = self.rust().workspace.clone();
                candidate.macros.retain(|m| m.id != item.id);
                candidate.macros.push(item.clone());
                candidate.validate()?;
                (
                    format!("Macro {}", item.name),
                    "local".into(),
                    format!(
                        "{} macro {} ({} steps{}). It types:\n{}",
                        if replacing { "change" } else { "add" },
                        item.name,
                        item.steps.len(),
                        if item.hotkey.is_empty() {
                            String::new()
                        } else {
                            format!(", hotkey {}", item.hotkey)
                        },
                        item.written_out()
                    ),
                    Vec::new(),
                )
            }
            Action::DeleteMacro => {
                let wanted = request.macro_id.as_deref().ok_or("Choose a macro_id.")?;
                let item = self
                    .rust()
                    .workspace
                    .macros
                    .iter()
                    .find(|m| m.id == wanted)
                    .cloned()
                    .ok_or("Choose a saved macro from read_gui_tools.")?;
                if self.rust().playback.as_ref().map(|p| p.macro_id()) == Some(item.id.as_str()) {
                    return Err("Stop the macro before deleting it.".into());
                }
                (
                    format!("Macro {}", item.name),
                    "local".into(),
                    format!("delete macro {}", item.name),
                    Vec::new(),
                )
            }
            Action::SaveReport => {
                let (report, old) = self.requested_report(request)?;
                let systems: Vec<Session> = report
                    .systems
                    .iter()
                    .map(|id| self.listed_session(id))
                    .collect::<Result<_, _>>()?;
                let names: Vec<&str> = systems.iter().map(|s| s.name.as_str()).collect();
                (
                    format!("Report {}", report.name),
                    systems
                        .iter()
                        .map(|s| s.host.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    format!(
                        "{} report {}: {} measurements of {} every {} seconds",
                        if old { "change" } else { "add" },
                        report.name,
                        report.metrics.len(),
                        names.join(", "),
                        report.interval
                    ),
                    systems,
                )
            }
            Action::DeleteReport => {
                let report = self.saved_report(request.report_id.as_deref())?;
                (
                    format!("Report {}", report.name),
                    "local".into(),
                    format!("delete report {}", report.name),
                    Vec::new(),
                )
            }
            Action::SaveHighlighting => {
                let kept = &self.rust().workspace.preferences.highlighting;
                let set = requested_highlighting(request, kept)?;
                let changing = kept.sets.iter().any(|s| s.id == set.id);
                with_highlighting(kept, set.clone())?;
                (
                    format!("Highlighting {}", set.name),
                    "local".into(),
                    format!(
                        "{} highlighting {} ({} rules)",
                        if changing { "change" } else { "add" },
                        set.name,
                        set.rules.len()
                    ),
                    Vec::new(),
                )
            }
            Action::DeleteHighlighting => {
                let wanted = request
                    .highlighting_id
                    .as_deref()
                    .ok_or("Choose a highlighting_id.")?;
                let kept = &self.rust().workspace.preferences.highlighting;
                let set = kept
                    .sets
                    .iter()
                    .find(|s| s.id == wanted)
                    .ok_or("Choose a set of highlighting from read_gui_tools.")?;
                (
                    format!("Highlighting {}", set.name),
                    "local".into(),
                    format!("delete highlighting {}", set.name),
                    Vec::new(),
                )
            }
            Action::SaveEditorLanguages => {
                let file = request.editor_languages.as_ref().ok_or(
                    "Give editor_languages, as read_gui_tools shows the person's own file.",
                )?;
                let all = linxterm_core::editor_languages::Languages::with(&file.to_string())?;
                let own: Vec<String> = file["languages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["id"].as_str())
                    .filter_map(|id| all.languages.iter().find(|l| l.id == id))
                    .map(|l| l.name.clone().unwrap_or_else(|| l.id.clone()))
                    .collect();
                (
                    "Editor languages".into(),
                    "local".into(),
                    if own.is_empty() {
                        "change the editor's own file of languages".into()
                    } else {
                        format!("change the editor's languages: {}", own.join(", "))
                    },
                    Vec::new(),
                )
            }
            Action::NameTab => {
                let id = tab(request)?;
                let before = self.tab_label(&id)?;
                let name = request.name.as_deref().unwrap_or("").trim().to_string();
                if name.is_empty() || name.len() > 80 || name.chars().any(char::is_control) {
                    return Err("Name the tab in 1 to 80 printable characters.".into());
                }
                (
                    before.clone(),
                    "local".into(),
                    format!("name tab {before} {name}"),
                    Vec::new(),
                )
            }
            Action::Ping | Action::TraceRoute => {
                let host =
                    linxterm_core::net_tools::checked_host(request.host.as_deref().unwrap_or(""))?;
                let ping = request.action == Action::Ping;
                // A host the approval list blocks stays blocked for these too.
                let policy = self.rust().live.approvals.policy()?;
                let decision = approvals::decide_connection(
                    &policy,
                    if ping { "ping" } else { "traceroute" },
                    &host,
                );
                if decision.verdict == Verdict::Block {
                    return Err(format!("Refused: {}", decision.reason));
                }
                (
                    if ping {
                        format!("Ping {host}")
                    } else {
                        format!("Route to {host}")
                    },
                    host.clone(),
                    if ping {
                        format!("ping {host} in a new tab")
                    } else {
                        format!("trace the route to {host} in a new tab")
                    },
                    Vec::new(),
                )
            }
            Action::WakeOnLan => {
                let mac =
                    linxterm_core::net_tools::parse_mac(request.mac.as_deref().unwrap_or(""))?
                        .map(|b| format!("{b:02x}"))
                        .join(":");
                let target = request.target.as_deref().unwrap_or("").trim().to_string();
                if !target.is_empty() && target.parse::<std::net::Ipv4Addr>().is_err() {
                    return Err(format!(
                        "{target} is not an IPv4 address such as 192.168.1.255."
                    ));
                }
                let port = request.port.unwrap_or(9);
                if port == 0 {
                    return Err("Choose a port, usually 9.".into());
                }
                let place = if target.is_empty() {
                    "every computer on this network".to_string()
                } else {
                    target.clone()
                };
                (
                    "Wake on LAN".into(),
                    if target.is_empty() {
                        "local".into()
                    } else {
                        target
                    },
                    format!("send a Wake on LAN packet for {mac} to {place}, port {port}"),
                    Vec::new(),
                )
            }
            Action::VpnConnect
            | Action::VpnDisconnect
            | Action::VpnForward
            | Action::VpnUnforward => {
                let profile = self.vpn_profile(request.vpn_id.as_deref().unwrap_or(""))?;
                let name = profile.name.clone();
                let what = match request.action {
                    Action::VpnConnect => format!(
                        "open the VPN window to connect {name}, where you type its password"
                    ),
                    Action::VpnDisconnect => format!("disconnect the VPN {name}"),
                    Action::VpnForward => {
                        let target = request.target.as_deref().unwrap_or("").trim();
                        let to = request.target_port.unwrap_or(0);
                        if target.is_empty() || to == 0 {
                            return Err("Choose the target and target_port in the VPN.".into());
                        }
                        let policy = self.rust().live.approvals.policy()?;
                        let decision = approvals::decide_tunnel(&policy, "local", target);
                        if decision.verdict == Verdict::Block {
                            return Err(format!("Refused: {}", decision.reason));
                        }
                        let port = match request.port.unwrap_or(0) {
                            0 => "a free port".to_string(),
                            p => format!("port {p}"),
                        };
                        format!("forward {port} on this computer to {target}:{to} through the VPN {name}")
                    }
                    _ => format!(
                        "close port {} forwarded through the VPN {name}",
                        request.port.ok_or("Choose the forwarded port.")?
                    ),
                };
                (format!("VPN {name}"), profile.address, what, Vec::new())
            }
            Action::ArrangePanes | Action::SelectTab | Action::UngroupTabs => {
                let id = tab(request)?;
                let name = self.tab_label(&id)?;
                let what = match request.action {
                    Action::ArrangePanes => {
                        let shown = match request.layout.as_deref().unwrap_or("") {
                            "single" => "one pane",
                            "side" => "two panes side by side",
                            "stacked" => "two panes, one above the other",
                            "grid" => "four panes",
                            _ => return Err("Choose layout single, side, stacked or grid.".into()),
                        };
                        format!("show the window of tab {name} in {shown}")
                    }
                    Action::SelectTab => format!("bring tab {name} to the front"),
                    _ => {
                        if !self.tab_grouped(&id) {
                            return Err("That tab is in no tab group.".into());
                        }
                        format!("take apart the tab group of tab {name}")
                    }
                };
                ("Window".into(), "local".into(), what, Vec::new())
            }
            Action::MoveTab => {
                let id = tab(request)?;
                let name = self.tab_label(&id)?;
                let window = request.window.as_deref().unwrap_or("");
                let place = match window {
                    "new" => "a new window".to_string(),
                    "main" => "the main window".to_string(),
                    other if self.window_known(other) => format!("window {other}"),
                    _ => {
                        return Err(
                            "Choose window new, main or a window from read_gui_workspace.".into(),
                        )
                    }
                };
                (
                    "Window".into(),
                    "local".into(),
                    format!("move tab {name} to {place}"),
                    Vec::new(),
                )
            }
            Action::GroupTabs => {
                let ids = request.tab_ids.clone().unwrap_or_default();
                let mut unique = ids.clone();
                unique.sort();
                unique.dedup();
                if unique.len() != ids.len() || !(2..=16).contains(&ids.len()) {
                    return Err("Choose 2 to 16 different tab_ids.".into());
                }
                let names = ids
                    .iter()
                    .map(|id| self.tab_label(id))
                    .collect::<Result<Vec<_>, _>>()?;
                if ids.iter().any(|id| self.tab_grouped(id)) {
                    return Err("A tab is in a group already: take that group apart first.".into());
                }
                let group = request.name.as_deref().unwrap_or("").trim();
                if group.chars().count() > 40 {
                    return Err("Name the group in 40 characters at most.".into());
                }
                let named = if group.is_empty() {
                    String::new()
                } else {
                    format!(" as {group}")
                };
                (
                    "Window".into(),
                    "local".into(),
                    format!("group tabs {}{named}", names.join(", ")),
                    Vec::new(),
                )
            }
            Action::StartServer | Action::StopServer => {
                let kind = request.server.as_deref().unwrap_or("");
                let name = server_name(kind).ok_or("Choose server http, tftp or ftp.")?;
                if request.action == Action::StopServer {
                    if !self.rust().local_servers.contains_key(kind) {
                        return Err(format!("The {name} server is not running."));
                    }
                    (
                        format!("{name} server"),
                        "local".into(),
                        format!("stop the {name} server on this computer"),
                        Vec::new(),
                    )
                } else {
                    if !AGENT_SERVERS.iter().any(|(k, _)| *k == kind) {
                        return Err(format!(
                            "The {name} server signs people in with an account and password, which a person sets and starts in the window."
                        ));
                    }
                    if self.rust().local_servers.contains_key(kind) {
                        return Err(format!("The {name} server is already running."));
                    }
                    let folder = request.folder.as_deref().unwrap_or("").trim();
                    let path = std::path::Path::new(folder);
                    if !path.is_absolute() || !path.is_dir() {
                        return Err("Choose a folder on this computer, as a full path.".into());
                    }
                    let port = request.port.unwrap_or(0);
                    if port == 0 {
                        return Err("Choose a port from 1 to 65535.".into());
                    }
                    let reach = if request.everyone == Some(true) {
                        "other computers can reach it"
                    } else {
                        "only this computer can reach it"
                    };
                    (
                        format!("{name} server"),
                        "local".into(),
                        format!(
                            "start the {name} server on port {port}, sharing {folder} read-only; {reach}"
                        ),
                        Vec::new(),
                    )
                }
            }
            // A trace for a problem report: what it holds is the window's to save.
            Action::StartTrace | Action::StopTrace => {
                let recording = linxterm_core::trace::enabled();
                if request.action == Action::StartTrace {
                    if recording {
                        return Err("A trace is recording already.".into());
                    }
                    (
                        "Trace".into(),
                        "local".into(),
                        "start recording a trace of what LinXTerm does, for a problem report; it holds application details only, never passwords, terminal text or names"
                            .into(),
                        Vec::new(),
                    )
                } else {
                    if !recording {
                        return Err("No trace is recording.".into());
                    }
                    (
                        "Trace".into(),
                        "local".into(),
                        "stop the trace and save it in LinXTerm's traces folder".into(),
                        Vec::new(),
                    )
                }
            }
            Action::StartXServer | Action::StopXServer => {
                let running = self.rust().x_server.is_some();
                if request.action == Action::StartXServer {
                    if running {
                        return Err("The X server is running already.".into());
                    }
                    (
                        "X server".into(),
                        "local".into(),
                        "start the X server, for programs on SSH sessions to show windows here"
                            .into(),
                        Vec::new(),
                    )
                } else {
                    if !running {
                        return Err("The X server is not running.".into());
                    }
                    (
                        "X server".into(),
                        "local".into(),
                        "stop the X server".into(),
                        Vec::new(),
                    )
                }
            }
            Action::OpenSession => {
                let id = request
                    .session_id
                    .as_deref()
                    .ok_or("Choose a session_id.")?;
                let session = self.listed_session(id)?;
                (
                    session.name.clone(),
                    session.host.clone(),
                    format!(
                        "open saved {} session {}{}",
                        session.settings.protocol_name(),
                        session.name,
                        session_words::opening(&session, self.startup_macro_of(&session))
                    ),
                    vec![session],
                )
            }
            Action::CloseTab => {
                let id = tab(request)?;
                if self.rust().recording_target.to_string() == id
                    || self.rust().playing_target.to_string() == id
                {
                    return Err("Stop the macro on this tab before closing it.".into());
                }
                let session = self.tab_session(&id)?;
                let (name, host) = session
                    .map(|s| (s.name, s.host))
                    .unwrap_or_else(|| ("Local shell".into(), "local".into()));
                (name.clone(), host, format!("close tab {name}"), Vec::new())
            }
            Action::ReconnectTab => {
                let id = tab(request)?;
                let session = self
                    .tab_session(&id)?
                    .ok_or("Only a saved connection can be reconnected.")?;
                (
                    session.name.clone(),
                    session.host.clone(),
                    format!(
                        "reconnect tab {}{}",
                        session.name,
                        session_words::opening(&session, self.startup_macro_of(&session))
                    ),
                    vec![session],
                )
            }
            Action::OpenLayout => {
                let name = layout_name(request)?;
                let path = self.layout_path()?.with_file_name("layouts.json");
                let layout = NamedLayouts::load(&path)?.get(name)?;
                let sessions: Vec<Session> = layout
                    .windows
                    .iter()
                    .flat_map(|w| &w.tabs)
                    .filter_map(|t| t.session_id.as_deref())
                    .filter_map(|id| self.listed_session(id).ok())
                    .collect();
                let hosts = sessions
                    .iter()
                    .map(|s| s.host.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                (
                    format!("Layout {name}"),
                    if hosts.is_empty() {
                        "local".into()
                    } else {
                        hosts
                    },
                    format!("open layout {name} ({} connections)", sessions.len()),
                    sessions,
                )
            }
            Action::SaveLayout => {
                let name = layout_name(request)?;
                (
                    format!("Layout {name}"),
                    "local".into(),
                    format!("save the open tabs as layout {name}"),
                    Vec::new(),
                )
            }
            Action::DeleteLayout => {
                let name = layout_name(request)?;
                let path = self.layout_path()?.with_file_name("layouts.json");
                NamedLayouts::load(&path)?.get(name)?;
                (
                    format!("Layout {name}"),
                    "local".into(),
                    format!("delete layout {name}"),
                    Vec::new(),
                )
            }
        })
    }

    /// An open tab's name, for what a person is asked.
    fn saved_report(&self, id: Option<&str>) -> Result<linxterm_core::reports::Report, String> {
        let wanted = id.ok_or("Choose a report_id.")?;
        let saved = match &self.rust().reports.saved {
            Some(saved) => saved.clone(),
            None => linxterm_core::reports::Saved::load(&self.reports_path()?)?,
        };
        saved
            .reports
            .into_iter()
            .find(|r| r.id == wanted)
            .ok_or_else(|| "Choose a report from read_gui_reports.".to_string())
    }

    /// The report an agent asks to save, and whether it changes one. A schedule signs in by itself and alerts leave
    /// this computer, so both stay as a person set them.
    fn requested_report(
        &self,
        request: &Request,
    ) -> Result<(linxterm_core::reports::Report, bool), String> {
        let mut value = request
            .report
            .clone()
            .ok_or("Choose the report to save: its name, systems, metrics and interval.")?;
        let fields = value.as_object_mut().ok_or("The report is an object.")?;
        fields.entry("id").or_insert(json!(""));
        let id = fields["id"].as_str().unwrap_or("").to_string();
        let old = if id.is_empty() {
            None
        } else {
            Some(self.saved_report(Some(&id))?)
        };
        for key in ["period", "send_to"] {
            let before = old
                .as_ref()
                .and_then(|o| serde_json::to_value(o).ok())
                .map(|o| o[key].clone())
                .unwrap_or_default();
            match fields.get(key) {
                None if !before.is_null() => {
                    fields.insert(key.into(), before);
                }
                Some(asked) if *asked != before && !asked.is_null() && *asked != json!([]) => {
                    return Err("Leave period and send_to out: a person sets a report's schedule, and where its alerts are sent, in the window.".into());
                }
                Some(_) if before.is_null() => {
                    fields.remove(key);
                }
                Some(_) => {
                    fields.insert(key.into(), before);
                }
                None => {}
            }
        }
        let report: linxterm_core::reports::Report =
            serde_json::from_value(value).map_err(|e| format!("Check the report: {e}"))?;
        report.validate()?;
        if report.widens(old.as_ref()) {
            return Err("This report runs on a schedule: a person adds systems to it, or polls more often, in the window.".into());
        }
        Ok((report, old.is_some()))
    }

    fn tab_label(&self, id: &str) -> Result<String, String> {
        self.rust()
            .terminals
            .get(id)
            .map(|(label, ..)| label.clone())
            .ok_or_else(|| format!("No tab {id} is open: see read_gui_workspace."))
    }

    fn arranged_windows(&self) -> Vec<Value> {
        self.rust().agent_state.arrangement["windows"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn tab_grouped(&self, id: &str) -> bool {
        self.arranged_windows().iter().any(|w| {
            w["groups"].as_array().is_some_and(|groups| {
                groups.iter().any(|g| {
                    g["tab_ids"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|t| t == id))
                })
            })
        })
    }

    fn window_known(&self, key: &str) -> bool {
        self.arranged_windows().iter().any(|w| w["window"] == key)
    }

    fn queue_workspace_command(
        mut self: Pin<&mut Self>,
        request: Request,
        profile: Profile,
    ) -> Value {
        let mut owner = self.as_mut().rust_mut();
        let commands = &mut owner.agent_state.workspace_commands;
        let id = commands.next;
        commands.next += 1;
        commands.queued.push((id, request, profile));
        json!({"queued":true,"command_id":id,"next":"Call control_gui_workspace with action result and this command_id, or watch connection events. Any sign-in appears in the window."})
    }

    pub(super) fn agent_workspace(
        mut self: Pin<&mut Self>,
        operation: &str,
        arguments: &Value,
    ) -> Result<Value, String> {
        if operation == "workspace_result" {
            if self.rust().live.desktop_permission().is_none() {
                return Err("Enable global agent access in the window.".into());
            }
            let id = arguments["command_id"]
                .as_u64()
                .ok_or("Choose a command_id.")?;
            let commands = &self.rust().agent_state.workspace_commands;
            if commands.running.contains(&id)
                || commands.queued.iter().any(|(queued, ..)| *queued == id)
            {
                return Ok(json!({"command_id":id,"state":"queued"}));
            }
            return commands
                .finished
                .get(&id)
                .cloned()
                .ok_or_else(|| "That command is unknown or too old.".to_string());
        }
        let profile = self.workspace_profile()?;
        let request = if operation == "workspace_control_finish" {
            let id = arguments["approval_id"]
                .as_u64()
                .ok_or("Choose an approval request.")?;
            let mut owner = self.as_mut().rust_mut();
            if owner.live.approvals.status(id) != Some("approved") {
                return Err("This request has no current approval.".into());
            }
            let held = owner
                .agent_state
                .workspace_held
                .remove(&id)
                .ok_or("This request expired or was already used.")?;
            if held.profile != profile || Instant::now() >= held.expires {
                return Err("The request expired or the GUI grants changed.".into());
            }
            held.request
        } else {
            serde_json::from_value(arguments.clone())
                .map_err(|_| "Choose an action and the session, tab or layout it applies to.")?
        };
        let (label, host, action, connecting) = self.as_ref().workspace_target(&request)?;
        // A host blocked in the approval list stays blocked, whoever is asked afterwards.
        let policy = self.rust().live.approvals.policy()?;
        // One to be opened is held to it by all that it does, such as the command it runs.
        let opens = matches!(
            request.action,
            Action::OpenSession | Action::ReconnectTab | Action::OpenLayout | Action::SaveSession
        );
        for session in &connecting {
            let protocol = session.settings.protocol_name().to_lowercase();
            let decision = if opens {
                approvals::decide_session(&policy, &protocol, session)
            } else {
                approvals::decide_connection(&policy, &protocol, &session.host)
            };
            if decision.verdict == Verdict::Block {
                return Err(format!("Refused: {}", decision.reason));
            }
        }
        if operation == "workspace_control" {
            if self.rust().agent_state.workspace_held.len() >= 16 {
                return Err("Too many requests are waiting for an answer.".into());
            }
            let decision =
                Decision::requested(false, "Confirm this change to the workspace.".into(), false);
            let mut owner = self.as_mut().rust_mut();
            match owner
                .live
                .approvals
                .request(&label, &host, &action, &decision, false)
            {
                Gate::Go => {}
                Gate::Refused(reason) => return Err(format!("Refused: {reason}")),
                Gate::Waiting { id, reason } => {
                    owner.agent_state.workspace_held.insert(
                        id,
                        HeldWorkspace {
                            request,
                            profile,
                            expires: Instant::now() + Duration::from_secs(180),
                        },
                    );
                    return Ok(json!({"approval":"waiting","approval_id":id,"reason":reason}));
                }
            }
        }
        if request.action.saves() {
            return Ok(self.as_mut().apply_saved_change(request));
        }
        Ok(self.as_mut().queue_workspace_command(request, profile))
    }

    /// Saves the session file, or says why it could not.
    fn persist_or_say(mut self: Pin<&mut Self>, candidate: SessionStore) -> Result<(), String> {
        if self.as_mut().persist(candidate) {
            Ok(())
        } else {
            Err(self.notice().to_string())
        }
    }

    /// Saves or deletes a session or macro that a person agreed to, and reports it as a finished
    /// command, so an agent reads the result the same way as the window's.
    fn apply_saved_change(mut self: Pin<&mut Self>, request: Request) -> Value {
        let outcome = (|| -> Result<(String, Option<String>), String> {
            match request.action {
                Action::SaveSession => {
                    let session = requested_session(&request, &self.rust().store)?;
                    let id = session.id.clone();
                    let mut candidate = self.rust().store.clone();
                    match candidate.sessions.iter_mut().find(|s| s.id == id) {
                        Some(kept) => *kept = session,
                        None => candidate.sessions.push(session),
                    }
                    candidate.validate()?;
                    self.as_mut().persist_or_say(candidate)?;
                    Ok(("Session saved.".into(), Some(id)))
                }
                Action::DeleteSession => {
                    let id = request.session_id.clone().unwrap_or_default();
                    let mut candidate = self.rust().store.clone();
                    let before = candidate.sessions.len();
                    candidate.sessions.retain(|s| s.id != id);
                    if candidate.sessions.len() == before {
                        return Err("That session was already deleted.".into());
                    }
                    self.as_mut().save_without(candidate, &id)?;
                    Ok(("Session deleted.".into(), Some(id)))
                }
                Action::SaveMacro => {
                    let item = requested_macro(&request, &self.rust().workspace)?;
                    let id = item.id.clone();
                    let mut candidate = self.rust().workspace.clone();
                    match candidate.macros.iter_mut().find(|m| m.id == id) {
                        Some(kept) => *kept = item,
                        None => candidate.macros.push(item),
                    }
                    self.as_mut().persist_workspace(candidate)?;
                    Ok(("Macro saved.".into(), Some(id)))
                }
                Action::DeleteMacro => {
                    let id = request.macro_id.clone().unwrap_or_default();
                    let mut candidate = self.rust().workspace.clone();
                    let before = candidate.macros.len();
                    candidate.macros.retain(|m| m.id != id);
                    if candidate.macros.len() == before {
                        return Err("That macro was already deleted.".into());
                    }
                    self.as_mut().persist_workspace(candidate)?;
                    Ok(("Macro deleted.".into(), Some(id)))
                }
                Action::SaveReport => {
                    let (report, _) = self.requested_report(&request)?;
                    let saved = self
                        .as_mut()
                        .reports_action("reports_save", &json!({ "report": report }))?;
                    Ok((
                        "Report saved.".into(),
                        saved["id"].as_str().map(str::to_string),
                    ))
                }
                Action::DeleteReport => {
                    let id = request.report_id.clone().unwrap_or_default();
                    self.as_mut()
                        .reports_action("reports_delete", &json!({ "id": id }))?;
                    Ok(("Report deleted.".into(), Some(id)))
                }
                Action::SaveHighlighting => {
                    let mut candidate = self.rust().workspace.clone();
                    let set =
                        requested_highlighting(&request, &candidate.preferences.highlighting)?;
                    let id = set.id.clone();
                    candidate.preferences.highlighting =
                        with_highlighting(&candidate.preferences.highlighting, set)?;
                    self.as_mut().persist_workspace(candidate)?;
                    Ok(("Highlighting saved.".into(), Some(id)))
                }
                Action::DeleteHighlighting => {
                    let id = request.highlighting_id.clone().unwrap_or_default();
                    let mut candidate = self.rust().workspace.clone();
                    let sets = &mut candidate.preferences.highlighting.sets;
                    let before = sets.len();
                    sets.retain(|s| s.id != id);
                    if sets.len() == before {
                        return Err("That set was already deleted.".into());
                    }
                    self.as_mut().persist_workspace(candidate)?;
                    Ok(("Highlighting deleted.".into(), Some(id)))
                }
                Action::SaveEditorLanguages => {
                    let text = serde_json::to_string_pretty(&request.editor_languages)
                        .map_err(|e| e.to_string())?;
                    self.editor_action("editor_languages_save", &json!({ "text": text }))?;
                    Ok((
                        "Editor languages saved. Files opened from now on use them.".into(),
                        None,
                    ))
                }
                _ => Err("Not a saved change.".into()),
            }
        })();
        let mut owner = self.as_mut().rust_mut();
        let commands = &mut owner.agent_state.workspace_commands;
        let id = commands.next;
        commands.next += 1;
        let mut result = match outcome {
            Ok((message, saved)) => {
                let mut done = json!({"command_id":id,"state":"done","message":message});
                if let Some(saved) = saved {
                    done[request.action.saved_id()] = json!(saved);
                }
                done
            }
            Err(error) => json!({"command_id":id,"state":"failed","message":error}),
        };
        commands.finished.insert(id, result.clone());
        while commands.finished.len() > REMEMBERED_RESULTS {
            let oldest = *commands.finished.keys().next().unwrap();
            commands.finished.remove(&oldest);
        }
        owner
            .live
            .note_workspace_event(json!({"event":"command","result":result.clone()}));
        result["next"] = json!("Saved sessions are listed with edit_gui_saved list_sessions; reports with read_gui_reports; macros, highlighting and editor languages with read_gui_tools.");
        result
    }

    /// The window takes what is due. Requests made under grants since withdrawn are dropped.
    pub(super) fn take_workspace_commands(mut self: Pin<&mut Self>) -> Value {
        let current = self.rust().agent_state.profile.clone();
        let mut owner = self.as_mut().rust_mut();
        let commands = &mut owner.agent_state.workspace_commands;
        let queued = std::mem::take(&mut commands.queued);
        let due: Vec<Value> = queued
            .into_iter()
            .filter(|(_, _, profile)| current.as_ref() == Some(profile))
            .map(|(id, request, _)| {
                commands.running.insert(id);
                let mut value = serde_json::to_value(&request).unwrap_or_else(|_| json!({}));
                value["id"] = json!(id);
                value
            })
            .collect();
        // A tab can close before its page answers, and then nothing ever reports.
        while commands.running.len() > REMEMBERED_RESULTS {
            commands.running.pop_first();
        }
        json!({ "commands": due })
    }

    pub(super) fn finish_workspace_command(mut self: Pin<&mut Self>, a: &Value) {
        let id = a["id"].as_u64().unwrap_or(0);
        let ok = a["ok"].as_bool().unwrap_or(false);
        let mut result = json!({"command_id":id,"state":if ok {"done"} else {"failed"}});
        for key in ["message", "tab_id", "url", "title", "frame_id"] {
            if let Some(text) = a[key].as_str().filter(|t| !t.is_empty()) {
                result[key] = json!(text);
            }
        }
        // Page text is whatever the site chose to send, so it is bounded and marked.
        if let Some(text) = a["text"].as_str() {
            let bounded: String = text
                .chars()
                .take(super::browser_bridge::MOST_PAGE_TEXT)
                .collect();
            result["truncated"] = json!(bounded.len() < text.len());
            result["text"] = json!(bounded);
            result["untrusted"] = json!(true);
        }
        // What was numbered, what a click hit and where the pointer is: the names are the site's.
        for key in [
            "controls",
            "clipped",
            "other_sites",
            "pointer",
            "hit",
            "scrolled",
        ] {
            if !a[key].is_null() {
                result[key] = match a[key].as_str() {
                    Some(text) => json!(linxterm_core::browser::page_words(text, 160)),
                    None => a[key].clone(),
                };
                result["untrusted"] = json!(true);
            }
        }
        // A screenshot is whatever the site drew. Only the newest is kept to be collected.
        let image = a["image_data"].as_str().filter(|d| !d.is_empty());
        if image.is_some() {
            for key in [
                "image_width",
                "image_height",
                "page_width",
                "page_height",
                "window_active",
            ] {
                result[key] = a[key].clone();
            }
            result["untrusted"] = json!(true);
        }
        let event = result.clone();
        if let Some(data) = image {
            result["image_data"] = json!(data);
        }
        let mut owner = self.as_mut().rust_mut();
        let commands = &mut owner.agent_state.workspace_commands;
        if image.is_some() {
            for earlier in commands.finished.values_mut() {
                if let Some(fields) = earlier.as_object_mut() {
                    fields.remove("image_data");
                }
            }
        }
        commands.running.remove(&id);
        commands.finished.insert(id, result);
        while commands.finished.len() > REMEMBERED_RESULTS {
            let oldest = *commands.finished.keys().next().unwrap();
            commands.finished.remove(&oldest);
        }
        owner
            .live
            .note_workspace_event(json!({"event":"command","result":event}));
    }
}
