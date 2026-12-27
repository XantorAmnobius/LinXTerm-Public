#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        fn initialize_rdp_images(engine: Pin<&mut QQmlApplicationEngine>);
        include!("vnc_display.h");
        fn initialize_vnc_images(engine: Pin<&mut QQmlApplicationEngine>);
        include!("native_glass.h");
        fn initialize_glass_images(engine: Pin<&mut QQmlApplicationEngine>);
        include!("syntax_highlight.h");
        fn initialize_highlighting();
        include!("terminal_grid.h");
        fn initialize_terminal_grid();
        include!("fun_surface.h");
        fn initialize_fun_surface();
        include!("dialog_keys.h");
        fn initialize_dialog_keys();
        include!("pointer_dot.h");
        fn initialize_pointer_dot();
        include!("browser_blocker.h");
        fn initialize_browser_blocker();
        include!("cxx-qt-lib/qguiapplication.h");
        type QGuiApplication = cxx_qt_lib::QGuiApplication;
        include!("app_start.h");
        fn new_gui_application_native() -> UniquePtr<QGuiApplication>;
        include!("app_branding.h");
        fn initialize_branding();
        fn qt_runtime_version() -> QString;
        fn enable_browser_engine(found: bool, folder: &QString) -> bool;
        fn ui_font_catalog() -> QString;
        fn apply_ui_font(preferences: &QString);
        fn apply_drawing(choice: &QString);
        fn add_browser_flags(flags: &QString);
        fn drawing_status() -> QString;
        fn default_download_url(name: &QString) -> QString;
        include!("rdp_native.h");
        fn native_rdp_action(command: &QString, payload: &QString, password: &QString) -> QString;
        include!("window_tools.h");
        include!("app_clipboard.h");
        fn set_plain_clipboard(text: &QString) -> bool;
        include!("app_idle.h");
        fn app_idle_seconds() -> f64;
        include!("app_trace.h");
        fn set_qt_trace(on: bool) -> bool;
        fn take_qt_messages() -> QString;
        fn trace_system() -> QString;
        include!("browser_page.h");
        fn teardown_may_crash() -> bool;
        fn local_time_stamp() -> QString;
        fn linxterm_window_info(name: &QString) -> QString;
        fn browser_page_call(window: &QString, request: &QString) -> QString;
        include!("chrome_native.h");
        fn chrome_native_action(command: &QString, payload: &QString) -> QString;
        fn chrome_notes(png: &QString, notes: &QString) -> QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, sessions_json)]
        #[qproperty(QString, features_json)]
        #[qproperty(QString, app_version)]
        #[qproperty(bool, from_store)]
        #[qproperty(QString, notice)]
        #[qproperty(QString, terminals_json)]
        #[qproperty(QString, terminal_json)]
        #[qproperty(QString, workspace_json)]
        #[qproperty(QString, recording_target)]
        #[qproperty(QString, playing_target)]
        #[qproperty(QString, macro_status)]
        type SessionManager = super::SessionManagerRust;

        #[qinvokable]
        fn agent_action(self: Pin<&mut Self>, command: &QString, payload: &QString) -> QString;
        #[qinvokable]
        fn prompt_action(self: &Self, command: &QString, payload: &QString) -> QString;
        #[qinvokable]
        fn browser_action(self: Pin<&mut Self>, command: &QString, payload: &QString) -> QString;
        #[qinvokable]
        fn load(self: Pin<&mut Self>);
        #[qinvokable]
        fn save_session(
            self: Pin<&mut Self>,
            name: &QString,
            host: &QString,
            port: i32,
            username: &QString,
            protocol: &QString,
            details: &QString,
        ) -> bool;
        #[qinvokable]
        fn remove_session(self: Pin<&mut Self>, id: &QString);
        #[qinvokable]
        fn open_terminal(self: Pin<&mut Self>, id: &QString) -> QString;
        #[qinvokable]
        fn close_terminal(self: Pin<&mut Self>, id: &QString);
        #[qinvokable]
        fn terminal_input(self: Pin<&mut Self>, id: &QString, text: &QString, paste: bool);
        #[qinvokable]
        fn scroll_terminal(self: Pin<&mut Self>, id: &QString, lines: i32);
        #[qinvokable]
        fn session_rows(self: &Self, collapsed: &QString, query: &QString) -> QString;
        #[qinvokable]
        fn session_folders(self: &Self) -> QString;
        #[qinvokable]
        fn terminal_key_sequence(
            self: &Self,
            key: i32,
            modifiers: i32,
            text: &QString,
            modes: &QString,
        ) -> QString;
        #[qinvokable]
        fn terminal_mouse(
            self: Pin<&mut Self>,
            id: &QString,
            action: i32,
            button: i32,
            column: i32,
            row: i32,
            modifiers: i32,
        );
        #[qinvokable]
        fn terminal_focus(self: Pin<&mut Self>, id: &QString, focused: bool);
        #[qinvokable]
        fn terminal_wheel(
            self: Pin<&mut Self>,
            id: &QString,
            up: bool,
            column: i32,
            row: i32,
            modifiers: i32,
            report: bool,
        );
        #[qinvokable]
        fn close_all_terminals(self: Pin<&mut Self>);
        #[qinvokable]
        fn copy_plain(self: &Self, text: &QString) -> bool;
        #[qinvokable]
        fn local_file_path(self: &Self, url: &QString) -> QString;
        #[qinvokable]
        fn download_file_url(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn file_icon(self: &Self, name: &QString, kind: &QString, access: &QString) -> QString;
        #[qinvokable]
        fn action(self: Pin<&mut Self>, name: &QString, payload: &QString) -> QString;
        #[qinvokable]
        fn macro_tick(self: Pin<&mut Self>);
        #[qinvokable]
        fn ssh_action(
            self: Pin<&mut Self>,
            command: &QString,
            payload: &QString,
            secret: &QString,
        ) -> QString;
        #[qinvokable]
        fn sftp_action(
            self: Pin<&mut Self>,
            command: &QString,
            payload: &QString,
            secret: &QString,
        ) -> QString;
        #[qinvokable]
        fn rdp_action(
            self: Pin<&mut Self>,
            command: &QString,
            payload: &QString,
            password: &QString,
        ) -> QString;
        #[qinvokable]
        fn terminal_broadcast(
            self: Pin<&mut Self>,
            ids: &QString,
            text: &QString,
            paste: bool,
        ) -> QString;
        #[qinvokable]
        fn terminal_frame(
            self: Pin<&mut Self>,
            id: &QString,
            rows: i32,
            cols: i32,
            force: bool,
        ) -> QString;
        #[qinvokable]
        fn window_info(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn browser_page(self: &Self, window: &QString, request: &QString) -> QString;
        #[qinvokable]
        fn workspace_tick(self: Pin<&mut Self>, visible: &QString) -> QString;
        #[qinvokable]
        fn reconnect_action(self: Pin<&mut Self>, command: &QString, payload: &QString) -> QString;
        /// Seconds since a key, click, pointer move or wheel in any LinXTerm window.
        #[qinvokable]
        fn idle_seconds(self: &Self) -> f64;
        #[qinvokable]
        fn database_action(
            self: Pin<&mut Self>,
            command: &QString,
            payload: &QString,
            secret: &QString,
        ) -> QString;
        #[qinvokable]
        fn vnc_action(
            self: Pin<&mut Self>,
            command: &QString,
            payload: &QString,
            secret: &QString,
        ) -> QString;
    }
}

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use linxterm_core::terminal::Terminal;
use linxterm_core::workspace::WorkspaceStore;
use linxterm_core::{
    default_store_path, features, Session, SessionStore, Settings, SshOptions, TerminalOptions,
};
use std::{collections::BTreeMap, path::PathBuf, pin::Pin};
#[path = "agent_arrangement.rs"]
mod agent_arrangement;
#[path = "agent_bridge.rs"]
mod agent_bridge;
#[path = "agent_database.rs"]
mod agent_database;
#[path = "agent_files.rs"]
mod agent_files;
#[path = "agent_guide_bridge.rs"]
mod agent_guide_bridge;
#[path = "agent_notes.rs"]
mod agent_notes;
#[path = "agent_retry.rs"]
mod agent_retry;
#[path = "agent_workspace.rs"]
mod agent_workspace;
#[path = "audit_bridge.rs"]
mod audit_bridge;
#[path = "browser_bridge.rs"]
mod browser_bridge;
#[path = "chrome_bridge.rs"]
mod chrome_bridge;
#[path = "chrome_screen.rs"]
mod chrome_screen;
#[path = "database_bridge.rs"]
mod database_bridge;
#[path = "dbview_bridge.rs"]
mod dbview_bridge;
#[path = "desktop_bridge.rs"]
mod desktop_bridge;
#[path = "editor_bridge.rs"]
mod editor_bridge;
#[path = "editor_help_bridge.rs"]
mod editor_help_bridge;
#[path = "folder_terminal_bridge.rs"]
mod folder_terminal_bridge;
#[path = "fun_bridge.rs"]
mod fun_bridge;
#[path = "install_bridge.rs"]
mod install_bridge;
#[path = "lock_bridge.rs"]
mod lock_bridge;
#[path = "outside_bridge.rs"]
mod outside_bridge;
#[path = "prompt_bridge.rs"]
pub(crate) mod prompt_bridge;
#[path = "rdp_credentials.rs"]
mod rdp_credentials;
#[path = "rdp_files.rs"]
pub(crate) mod rdp_files;
#[path = "reports_bridge.rs"]
mod reports_bridge;
#[path = "runtime_bridge.rs"]
mod runtime_bridge;
#[path = "sftp_bridge.rs"]
mod sftp_bridge;
#[path = "sharing_bridge.rs"]
mod sharing_bridge;
#[path = "ssh_bridge.rs"]
mod ssh_bridge;
#[path = "theme_bridge.rs"]
pub(crate) mod theme_bridge;
#[path = "tools_bridge.rs"]
mod tools_bridge;
#[path = "trace_bridge.rs"]
mod trace_bridge;
#[path = "tunnel_bridge.rs"]
mod tunnel_bridge;
#[path = "unix_tools_bridge.rs"]
mod unix_tools_bridge;
#[path = "update_bridge.rs"]
mod update_bridge;
pub use trace_bridge::{trace_resumed, trace_saved_at_exit};
#[path = "vault_bridge.rs"]
mod vault_bridge;
#[path = "vnc_bridge.rs"]
mod vnc_bridge;
#[path = "vpn_bridge.rs"]
mod vpn_bridge;
#[path = "workspace_bridge.rs"]
mod workspace_bridge;
#[path = "workspaces_bridge.rs"]
mod workspaces_bridge;
#[path = "x11_bridge.rs"]
mod x11_bridge;

#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct SessionDetails {
    id: String,
    identity_file: String,
    folder: Option<String>,
    ssh_options: Option<SshOptions>,
    terminal: Option<TerminalOptions>,
    reconnect: Option<linxterm_core::reconnect::ReconnectOptions>,
    /// A saved VPN's id; empty for none, absent to keep what the session had.
    vpn: Option<String>,
    rdp_domain: Option<String>,
    /// Saved even when another saved session is the same connection.
    allow_duplicate: bool,
    rdp_credential_policy: Option<String>,
    rdp_clipboard: Option<bool>,
    rdp_dynamic_resolution: Option<bool>,
    /// Empty clears the shared folder; absent keeps what the session had.
    rdp_shared_folder: Option<String>,
    /// Absent keeps what the session had.
    rdp_file_helper: Option<bool>,
    /// 0 follows this display's scale; absent keeps what the session had.
    rdp_remote_scale: Option<u16>,
    /// Empty sends this computer's layout; absent keeps what the session had.
    rdp_keyboard_layout: Option<String>,
    /// Absent keeps what the session had.
    rdp_devices: Option<linxterm_core::RdpDevices>,
    /// RDP choices added later; kept from the saved session when the window sends none.
    #[serde(default)]
    rdp_options: Option<linxterm_core::RdpOptions>,
    /// Absent keeps what the session had.
    rdp_all_screens: Option<bool>,
    rsh_command: Option<String>,
    browser_keep_signins: Option<bool>,
    /// Absent keeps what the session had.
    browser_keep_history: Option<bool>,
    /// The installed Chrome in the session's tab; absent keeps what the session had.
    browser_chrome: Option<bool>,
    /// The installed Firefox in the same way.
    browser_firefox: Option<bool>,
    /// Empty for LinXTerm's own browser; absent keeps what the session had.
    browser_open_in: Option<String>,
    browser_usual_profile: Option<bool>,
    /// What sites are told a session in LinXTerm's own browser is: empty, chrome or firefox.
    browser_identity: Option<String>,
    serial: Option<SerialDetails>,
    shell_folder: Option<String>,
    ftp_security: Option<String>,
    ftp_active: Option<bool>,
    s3_bucket: Option<String>,
    s3_region: Option<String>,
    s3_http: Option<bool>,
    s3_remember: Option<bool>,
    s3_token: Option<bool>,
    vnc_view_only: Option<bool>,
    vnc_clipboard: Option<bool>,
    vnc_pointer: Option<String>,
    db_engine: Option<String>,
    db_database: Option<String>,
    db_tls: Option<String>,
    db_remember: Option<bool>,
    db_read_only: Option<bool>,
    db_production: Option<bool>,
    db_auth: Option<String>,
    db_tunnel: Option<String>,
}

#[derive(serde::Deserialize)]
struct SerialDetails {
    baud: u32,
    data_bits: u8,
    parity: String,
    stop_bits: u8,
    flow: String,
    #[serde(default)]
    input: linxterm_core::serial::InputOptions,
}

pub struct SessionManagerRust {
    /// The saved session the last save found to be the same connection, by id and name.
    last_duplicate: Option<(String, String)>,
    browser: browser_bridge::BrowserState,
    chrome: chrome_bridge::ChromeState,
    local_servers: BTreeMap<String, linxterm_core::local_servers::Running>,
    /// VPN connections by their profile's id, kept after they end to show how.
    vpns: BTreeMap<String, linxterm_core::vpn::Vpn>,
    /// Passwords to keep in the vault once their VPN connects, by VPN.
    vpn_remember: BTreeMap<String, (String, zeroize::Zeroizing<String>)>,
    /// The vault's stand-in while LinXTerm's own VPN checks run.
    /// The shared session lists' sessions as read, and what each list said.
    shared_sessions: Vec<linxterm_core::Session>,
    shared_said: serde_json::Value,
    /// A BusyBox download started from the Packages window.
    busybox_job: std::sync::Arc<std::sync::Mutex<unix_tools_bridge::BusyboxJob>>,
    /// An update check or download.
    update_job: std::sync::Arc<std::sync::Mutex<update_bridge::UpdateJob>>,
    /// While a trace records: each tab's last state written, and when the saved
    /// details were last noted as private.
    trace_tabs: BTreeMap<String, String>,
    trace_known_at: Option<std::time::Instant>,
    /// Ports forwarded through a VPN for one tab (Windows' RDP control), closed with it.
    vpn_forwards: BTreeMap<String, (String, u16)>,
    /// Ports relayed through a session's proxy for one RDP tab (Windows' RDP control), closed with it.
    rdp_relays: BTreeMap<String, linxterm_core::proxy::Relay>,
    /// RDP tabs that go through a saved SSH session, by tab: that session's id.
    rdp_gateways: BTreeMap<String, String>,
    x_server: Option<x11_bridge::XServer>,
    port_scan: Option<linxterm_core::net_tools::Scan>,
    /// The certificate check running apart from the window.
    certificate_check: Option<
        std::sync::mpsc::Receiver<Result<linxterm_core::office_tools::CertificateCheck, String>>,
    >,
    vnc_tabs: BTreeMap<String, vnc_bridge::VncTab>,
    sessions_json: QString,
    features_json: QString,
    app_version: QString,
    /// Installed from the Microsoft Store, which updates and removes LinXTerm itself.
    from_store: bool,
    notice: QString,
    store: SessionStore,
    path: Option<PathBuf>,
    terminals_json: QString,
    terminal_json: QString,
    live: linxterm_core::live::SessionOwner,
    queues: BTreeMap<String, linxterm_core::sftp::queue::TransferQueue>,
    /// The unfinished transfers last written to transfer-queues.json, to write only changes.
    kept_queues: String,
    agent_bridge: Option<linxterm_core::agent_bridge::Bridge>,
    agent_state: agent_bridge::AgentState,
    lock: lock_bridge::LockState,
    auditor: linxterm_core::audit::Auditor,
    installer: install_bridge::InstallerState,
    tunnels: tunnel_bridge::TunnelHosts,
    vault: vault_bridge::VaultState,
    reports: reports_bridge::ReportsState,
    editor_help: editor_help_bridge::EditorHelpState,
    /// The theme's terminal colours, used while the terminal colour scheme is the default one.
    theme_terminal: Option<linxterm_core::theme::TerminalColours>,
    credential_notice: std::sync::Arc<std::sync::Mutex<String>>,
    next_terminal: u64,
    displayed_terminal: String,
    workspace_json: QString,
    recording_target: QString,
    playing_target: QString,
    macro_status: QString,
    workspace: WorkspaceStore,
    workspace_loaded: bool,
    recording: Option<workspace_bridge::Recording>,
    playback: Option<workspace_bridge::RunningMacro>,
    /// Tabs whose session runs a macro once connected and signed in, with that macro.
    startup_macros: BTreeMap<String, String>,
    backup_pending: bool,
    /// The last save kept a changed shared session as the person's own copy.
    saved_copy: bool,
    /// Tabs that a new local shell can stand in for, unlike a tool's tab, which would run its command again.
    local_shells: std::collections::BTreeSet<String>,
}
impl std::ops::Deref for SessionManagerRust {
    type Target = linxterm_core::live::SessionOwner;
    fn deref(&self) -> &Self::Target {
        &self.live
    }
}
impl std::ops::DerefMut for SessionManagerRust {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.live
    }
}
/// The version of the package this program came from: the VERSION file packages put beside the
/// program, or a folder or two above it. A development build has none.
fn package_version() -> String {
    linxterm_core::package_version().unwrap_or_else(|| "development build".to_string())
}

impl Default for SessionManagerRust {
    fn default() -> Self {
        Self {
            last_duplicate: None,
            browser: Default::default(),
            chrome: Default::default(),
            local_servers: BTreeMap::new(),
            vpns: BTreeMap::new(),
            vpn_remember: BTreeMap::new(),
            shared_sessions: Vec::new(),
            shared_said: serde_json::Value::Array(Vec::new()),
            busybox_job: unix_tools_bridge::new_job(),
            update_job: update_bridge::new_job(),
            trace_tabs: BTreeMap::new(),
            trace_known_at: None,
            vpn_forwards: BTreeMap::new(),
            rdp_relays: BTreeMap::new(),
            rdp_gateways: BTreeMap::new(),
            x_server: None,
            port_scan: None,
            certificate_check: None,
            vnc_tabs: BTreeMap::new(),
            sessions_json: QString::from("[]"),
            features_json: QString::from(&serde_json::to_string(&features()).unwrap()),
            app_version: QString::from(&package_version()),
            from_store: linxterm_core::store_app::package().is_some(),
            notice: QString::from("Save your first session to get started."),
            store: SessionStore::default(),
            path: None,
            terminals_json: QString::from("[]"),
            terminal_json: QString::from("{}"),
            live: Default::default(),
            queues: BTreeMap::new(),
            kept_queues: String::new(),
            agent_bridge: None,
            agent_state: Default::default(),
            lock: Default::default(),
            auditor: Default::default(),
            installer: Default::default(),
            tunnels: Default::default(),
            vault: Default::default(),
            reports: Default::default(),
            editor_help: Default::default(),
            theme_terminal: None,
            credential_notice: Default::default(),
            next_terminal: 0,
            displayed_terminal: String::new(),
            workspace_json: QString::from(
                &serde_json::to_string(&WorkspaceStore::default()).unwrap(),
            ),
            recording_target: QString::default(),
            playing_target: QString::default(),
            macro_status: QString::default(),
            workspace: WorkspaceStore::default(),
            workspace_loaded: false,
            recording: None,
            playback: None,
            startup_macros: BTreeMap::new(),
            backup_pending: false,
            saved_copy: false,
            local_shells: Default::default(),
        }
    }
}

impl qobject::SessionManager {
    pub fn rdp_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
        password: &QString,
    ) -> QString {
        // Only the GUI's already-owned tab IDs may reach the native adapter.
        let id = serde_json::from_str::<serde_json::Value>(&payload.to_string())
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_owned))
            .unwrap_or_default();
        if !self.rust().desktops.contains_key(&id)
            || !matches!(
                command.to_string().as_str(),
                "connect"
                    | "disconnect"
                    | "viewport"
                    | "fit"
                    | "refresh"
                    | "screens"
                    | "status"
                    | "trust"
                    | "input"
                    | "credential_prepare"
                    | "credentials"
                    | "credential_forget"
                    | "send_keys"
            )
        {
            return QString::from(r#"{"ok":false,"error":"Choose an open RDP tab."}"#);
        }
        let a: serde_json::Value = serde_json::from_str(&payload.to_string()).unwrap_or_default();
        // Keys a person asks for that the remote desktop cannot get from the keyboard here, such as
        // Ctrl+Alt+Del, which this computer would keep for itself.
        if command.to_string() == "send_keys" {
            let result = self
                .as_ref()
                .send_chord(&id, a["chord"].as_str().unwrap_or(""));
            return QString::from(
                match result {
                    Ok(v) => v,
                    Err(error) => serde_json::json!({"ok":false,"error":error}),
                }
                .to_string()
                .as_str(),
            );
        }
        if command.to_string() == "credential_prepare"
            || command.to_string() == "credentials"
            || command.to_string() == "credential_forget"
        {
            let result = if command.to_string() == "credential_prepare"
                || command.to_string() == "credential_forget"
            {
                self.as_mut()
                    .rdp_credential_prepare(&id, a["username"].as_str().unwrap_or(""))
            } else {
                self.as_mut().rdp_credential_snapshot(&id)
            };
            if command.to_string() == "credential_forget" && result.is_ok() {
                self.as_mut()
                    .rust_mut()
                    .reconnects
                    .entry(id.clone())
                    .or_default()
                    .rdp_vault
                    .forget_saved();
            }
            return QString::from(
                match result {
                    Ok(v) => v,
                    Err(error) => serde_json::json!({"ok":false,"error":error}),
                }
                .to_string()
                .as_str(),
            );
        }
        let mut supplied = linxterm_core::credentials::Secret::new(password.to_string());
        let mut save_password = false;
        if command.to_string() == "connect" {
            let user = a["username"].as_str().unwrap_or("");
            if let Err(error) = self.as_mut().rdp_credential_prepare(&id, user) {
                return QString::from(
                    serde_json::json!({"ok":false,"error":error})
                        .to_string()
                        .as_str(),
                );
            }
            let mut owner = self.as_mut().rust_mut();
            let runtime = owner.reconnects.entry(id.clone()).or_default();
            if a["use_saved"] == true {
                let Some(saved) = runtime.rdp_vault.saved.as_ref() else {
                    return QString::from(
                        r#"{"ok":false,"error":"No saved RDP password is ready. Enter it for this connection."}"#,
                    );
                };
                supplied = saved.clone();
            } else {
                runtime.rdp_vault.manual_password();
            }
            save_password = a["use_saved"] != true
                && (runtime.rdp_vault.policy == "always"
                    || (runtime.rdp_vault.policy == "ask" && a["remember"] == true));
        }
        let refused = command.to_string() == "trust" && a["accept"] == false;
        if command.to_string() == "disconnect" || refused {
            if let Some(runtime) = self.as_mut().rust_mut().reconnects.get_mut(&id) {
                runtime.state.stop();
                runtime.forget_password();
            }
        }
        // A tab whose file panel is on shares a fresh copy of the file helper with each connection.
        let mut payload_text = payload.to_string();
        // A tab through an SSH gateway connects once the gateway's port is ready: FreeRDP
        // through its SOCKS5 port under the computer's own name, Windows' RDP control to a port
        // forwarded to the computer. Until then the window is told to wait, or to answer the gateway.
        if command.to_string() == "connect" {
            match self.as_mut().rdp_gateway_route(&id) {
                Ok(None) => {}
                Ok(Some(port)) => {
                    let mut value: serde_json::Value =
                        serde_json::from_str(&payload_text).unwrap_or_default();
                    value["route"] = if cfg!(windows) {
                        serde_json::json!({"host":"127.0.0.1","port":port})
                    } else {
                        serde_json::json!({"proxy":{"kind":"socks5","host":"127.0.0.1","port":port,"username":""}})
                    };
                    payload_text = value.to_string();
                }
                Err((error, question)) => {
                    return QString::from(
                        serde_json::json!({"ok":false,"error":error,"gateway_waiting":true,"open_tunnels":question})
                            .to_string()
                            .as_str(),
                    );
                }
            }
        }
        if command.to_string() == "connect" {
            let helper = self
                .rust()
                .origins
                .get(&id)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| {
                    matches!(
                        s.settings,
                        Settings::Rdp {
                            file_helper: true,
                            ..
                        }
                    )
                });
            if helper {
                let folder = linxterm_core::default_store_path()
                    .ok()
                    .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                    .ok_or_else(|| "LinXTerm's data folder is unavailable.".to_string())
                    .and_then(|data| rdp_files::helper_folder(&data, &id));
                match folder {
                    Ok(folder) => {
                        let mut value: serde_json::Value =
                            serde_json::from_str(&payload_text).unwrap_or_default();
                        value["helper_folder"] = serde_json::json!(folder.to_string_lossy());
                        payload_text = value.to_string();
                        rdp_files::set_problem(&id, None);
                    }
                    Err(error) => rdp_files::set_problem(&id, Some(error)),
                }
            }
        }
        let response = qobject::native_rdp_action(
            command,
            &QString::from(payload_text.as_str()),
            &QString::from(supplied.as_str()),
        );
        if command.to_string() == "connect" {
            let value: serde_json::Value =
                serde_json::from_str(&response.to_string()).unwrap_or_default();
            let a: serde_json::Value =
                serde_json::from_str(&payload.to_string()).unwrap_or_default();
            let mut owner = self.as_mut().rust_mut();
            let runtime = owner.reconnects.entry(id.clone()).or_default();
            runtime.state = Default::default();
            runtime.forget_password();
            if value["ok"] == true {
                runtime.username = a["username"].as_str().unwrap_or("").into();
                runtime.remember_password(supplied.to_string());
                runtime.save_rdp_password = save_password;
            }
        }
        let notice = self
            .rust()
            .reconnects
            .get(&id)
            .map(|runtime| runtime.rdp_vault.notice.clone());
        // Where an agent last pointed, for the pointer the tab shows for it.
        let pointer = self
            .rust()
            .desktop_states
            .get(&id)
            .filter(|_| command.to_string() == "viewport")
            .and_then(|state| state.shown_pointer());
        if notice.is_none() && pointer.is_none() {
            return response;
        }
        let mut result: serde_json::Value =
            serde_json::from_str(&response.to_string()).unwrap_or_default();
        if let Some(notice) = notice {
            result["credential_notice"] = serde_json::json!(notice);
        }
        if let Some(pointer) = pointer {
            result["agent_pointer"] = pointer;
        }
        QString::from(result.to_string().as_str())
    }
    pub fn close_all_terminals(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().live.revoke_all();
        self.as_mut().rust_mut().reconnects.clear();
        self.as_mut().rust_mut().agent_bridge = None;
        for broker in self.rust().ssh_auth.values() {
            broker.stop();
        }
        for connection in self.rust().files.values() {
            connection.disconnect();
        }
        self.as_mut().stop_all_vnc();
        self.as_mut().stop_all_databases();
        self.as_mut().stop_all_vpns();
        self.as_mut().rust_mut().files.clear();
        self.as_mut().rust_mut().queues.clear();
        qobject::native_rdp_action(
            &QString::from("close_all"),
            &QString::from("{}"),
            &QString::default(),
        );
        self.as_mut().rust_mut().desktops.clear();
        self.as_mut().rust_mut().desktop_states.clear();
        self.as_mut().cancel_macro();
        self.as_mut().rust_mut().recording = None;
        self.as_mut().set_recording_target(QString::default());
        self.as_mut().rust_mut().origins.clear();
        self.as_mut().rust_mut().local_shells.clear();
        self.as_mut().rust_mut().terminals.clear();
        self.as_mut().rust_mut().ssh_auth.clear();
        self.as_mut().rust_mut().files_started.clear();
        self.as_mut().rust_mut().displayed_terminal.clear();
        self.as_mut().set_terminal_json(QString::from("{}"));
        self.as_mut().refresh_terminals();
    }
    /// Plain text only on the clipboard.
    pub fn copy_plain(&self, text: &QString) -> bool {
        qobject::set_plain_clipboard(text)
    }
    /// The symbol for an entry of a file list; FileIcon.qml draws it.
    pub fn file_icon(&self, name: &QString, kind: &QString, access: &QString) -> QString {
        QString::from(linxterm_core::file_icons::icon(
            &name.to_string(),
            &kind.to_string(),
            &access.to_string(),
        ))
    }
    pub fn download_file_url(&self, name: &QString) -> QString {
        qobject::default_download_url(name)
    }
    pub fn local_file_path(&self, url: &QString) -> QString {
        cxx_qt_lib::QUrl::from(url.to_string().as_str())
            .to_local_file()
            .unwrap_or_default()
    }
    fn saved_session_of(&self, id: &str) -> Option<String> {
        let origin = self.rust().origins.get(id)?.as_ref()?;
        let store = &self.rust().store;
        store
            .sessions
            .iter()
            .any(|s| s.id == origin.id)
            .then(|| origin.id.clone())
    }
    fn environment_of_tab(&self, id: &str) -> String {
        match self.rust().origins.get(id).and_then(|s| s.as_ref()) {
            Some(origin) => self
                .rust()
                .workspace
                .environment_of(&origin.id, &origin.folder),
            None => String::new(),
        }
    }
    pub(super) fn refresh_terminals(mut self: Pin<&mut Self>) {
        let mut tabs: Vec<_> = self
            .rust()
            .terminals
            .iter()
            .map(|(id, (name, protocol, terminal))| {
                let font_size = self
                    .rust()
                    .origins
                    .get(id)
                    .and_then(|s| s.as_ref())
                    .and_then(|s| self.session_terminal(s).font_size_override());
                let session_id = self.saved_session_of(id);
                let reopenable = session_id.is_some() || self.rust().local_shells.contains(id);
                let environment = self.environment_of_tab(id);
                serde_json::json!({"id":id,"environment":environment,"name":name,"protocol":protocol,"font_size":font_size,"session_id":session_id,"reopenable":reopenable,"log":terminal.log_state()})
            })
            .collect();
        tabs.extend(self.rust().desktops.iter().map(|(id, (name, session))| {
            let (username,all_screens)=match &session.settings { Settings::Rdp {username,all_screens,..} => (username.as_str(),*all_screens), _=>("",false) };
            let session_id = self.saved_session_of(id);
            let environment = self.environment_of_tab(id);
            serde_json::json!({"id":id,"environment":environment,"name":name,"protocol":"rdp-embedded","font_size":14,"username":username,"session_id":session_id,"reopenable":session_id.is_some(),"all_screens":all_screens})
        }));
        tabs.sort_by_key(|tab| {
            tab["id"]
                .as_str()
                .and_then(|id| id.rsplit('-').next())
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or_default()
        });
        self.as_mut()
            .set_terminals_json(QString::from(&serde_json::to_string(&tabs).unwrap()));
    }
    pub(super) fn open_desktop(
        mut self: Pin<&mut Self>,
        session: Session,
    ) -> Result<String, String> {
        self.as_mut().rust_mut().next_terminal += 1;
        let key = format!("desktop-{}", self.rust().next_terminal);
        // Through a VPN: FreeRDP goes through its SOCKS5 port; Windows' RDP control, which has no
        // proxy setting, connects to a port on this computer forwarded through the VPN.
        let mut forwarded = None;
        let session = if session.vpn.is_some() && cfg!(windows) {
            let port = self.vpn_forward_for(&session)?;
            forwarded = Some(port);
            session
        } else {
            self.vpn_route(session)?
        };
        let mut options = serde_json::to_value(&session).unwrap();
        options["id"] = serde_json::json!(&key);
        // What both adapters take worked out once here, a proxy relayed for Windows'
        // RDP control, which has no proxy setting, and an SSH gateway's connection started.
        let mut relay = None;
        let mut gateway = None;
        if let Settings::Rdp {
            proxy,
            options: rdp,
            ..
        } = &session.settings
        {
            options["performance_flags"] = serde_json::json!(rdp.performance_flags());
            if let Some((host, port)) = rdp.rd_gateway_address() {
                options["rd_gateway_host"] = serde_json::json!(host);
                options["rd_gateway_port"] = serde_json::json!(port);
            }
            if let (true, Some(proxy)) = (cfg!(windows), proxy) {
                let started =
                    linxterm_core::proxy::Relay::start(proxy.clone(), &session.host, session.port)?;
                options["host"] = serde_json::json!("127.0.0.1");
                options["port"] = serde_json::json!(started.port());
                options["settings"]["proxy"] = serde_json::Value::Null;
                relay = Some(started);
            }
            if !rdp.ssh_gateway.is_empty() {
                gateway = Some(rdp.ssh_gateway.clone());
            }
        }
        if let Some(id) = &gateway {
            self.as_mut().rdp_gateway_start(&key, id, &session)?;
        }
        if let Some(port) = forwarded {
            options["host"] = serde_json::json!("127.0.0.1");
            options["port"] = serde_json::json!(port);
            options["vpn"] = serde_json::Value::Null;
            let vpn = session.vpn.clone().unwrap_or_default();
            self.as_mut()
                .rust_mut()
                .vpn_forwards
                .insert(key.clone(), (vpn, port));
        }
        let response = qobject::native_rdp_action(
            &QString::from("create"),
            &QString::from(options.to_string().as_str()),
            &QString::default(),
        );
        let response: serde_json::Value =
            serde_json::from_str(&response.to_string()).unwrap_or_default();
        if response["ok"] != true {
            self.as_mut().vpn_unforward_tab(&key);
            self.as_mut().rdp_gateway_stop(&key);
            return Err(response["error"]
                .as_str()
                .unwrap_or("Cannot create the embedded RDP control.")
                .into());
        }
        if let Some(relay) = relay {
            self.as_mut()
                .rust_mut()
                .rdp_relays
                .insert(key.clone(), relay);
        }
        self.as_mut()
            .rust_mut()
            .desktops
            .insert(key.clone(), (session.name.clone(), session.clone()));
        self.as_mut()
            .rust_mut()
            .origins
            .insert(key.clone(), Some(session));
        self.as_mut().refresh_terminals();
        Ok(key)
    }
    /// An XDMCP session drawn in its tab, where Xvnc is installed (Linux, or Cygwin's on Windows);
    /// None elsewhere, where the X server opens a window of its own.
    fn x_desktop_plan(
        &self,
        session: &Session,
    ) -> Option<Result<linxterm_core::x11::InTab, String>> {
        if !matches!(session.settings, Settings::Xdmcp {}) {
            return None;
        }
        let folder = self.rust().path.as_ref()?.parent()?.join("x-desktops");
        let query = Some((session.host.as_str(), session.port));
        linxterm_core::x11::plan_in_tab(&folder, query).transpose()
    }
    pub fn open_terminal(mut self: Pin<&mut Self>, id: &QString) -> QString {
        let id = id.to_string();
        let origin = if id.is_empty() {
            None
        } else {
            let saved = self
                .rust()
                .store
                .sessions
                .iter()
                .find(|s| s.id == id)
                .cloned();
            if saved.is_none() {
                self.as_mut()
                    .set_notice(QString::from("Choose a saved session first."));
                return QString::default();
            }
            saved
        };
        match self.as_mut().open_tab(origin, true) {
            Ok(key) => QString::from(&key),
            Err(error) => {
                self.as_mut().set_notice(QString::from(&error));
                QString::default()
            }
        }
    }
    /// Opens a session in a tab of its own, or a local terminal when there is none, and gives the
    /// tab's id: opening a saved session, a tab's duplicate, reconnecting in a new tab and
    /// connecting as someone else all come through here. The id is empty for a session that opens
    /// in a browser outside LinXTerm. `fresh` runs the session's startup macro.
    pub(super) fn open_tab(
        mut self: Pin<&mut Self>,
        origin: Option<Session>,
        fresh: bool,
    ) -> Result<String, String> {
        let mut broker = None;
        let mut ftp_log = None;
        let mut sftp_log = None;
        let mut vnc_log = None;
        let mut database_log = None;
        let mut browser_log = None;
        let mut in_tab = None;
        // What kept a tab's connection from starting, told instead of what the tab is for.
        let mut problem = None;
        let origin = match origin.map(|session| self.with_its_vpn(session)) {
            Some(session) if !matches!(session.settings, Settings::Rdp { .. }) => {
                Some(self.vpn_route(session)?)
            }
            other => other,
        };
        let origin = origin.map(|mut session| {
            if linxterm_core::store_app::package().is_some() {
                use linxterm_core::outside_browser::{find, open_in_installed, Here, Kind};
                open_in_installed(&mut session.settings, |kind| match kind {
                    Kind::Edge => find(kind, &Here::this_computer()).is_some(),
                    in_tab => chrome_bridge::installed(in_tab).is_ok(),
                });
            }
            session
        });
        let local_shell = origin.is_none();
        let (name, protocol, terminal) = if let Some(session) = origin.clone() {
            if matches!(
                session.settings,
                Settings::Browser {
                    open_in: Some(_),
                    ..
                }
            ) {
                // Opened in a browser installed on this computer, so there is no tab to show.
                let data_dir = self
                    .rust()
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(std::path::Path::to_path_buf);
                let notice = match data_dir
                    .ok_or_else(|| "Application data is unavailable.".to_string())
                    .and_then(|dir| outside_bridge::open(&session, &dir))
                {
                    Ok(browser) => format!("{} opened in {browser}.", session.name),
                    Err(error) => error,
                };
                self.as_mut().set_notice(QString::from(&notice));
                return Ok(String::new());
            }
            if matches!(session.settings, Settings::Rdp { .. }) {
                return self.as_mut().open_desktop(session);
            }
            if matches!(session.settings, Settings::Vnc { .. }) {
                let terminal = Terminal::activity_log(30, 100).map(|(terminal, log)| {
                    vnc_log = Some(log);
                    terminal
                });
                (session.name.clone(), "vnc".to_string(), terminal)
            } else if matches!(session.settings, Settings::Database { .. }) {
                let terminal = Terminal::activity_log(30, 100).map(|(terminal, log)| {
                    database_log = Some(log);
                    terminal
                });
                (session.name.clone(), "database".to_string(), terminal)
            } else if matches!(session.settings, Settings::Browser { .. }) {
                // A session's proxy goes through the router, which starts with LinXTerm: without it
                // the page would go straight, past the proxy chosen for it.
                // An installed browser is told its proxy by itself; the router has no way for a
                // session whose Chrome is missing.
                use linxterm_core::outside_browser::Kind;
                let (chrome, elsewhere) = match &session.settings {
                    Settings::Browser {
                        url,
                        proxy: Some(_),
                        chrome,
                        firefox,
                        ..
                    } => (
                        *chrome,
                        (*chrome && chrome_bridge::installed(Kind::Chrome).is_ok())
                            || (*firefox && chrome_bridge::installed(Kind::Firefox).is_ok())
                            || (!*chrome && linxterm_core::browser_router::on_this_computer(url)),
                    ),
                    _ => (false, true),
                };
                if chrome && !elsewhere {
                    return Err("Google Chrome was not found on this computer, and LinXTerm's own browser would not use this session's proxy or VPN. Install Chrome, or choose another browser for this session in its settings.".into());
                }
                if !elsewhere && linxterm_core::browser_router::running().is_none() {
                    return Err("Restart LinXTerm to open this session: its proxy is used once LinXTerm's browser router has started, which it does when LinXTerm starts.".into());
                }
                let terminal = Terminal::activity_log(30, 100).map(|(terminal, log)| {
                    browser_log = Some(log);
                    terminal
                });
                (session.name.clone(), "browser".to_string(), terminal)
            } else if matches!(
                session.settings,
                Settings::Ftp { .. } | Settings::File { .. } | Settings::S3 { .. }
            ) {
                let terminal = Terminal::activity_log(30, 100).map(|(terminal, log)| {
                    ftp_log = Some(log);
                    terminal
                });
                (
                    session.name.clone(),
                    session.settings.protocol_name().to_lowercase(),
                    terminal,
                )
            } else if matches!(session.settings, Settings::Sftp { .. }) {
                let terminal = Terminal::activity_log(30, 100).map(|(terminal, log)| {
                    sftp_log = Some(log);
                    terminal
                });
                (session.name.clone(), "sftp".to_string(), terminal)
            } else if let Some(planned) = self.x_desktop_plan(&session) {
                // XDMCP drawn in this tab: Xvnc is the tab's program, and its screen shows here.
                let terminal = planned.and_then(|plan| {
                    let arguments: Vec<&str> = plan.arguments.iter().map(String::as_str).collect();
                    let made = Terminal::command(&plan.program, &arguments, 30, 100);
                    if made.is_ok() {
                        in_tab = Some(plan);
                    }
                    made
                });
                (session.name.clone(), "vnc".to_string(), terminal)
            } else if session.settings.is_direct_terminal() {
                let terminal = Terminal::direct(&session, 30, 100);
                (
                    session.name.clone(),
                    session.settings.protocol_name().to_lowercase(),
                    terminal,
                )
            } else {
                (
                    session.name.clone(),
                    "ssh".to_string(),
                    (|| -> Result<Terminal, String> {
                        let (terminal, auth) = self.managed_ssh(&session)?;
                        broker = Some(auth);
                        Ok(terminal)
                    })(),
                )
            }
        } else {
            (
                "Local terminal".to_string(),
                "local".to_string(),
                Terminal::local(30, 100),
            )
        };
        let mut terminal = terminal?;
        let own = origin.as_ref().map(|s| self.session_terminal(s));
        self.as_mut()
            .prepare_terminal(&mut terminal, &name, own.as_ref());
        self.as_mut().rust_mut().next_terminal += 1;
        let key = format!("terminal-{}", self.rust().next_terminal);
        if let Some(auth) = broker {
            self.as_mut().rust_mut().ssh_auth.insert(key.clone(), auth);
        }
        if let Some(id) = own
            .as_ref()
            .filter(|_| fresh)
            .and_then(|t| t.startup_macro.clone())
        {
            self.as_mut()
                .rust_mut()
                .startup_macros
                .insert(key.clone(), id);
        }
        self.as_mut()
            .rust_mut()
            .terminals
            .insert(key.clone(), (name, protocol, terminal));
        self.as_mut().rust_mut().origins.insert(key.clone(), origin);
        if let Some(log) = browser_log {
            self.as_mut().note_browser_tab(&key, log);
        }
        if local_shell {
            self.as_mut().rust_mut().local_shells.insert(key.clone());
        }
        if let (Some(log), Some(session)) =
            (sftp_log, self.rust().origins.get(&key).cloned().flatten())
        {
            if let Err(error) = self.as_mut().start_sftp_session(&key, &session, log) {
                problem = Some(error);
            }
        }
        if let (Some(log), Some(session)) =
            (ftp_log, self.rust().origins.get(&key).cloned().flatten())
        {
            if let Err(error) = self.as_mut().start_ftp(&key, session, log) {
                problem = Some(error);
            }
        }
        if let (Some(log), Some(session)) =
            (vnc_log, self.rust().origins.get(&key).cloned().flatten())
        {
            if let Err(error) = self.as_mut().start_vnc(&key, &session, log) {
                problem = Some(error);
            }
        }
        if let (Some(log), Some(session)) = (
            database_log,
            self.rust().origins.get(&key).cloned().flatten(),
        ) {
            if let Err(error) = self.as_mut().start_database(&key, &session, log) {
                problem = Some(error);
            }
        }
        let x_desktop = in_tab.is_some();
        if let Some(plan) = in_tab {
            if let Err(error) = self.as_mut().start_own_vnc(&key, plan, false) {
                problem = Some(error);
            }
        }
        self.as_mut().refresh_terminals();
        let opened = self
            .rust()
            .terminals
            .get(&key)
            .map(|(_, protocol, _)| protocol.clone())
            .unwrap_or_default();
        self.as_mut().set_notice(QString::from(if let Some(problem) = &problem {
                    problem.as_str()
                } else if opened == "vnc" {
                    "VNC is not encrypted: what is on this desktop, and what you type, can be read on the network."
                } else if opened == "ftp" {
                    "The conversation with the server shows here, and its files in the file panel."
                } else if opened == "file" {
                    "This computer's files are in the file panel."
                } else if opened == "database" {
                    "Write queries above and see the results below; the databases, tables and columns are in the side panel."
                } else if opened == "s3" {
                    "Buckets and objects are in the file panel."
                } else if opened == "sftp" {
                    "An SFTP session has files and no terminal: they are in the file panel."
                } else if matches!(opened.as_str(), "telnet" | "rlogin" | "rsh") {
                    "This connection is not encrypted. Sign-in, if any, happens in the terminal."
                } else if opened == "xdmcp" {
                    "The X server opens the remote login in a window of its own; its log is here, and closing this tab stops it. XDMCP is not encrypted."
                } else if matches!(
                    opened.as_str(),
                    "serial" | "mosh" | "wsl" | "shell" | "local" | "browser"
                ) {
                    ""
                } else {
                    "SSH sign-in opens in a dialog; its file browser connects automatically after authentication."
                }));
        if x_desktop && problem.is_none() {
            self.as_mut().set_notice(QString::from(
                        "The remote login is drawn in this tab by Xvnc on this computer, offered to this computer alone. XDMCP itself is not encrypted.",
                    ));
        }
        Ok(key)
    }
    /// The tab is the session's conversation with the server, and the file panel is its files.
    /// An SFTP session's file connection starts as its tab opens. Sign-in questions and the host key
    /// come to the file panel, as they do for an SSH tab's files.
    pub(super) fn start_sftp_session(
        mut self: Pin<&mut Self>,
        key: &str,
        session: &Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
    ) -> Result<(), String> {
        let _ = log.try_send(
            format!(
                "SFTP session to {}:{}. Its files are in the file panel, where any sign-in questions and the host key appear.\r\n",
                session.host, session.port
            )
            .into_bytes(),
        );
        if self.rust().files.len() >= self.file_limit() && !self.rust().files.contains_key(key) {
            return Err(
                "Close a file connection before opening another, or allow more in Settings, SSH."
                    .into(),
            );
        }
        let known_hosts = None;
        let connection = linxterm_core::sftp::SftpConnection::connect_with_credentials(
            session.clone(),
            known_hosts,
            None,
        )?;
        self.as_mut()
            .rust_mut()
            .files
            .insert(key.to_string(), connection);
        Ok(())
    }
    pub(super) fn start_ftp(
        mut self: Pin<&mut Self>,
        key: &str,
        session: Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
    ) -> Result<(), String> {
        if self.rust().files.len() >= self.file_limit() && !self.rust().files.contains_key(key) {
            return Err(
                "Close a file connection before opening another, or allow more in Settings, SSH."
                    .into(),
            );
        }
        // A File tab has no conversation with a server, so it says where its files are instead.
        if let linxterm_core::Settings::File { folder } = &session.settings {
            let start = if folder.trim().is_empty() {
                "your home folder".to_string()
            } else {
                folder.trim().to_string()
            };
            let _ = log.try_send(
                format!(
                    "This computer's files, starting in {start}, are open in this tab's two panes.\r\n"
                )
                .into_bytes(),
            );
        }
        let connection = linxterm_core::sftp::SftpConnection::connect_ftp(session, log)?;
        self.as_mut()
            .rust_mut()
            .files
            .insert(key.to_string(), connection);
        Ok(())
    }
    pub fn close_terminal(mut self: Pin<&mut Self>, id: &QString) {
        self.as_mut()
            .rust_mut()
            .desktop_states
            .remove(&id.to_string());
        self.as_mut().rust_mut().reconnects.remove(&id.to_string());
        self.as_mut().rust_mut().live.revoke(&id.to_string());
        self.as_mut().rust_mut().live.risk.close(&id.to_string());
        if !self.global_agent_enabled()
            && self
                .rust()
                .live
                .grants()
                .as_array()
                .is_some_and(|v| v.is_empty())
        {
            self.as_mut().rust_mut().agent_bridge = None;
        }
        if let Some(auth) = self.rust().ssh_auth.get(&id.to_string()) {
            auth.stop();
        }
        self.as_mut().stop_vnc(&id.to_string());
        self.as_mut().stop_database(&id.to_string());
        self.as_mut().forget_browser_tab(&id.to_string());
        // Its file connections go with it: a File tab's second pane, and second connections to
        // this tab's server or from this File tab to another.
        let tab = id.to_string();
        self.as_mut()
            .rust_mut()
            .files
            .retain(|pane, _| !sftp_bridge::goes_with(pane, &tab));
        self.as_mut()
            .rust_mut()
            .queues
            .retain(|pane, _| !sftp_bridge::goes_with(pane, &tab));
        // What was fetched to drag out of this tab: copies already dropped elsewhere stay.
        if let Some(folder) = sftp_bridge::drag_folder(self.rust().path.as_deref(), &id.to_string())
        {
            let _ = std::fs::remove_dir_all(folder);
        }
        if self
            .as_mut()
            .rust_mut()
            .desktops
            .remove(&id.to_string())
            .is_some()
        {
            qobject::native_rdp_action(
                &QString::from("close"),
                &QString::from(
                    serde_json::json!({"id":id.to_string()})
                        .to_string()
                        .as_str(),
                ),
                &QString::default(),
            );
        }
        self.as_mut().vpn_unforward_tab(&id.to_string());
        self.as_mut().rust_mut().rdp_relays.remove(&id.to_string());
        self.as_mut().rdp_gateway_stop(&id.to_string());
        if self.rust().playing_target.to_string() == id.to_string() {
            self.as_mut().cancel_macro();
        }
        if self.rust().recording_target.to_string() == id.to_string() {
            self.as_mut().rust_mut().recording = None;
            self.as_mut().set_recording_target(QString::default());
        }
        self.as_mut().rust_mut().origins.remove(&id.to_string());
        self.as_mut()
            .rust_mut()
            .local_shells
            .remove(&id.to_string());
        self.as_mut().rust_mut().terminals.remove(&id.to_string());
        self.as_mut().rust_mut().ssh_auth.remove(&id.to_string());
        self.as_mut()
            .rust_mut()
            .files_started
            .remove(&id.to_string());
        self.as_mut().refresh_terminals();
    }
    pub fn terminal_input(mut self: Pin<&mut Self>, id: &QString, text: &QString, paste: bool) {
        let result = self
            .as_mut()
            .rust_mut()
            .terminals
            .get_mut(&id.to_string())
            .map(|(_, _, t)| t.send(&text.to_string(), paste));
        if let Some(Err(error)) = result {
            self.as_mut().set_notice(QString::from(&error));
        } else if result.is_some() {
            self.as_mut()
                .record_input(&id.to_string(), &text.to_string(), paste);
        }
    }
    /// MultiExec: the same input to several terminals. RDP tabs are not in this map at all.
    pub fn terminal_broadcast(
        mut self: Pin<&mut Self>,
        ids: &QString,
        text: &QString,
        paste: bool,
    ) -> QString {
        let ids: Vec<String> = serde_json::from_str(&ids.to_string()).unwrap_or_default();
        let unique: std::collections::BTreeSet<String> = ids.into_iter().collect();
        let text = text.to_string();
        let (mut sent, mut failed) = (0, 0);
        for id in unique {
            let result = self
                .as_mut()
                .rust_mut()
                .terminals
                .get_mut(&id)
                .map(|(_, _, t)| t.send(&text, paste));
            if matches!(result, Some(Ok(()))) {
                sent += 1;
                // Recording follows only its own target, as with single-terminal input.
                self.as_mut().record_input(&id, &text, paste);
            } else {
                failed += 1;
            }
        }
        if failed > 0 {
            self.as_mut().set_notice(QString::from(&format!(
                "MultiExec: {failed} terminals did not receive this input."
            )));
        }
        QString::from(&serde_json::json!({"sent":sent,"failed":failed}).to_string())
    }
    pub fn scroll_terminal(mut self: Pin<&mut Self>, id: &QString, lines: i32) {
        if let Some((_, _, terminal)) = self.as_mut().rust_mut().terminals.get_mut(&id.to_string())
        {
            terminal.scroll(lines);
        }
    }
    fn refresh(mut self: Pin<&mut Self>) {
        let json = serde_json::to_string(&self.rust().store.sessions).unwrap();
        self.as_mut().set_sessions_json(QString::from(&json));
    }
    pub fn load(mut self: Pin<&mut Self>) {
        // Files fetched to drag out are for one run; a run that ended abruptly leaves them.
        if let Some(root) = default_store_path()
            .ok()
            .and_then(|p| sftp_bridge::drag_root(Some(&p)))
        {
            let _ = std::fs::remove_dir_all(root);
        }
        let loaded = default_store_path().and_then(|p| SessionStore::load(&p).map(|s| (p, s)));
        match loaded {
            Ok((path, store)) => {
                let newer_format = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .is_some_and(|v| {
                        v["sessions"].as_array().is_some_and(|sessions| {
                            sessions
                                .iter()
                                .any(|s| s["settings"]["options"].get("jump_host").is_some())
                        })
                    });
                self.as_mut().rust_mut().backup_pending = path.exists() && !newer_format;
                self.as_mut().rust_mut().store = store;
                self.as_mut().rust_mut().path = Some(path);
                self.as_mut().load_workspace();
                self.as_mut().read_shared_lists();
                // Updates are checked at start only when the person turned that on.
                if self.rust().workspace.preferences.updates.check_at_start {
                    let _ = self.start_update_check();
                }
                self.as_mut().refresh();
                self.as_mut().sync_agent_policy(true);
                let message = if self.rust().store.sessions.is_empty() {
                    "Save your first session to get started."
                } else {
                    "Ready. Double-click a saved session to connect."
                };
                self.as_mut().set_notice(QString::from(message));
            }
            Err(error) => self.as_mut().set_notice(QString::from(&error)),
        }
    }
    fn persist(mut self: Pin<&mut Self>, candidate: SessionStore) -> bool {
        // Shared lists are only read: their sessions are not saved, and one changed is saved as
        // the person's own copy.
        let (candidate, copies) = self.as_ref().own_sessions(candidate);
        let Some(path) = self.rust().path.clone() else {
            self.as_mut().set_notice(QString::from(
                "Sessions could not be loaded. Resolve the file error before saving.",
            ));
            return false;
        };
        match candidate.save(&path) {
            Ok(()) => {
                self.as_mut().rust_mut().backup_pending = false;
                self.as_mut().rust_mut().saved_copy = copies > 0;
                let store = self.as_ref().with_shared(candidate);
                self.as_mut().rust_mut().store = store;
                self.as_mut().refresh();
                if copies > 0 {
                    self.as_mut().set_notice(QString::from(
                        "Saved as your own copy: a shared list is only read here.",
                    ));
                }
                true
            }
            Err(error) => {
                self.as_mut().set_notice(QString::from(&error));
                false
            }
        }
    }
    pub fn save_session(
        mut self: Pin<&mut Self>,
        name: &QString,
        host: &QString,
        port: i32,
        username: &QString,
        protocol: &QString,
        details: &QString,
    ) -> bool {
        let details: SessionDetails = match serde_json::from_str(&details.to_string()) {
            Ok(details) => details,
            Err(error) => {
                self.as_mut()
                    .set_notice(QString::from(&format!("Invalid session settings: {error}")));
                return false;
            }
        };
        let port = match u16::try_from(port) {
            Ok(p) if p > 0 => p,
            _ => {
                self.as_mut()
                    .set_notice(QString::from("Port must be between 1 and 65535."));
                return false;
            }
        };
        // Which installed browser a browser session opens in: empty for LinXTerm's own.
        let outside = match details.browser_open_in.as_deref() {
            None => None,
            Some("") => Some(None),
            Some(key) => match serde_json::from_value::<linxterm_core::outside_browser::Kind>(
                serde_json::Value::String(key.to_string()),
            ) {
                Ok(kind) => Some(Some(kind)),
                Err(_) => {
                    self.as_mut()
                        .set_notice(QString::from(&format!("Unknown browser: {key}")));
                    return false;
                }
            },
        };
        let previous = self
            .rust()
            .store
            .sessions
            .iter()
            .find(|s| s.id == details.id)
            .cloned();
        let settings = match protocol.to_string().as_str() {
            "SSH" => Settings::Ssh {
                username: username.to_string(),
                identity_file: if details.identity_file.is_empty() {
                    None
                } else {
                    Some(details.identity_file)
                },
                options: details.ssh_options.unwrap_or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|s| match &s.settings {
                            Settings::Ssh { options, .. } => Some(options.clone()),
                            _ => None,
                        })
                        .unwrap_or_default()
                }),
            },
            "RDP" => Settings::Rdp {
                save_credentials: match details.rdp_credential_policy.as_deref() {
                    Some("save") => Some(true),
                    Some("never") => Some(false),
                    Some("default") => None,
                    None => previous.as_ref().and_then(|s| match &s.settings {
                        Settings::Rdp {
                            save_credentials, ..
                        } => *save_credentials,
                        _ => None,
                    }),
                    _ => {
                        self.as_mut()
                            .set_notice(QString::from("Invalid RDP password saving policy."));
                        return false;
                    }
                },
                username: username.to_string(),
                domain: details.rdp_domain.clone().unwrap_or_default(),
                dynamic_resolution: details.rdp_dynamic_resolution.unwrap_or(
                    self.rust()
                        .workspace
                        .preferences
                        .rdp_dynamic_resolution_default,
                ),
                clipboard: details
                    .rdp_clipboard
                    .unwrap_or(self.rust().workspace.preferences.rdp_clipboard_default),
                shared_folder: match details.rdp_shared_folder.as_deref() {
                    Some(folder) if folder.trim().is_empty() => None,
                    Some(folder) => Some(folder.trim().to_string()),
                    None => previous.as_ref().and_then(|s| match &s.settings {
                        Settings::Rdp { shared_folder, .. } => shared_folder.clone(),
                        _ => None,
                    }),
                },
                file_helper: details.rdp_file_helper.unwrap_or_else(|| {
                    previous.as_ref().is_some_and(|s| {
                        matches!(
                            s.settings,
                            Settings::Rdp {
                                file_helper: true,
                                ..
                            }
                        )
                    })
                }),
                remote_scale: match details.rdp_remote_scale {
                    Some(0) => None,
                    Some(scale) => Some(scale),
                    None => previous.as_ref().and_then(|s| match &s.settings {
                        Settings::Rdp { remote_scale, .. } => *remote_scale,
                        _ => None,
                    }),
                },
                devices: details.rdp_devices.clone().unwrap_or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|s| match &s.settings {
                            Settings::Rdp { devices, .. } => Some(devices.clone()),
                            _ => None,
                        })
                        .unwrap_or_default()
                }),
                keyboard_layout: match details.rdp_keyboard_layout.as_deref().map(str::trim) {
                    Some("") => None,
                    Some(layout) => Some(layout.to_ascii_uppercase()),
                    None => previous.as_ref().and_then(|s| match &s.settings {
                        Settings::Rdp {
                            keyboard_layout, ..
                        } => keyboard_layout.clone(),
                        _ => None,
                    }),
                },
                all_screens: details.rdp_all_screens.unwrap_or_else(|| {
                    previous.as_ref().is_some_and(|s| {
                        matches!(
                            s.settings,
                            Settings::Rdp {
                                all_screens: true,
                                ..
                            }
                        )
                    })
                }),
                proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
                options: details.rdp_options.clone().unwrap_or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|s| match &s.settings {
                            Settings::Rdp { options, .. } => Some(options.clone()),
                            _ => None,
                        })
                        .unwrap_or_default()
                }),
            },
            "Telnet" => Settings::Telnet {
                username: username.to_string(),
                proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
            },
            "Rlogin" => Settings::Rlogin {
                username: username.to_string(),
            },
            "Rsh" => Settings::Rsh {
                username: username.to_string(),
                command: details
                    .rsh_command
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            },
            "Serial" => {
                let Some(serial) = details.serial.as_ref() else {
                    self.as_mut()
                        .set_notice(QString::from("Choose the serial settings."));
                    return false;
                };
                Settings::Serial {
                    device: host.to_string().trim().to_string(),
                    baud: serial.baud,
                    data_bits: serial.data_bits,
                    parity: serial.parity.clone(),
                    stop_bits: serial.stop_bits,
                    flow: serial.flow.clone(),
                    input: serial.input,
                }
            }
            "Mosh" => Settings::Mosh {
                username: username.to_string(),
            },
            "Xdmcp" => Settings::Xdmcp {},
            "Browser" => {
                let (open_in, usual_profile, identity, keep_history, (chrome, firefox)) = previous
                    .as_ref()
                    .and_then(|s| match &s.settings {
                        Settings::Browser {
                            open_in,
                            usual_profile,
                            identity,
                            keep_history,
                            chrome,
                            firefox,
                            ..
                        } => Some((
                            *open_in,
                            *usual_profile,
                            *identity,
                            *keep_history,
                            (*chrome, *firefox),
                        )),
                        _ => None,
                    })
                    .unwrap_or((None, false, None, None, (false, false)));
                let identity = match details.browser_identity.as_deref() {
                    None => identity,
                    Some(key) => match linxterm_core::browser::Identity::from_key(key) {
                        Ok(chosen) => chosen,
                        Err(problem) => {
                            self.as_mut().set_notice(QString::from(problem.as_str()));
                            return false;
                        }
                    },
                };
                let open_in = match &outside {
                    Some(choice) => *choice,
                    None => open_in,
                };
                let firefox = details
                    .browser_firefox
                    .unwrap_or(firefox && details.browser_chrome != Some(true))
                    && open_in.is_none();
                let chrome =
                    details.browser_chrome.unwrap_or(chrome) && open_in.is_none() && !firefox;
                let its_own = open_in.is_none() && !chrome && !firefox;
                Settings::Browser {
                    url: host.to_string(),
                    keep_signins: details.browser_keep_signins.unwrap_or(false),
                    open_in,
                    usual_profile: open_in.is_some()
                        && details.browser_usual_profile.unwrap_or(usual_profile),
                    proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
                    // An installed browser says what it is itself.
                    identity: identity.filter(|_| its_own),
                    // It keeps its own history too.
                    keep_history: details
                        .browser_keep_history
                        .or(keep_history)
                        .filter(|_| its_own),
                    chrome,
                    firefox,
                }
            }
            "VNC" => Settings::Vnc {
                view_only: details.vnc_view_only.unwrap_or(false),
                clipboard: details.vnc_clipboard.unwrap_or(false),
                pointer: details.vnc_pointer.clone().unwrap_or_default(),
                proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
            },
            "SFTP" => Settings::Sftp {
                username: username.to_string(),
                identity_file: if details.identity_file.is_empty() {
                    None
                } else {
                    Some(details.identity_file.clone())
                },
                options: details.ssh_options.clone().unwrap_or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|s| match &s.settings {
                            Settings::Sftp { options, .. } | Settings::Ssh { options, .. } => {
                                Some(options.clone())
                            }
                            _ => None,
                        })
                        .unwrap_or_default()
                }),
            },
            "FTP" => Settings::Ftp {
                username: username.to_string(),
                security: details
                    .ftp_security
                    .clone()
                    .unwrap_or_else(|| "explicit".to_string()),
                active: details.ftp_active.unwrap_or(false),
                proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
            },
            "File" => Settings::File {
                folder: host.to_string().trim().to_string(),
            },
            "Database" => Settings::Database {
                engine: details.db_engine.clone().unwrap_or_default(),
                username: username.to_string().trim().to_string(),
                database: details
                    .db_database
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                tls: details.db_tls.clone().unwrap_or_default(),
                remember_password: details.db_remember.unwrap_or(false),
                read_only: details.db_read_only.unwrap_or(false),
                production: details.db_production.unwrap_or(false),
                auth: details.db_auth.clone().unwrap_or_default(),
                tunnel: details.db_tunnel.clone().unwrap_or_default(),
            },
            "Aws S3" => Settings::S3 {
                access_key: username.to_string().trim().to_string(),
                region: details
                    .s3_region
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                bucket: details
                    .s3_bucket
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                http: details.s3_http.unwrap_or(false),
                remember_secret: details.s3_remember.unwrap_or(false),
                session_token: details.s3_token.unwrap_or(false),
                proxy: details.ssh_options.as_ref().and_then(|o| o.proxy.clone()),
            },
            "WSL" => Settings::Wsl {
                distribution: host.to_string().trim().to_string(),
            },
            "Shell" => Settings::Shell {
                program: host.to_string().trim().to_string(),
                folder: details
                    .shell_folder
                    .clone()
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            },
            _ => {
                self.as_mut()
                    .set_notice(QString::from("Choose a connection type."));
                return false;
            }
        };
        let mut candidate = self.rust().store.clone();
        let existing = if details.id.is_empty() {
            None
        } else {
            candidate.sessions.iter().position(|s| s.id == details.id)
        };
        if !details.id.is_empty() && existing.is_none() {
            self.as_mut()
                .set_notice(QString::from("The saved session no longer exists."));
            return false;
        }
        let settings_kind = settings.protocol_name();
        let on_this_computer = matches!(
            settings,
            Settings::Serial { .. }
                | Settings::Wsl { .. }
                | Settings::Shell { .. }
                | Settings::File { .. }
        );
        // A browser session's address decides its host and port, and is kept as it was checked.
        let mut settings = settings;
        let web = match &mut settings {
            Settings::Browser { url, .. } => match linxterm_core::browser::parse_address(url) {
                Ok(address) => {
                    *url = address.url.clone();
                    Some(address)
                }
                Err(error) => {
                    self.as_mut().set_notice(QString::from(&error));
                    return false;
                }
            },
            _ => None,
        };
        let mut session = Session {
            id: if details.id.is_empty() {
                candidate.next_id()
            } else {
                details.id
            },
            name: name.to_string(),
            folder: match details.folder {
                Some(folder) => match linxterm_core::session_tree::normalize(&folder) {
                    Ok(folder) => folder,
                    Err(error) => {
                        self.as_mut().set_notice(QString::from(&error));
                        return false;
                    }
                },
                None => previous
                    .as_ref()
                    .map(|s| s.folder.clone())
                    .unwrap_or_default(),
            },
            host: if let Some(web) = &web {
                web.host.clone()
            } else if on_this_computer {
                "localhost".to_string()
            } else {
                host.to_string()
            },
            port: if let Some(web) = &web {
                web.port
            } else if on_this_computer {
                1
            } else {
                port
            },
            settings,
            reconnect: details.reconnect.unwrap_or_else(|| {
                previous
                    .as_ref()
                    .map(|s| s.reconnect.clone())
                    .unwrap_or_default()
            }),
            terminal: details.terminal.unwrap_or_else(|| {
                previous
                    .as_ref()
                    .map(|s| s.terminal.clone())
                    .unwrap_or_default()
            }),
            // Editing a session keeps its tunnels; a session changed to RDP cannot have any.
            tunnels: if matches!(settings_kind, "SSH") {
                previous
                    .as_ref()
                    .map(|s| s.tunnels.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            vpn: match details.vpn {
                Some(vpn) if vpn.is_empty() => None,
                Some(vpn) => Some(vpn),
                None => previous.as_ref().and_then(|s| s.vpn.clone()),
            },
        };
        self.as_mut().rust_mut().last_duplicate = None;
        if let Err(error) = session.validate() {
            self.as_mut().set_notice(QString::from(&error));
            return false;
        }
        // Another saved session that is the same connection is asked about first; the window
        // reads this notice and offers to save anyway or to show that one.
        if !details.allow_duplicate {
            if let Some(identity) = session.identity() {
                if let Some(other) = candidate.sessions.iter().find(|s| {
                    s.id != session.id && s.identity().as_deref() == Some(identity.as_str())
                }) {
                    let found = (other.id.clone(), other.name.clone());
                    self.as_mut().set_notice(QString::from(&format!(
                        "This is the same connection as the saved session \u{201c}{}\u{201d}.",
                        found.1
                    )));
                    self.as_mut().rust_mut().last_duplicate = Some(found);
                    return false;
                }
            }
        }
        let updated = session.clone();
        if let Some(n) = existing {
            if let (
                Settings::Rdp {
                    domain,
                    dynamic_resolution,
                    clipboard,
                    ..
                },
                Settings::Rdp {
                    domain: old_domain,
                    dynamic_resolution: old_dynamic,
                    clipboard: old_clipboard,
                    ..
                },
            ) = (&mut session.settings, &candidate.sessions[n].settings)
            {
                if details.rdp_domain.is_none() {
                    *domain = old_domain.clone();
                }
                if details.rdp_dynamic_resolution.is_none() {
                    *dynamic_resolution = *old_dynamic;
                }
                if details.rdp_clipboard.is_none() {
                    *clipboard = *old_clipboard;
                }
            }
            candidate.sessions[n] = session;
        } else {
            candidate.sessions.push(session);
        }
        if self.as_mut().persist(candidate) {
            let affected: Vec<_> = self
                .rust()
                .origins
                .iter()
                .filter_map(|(id, s)| {
                    s.as_ref()
                        .filter(|s| {
                            s.id == updated.id
                                && s.host == updated.host
                                && s.port == updated.port
                                && s.settings.protocol_name() == updated.settings.protocol_name()
                                && s.reconnect != updated.reconnect
                        })
                        .map(|_| id.clone())
                })
                .collect();
            for id in affected {
                let attempting = self
                    .rust()
                    .reconnects
                    .get(&id)
                    .is_some_and(|r| r.state.attempting);
                if !updated.reconnect.enabled && attempting {
                    self.as_mut().reconnect_action(
                        &QString::from("stop"),
                        &QString::from(serde_json::json!({"id":id}).to_string().as_str()),
                    );
                }
                let mut owner = self.as_mut().rust_mut();
                if let Some(Some(origin)) = owner.origins.get_mut(&id) {
                    origin.reconnect = updated.reconnect.clone();
                }
                if let Some(runtime) = owner.reconnects.get_mut(&id) {
                    let armed = runtime.state.armed;
                    runtime.state = Default::default();
                    runtime.state.armed = armed;
                    if !updated.reconnect.enabled {
                        runtime.state.stop();
                    }
                }
            }
            // A shared session changed is saved as the person's own copy, which persist said.
            if !self.rust().saved_copy {
                self.as_mut().set_notice(QString::from(
                    "Session saved. Authentication stays with the connection client.",
                ));
            }
            true
        } else {
            false
        }
    }
    pub fn remove_session(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let mut store = self.rust().store.clone();
        store.sessions.retain(|s| s.id != id);
        let said = match self.as_mut().save_without(store, &id) {
            Ok(()) => "Session removed.".to_string(),
            Err(error) => error,
        };
        self.as_mut().set_notice(QString::from(&said));
    }
    /// Saves the sessions without the one removed, whose own icon and environment go with it.
    pub(super) fn save_without(
        self: Pin<&mut Self>,
        store: SessionStore,
        removed: &str,
    ) -> Result<(), String> {
        let mut workspace = self.rust().workspace.clone();
        workspace.session_icons.remove(removed);
        workspace.session_environments.remove(removed);
        self.save_grouping(store, workspace)
    }
}
