//! Shared session metadata and launch planning. No connection is made by planning.
pub mod agent_bridge;
pub mod agent_events;
pub mod agent_guide;
pub mod agent_picture;
pub mod agent_prompt;
pub mod agent_setup;
pub mod alert_delivery;
pub mod app_lock;
pub mod approvals;
pub mod audit;
pub mod browser;
pub mod browser_library;
pub mod browser_router;
pub mod chrome;
pub mod chrome_agent;
mod console_job;
pub mod credentials;
pub mod crx;
pub mod database;
pub mod database_prefs;
pub mod directory;
pub mod dnr;
pub mod editor_help;
pub mod editor_languages;
pub mod file_bookmarks;
pub mod file_icons;
pub mod firefox;
pub mod folder_terminal;
pub mod fun;
pub mod highlight;
pub mod install;
pub mod layout;
pub mod live;
pub mod monitoring;
pub mod monitoring_other;
pub mod notify;
pub mod office_tools;
pub mod outside_browser;
pub mod own_environment;
pub mod reach;
pub mod reconnect;
pub mod report_history;
pub mod report_scheduler;
pub mod reports;
pub mod reports_service;
pub mod risk;
pub mod session_words;
pub mod sftp;
pub mod shared_sessions;
pub mod store_app;
pub mod tab_sharing;
pub mod theme;
pub mod trace;
pub mod unix_tools;
pub mod updates;
pub mod workspaces;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
pub mod listening;
pub mod listing;
pub mod local_files;
mod local_ftp;
pub mod local_servers;
pub mod local_ssh;
pub mod local_telnet;
pub mod net_terminal;
pub mod net_tools;
pub mod no_reply;
mod options;
pub mod proxy;
pub mod serial;
pub mod viewer;
pub mod vnc;
pub mod vpn;
pub mod workspace;
pub mod x11;
pub mod x11_windows;
pub use options::{SshOptions, TerminalOptions};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "protocol", rename_all = "snake_case", deny_unknown_fields)]
pub enum Settings {
    Ssh {
        username: String,
        identity_file: Option<String>,
        #[serde(default, skip_serializing_if = "SshOptions::is_default")]
        options: SshOptions,
    },
    Rdp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        save_credentials: Option<bool>,
        username: String,
        domain: String,
        dynamic_resolution: bool,
        clipboard: bool,
        /// One local folder shown inside the remote session; never shared unless set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shared_folder: Option<String>,
        /// Offers the LinXTerm file helper its channel and folder, for the file panel.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        file_helper: bool,
        /// The remote desktop's scale in percent, 100 to 500; none follows this display's scale.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote_scale: Option<u16>,
        /// The keyboard layout the remote computer is told, as a Windows layout id such as
        /// "00000409"; none tells it this computer's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keyboard_layout: Option<String>,
        /// Goes onto every screen of this computer once connected, where it has more than one.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        all_screens: bool,
        /// Sound, microphone, printers and smart cards; only sound plays here unless chosen.
        #[serde(default, skip_serializing_if = "RdpDevices::is_default")]
        devices: RdpDevices,
        /// A SOCKS5 or HTTP proxy without a password. FreeRDP reaches the computer through it under
        /// the computer's own name; Windows' RDP control, which has no proxy setting, connects to a
        /// port on this computer that LinXTerm relays through the proxy.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
        /// Sign-in, start, display, experience and gateway choices.
        #[serde(default, skip_serializing_if = "RdpOptions::is_default")]
        options: RdpOptions,
    },
    Telnet {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
        /// Reached through this; one that needs a password is not offered for Telnet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
    },
    Rlogin {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
    },
    Rsh {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
        command: String,
    },
    Serial {
        device: String,
        baud: u32,
        data_bits: u8,
        parity: String,
        stop_bits: u8,
        flow: String,
        #[serde(default, skip_serializing_if = "serial::InputOptions::is_default")]
        input: serial::InputOptions,
    },
    Mosh {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
    },
    /// A remote desktop's login over XDMCP, in an X server's window of its own.
    Xdmcp {},
    Wsl {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        distribution: String,
    },
    Shell {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        program: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        folder: String,
    },
    Vnc {
        /// Shows the desktop and sends it nothing.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        view_only: bool,
        /// Clipboard text passes between this computer and the desktop; off unless chosen.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        clipboard: bool,
        /// How this computer's pointer looks over the desktop, one of `VNC_POINTERS`; empty follows
        /// Preferences.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        pointer: String,
        /// Reached through this; one that needs a password is not offered for VNC.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
    },
    /// A web page in a tab. The address is checked by `browser::parse_address`.
    Browser {
        url: String,
        /// Cookies and sign-ins are kept between runs; otherwise they end with LinXTerm.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keep_signins: bool,
        /// Opens in this browser installed on the computer instead of in a LinXTerm tab, for sites that
        /// refuse a browser built into another application, or for its extensions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_in: Option<outside_browser::Kind>,
        /// With `open_in`: the browser's usual profile, with the person's own sign-ins and extensions,
        /// instead of one LinXTerm keeps for it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        usual_profile: bool,
        /// A proxy without a password the session goes through: the installed browser's, with LinXTerm's
        /// own profile for it; in LinXTerm's built-in browser, the session's site and the names below
        /// it, through LinXTerm's router (`browser_router`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
        /// In LinXTerm's own browser: the browser sites are told this is, when not LinXTerm's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity: Option<browser::Identity>,
        /// Pages visited join the browser's history and are suggested in its address bar. When it is not
        /// said, as in sessions saved before there was a choice, history goes with the sign-ins.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keep_history: Option<bool>,
        /// The installed Chrome, shown in the session's own LinXTerm tab. Where it cannot
        /// be, LinXTerm's own browser shows the page.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        chrome: bool,
        /// The installed Firefox, in the same way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        firefox: bool,
    },
    /// Files only, over SSH: the same sign-in as an SSH session, with no terminal.
    Sftp {
        username: String,
        identity_file: Option<String>,
        #[serde(default, skip_serializing_if = "SshOptions::is_default")]
        options: SshOptions,
    },
    /// This computer's own files, in the file panel. Empty starts in the home folder.
    File {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        folder: String,
    },
    /// Amazon S3, or a service speaking its protocol. The secret key is never in the session.
    S3 {
        access_key: String,
        region: String,
        /// Empty lists every bucket the key can see.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        bucket: String,
        /// Without TLS, for a service on the person's own network.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        http: bool,
        /// Keeps the secret key in the system vault.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember_secret: bool,
        /// Temporary credentials: a session token is asked for at each connection, and never kept.
        /// Keys from Amazon's security token service (starting `ASIA`) ask for one anyway.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        session_token: bool,
        /// Every request goes through this; its password is asked for at each connection.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
    },
    Ftp {
        /// Empty means signing in anonymously.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
        /// `explicit`, `implicit` or `none`.
        security: String,
        /// The server connects back to this computer for each transfer.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        active: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proxy: Option<proxy::Proxy>,
    },
    /// A database server, or a SQLite file on this computer. The password is never kept here.
    Database {
        /// postgresql, mysql, sqlserver, sqlite, oracle, or an engine speaking one's protocol: see
        /// `database::ENGINES` and `database::SPEAKS`.
        engine: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
        /// The database to use; for SQLite, the file.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        database: String,
        /// How the connection is encrypted: prefer (empty), require, verify or off.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tls: String,
        /// Keeps the password in the system vault.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember_password: bool,
        /// The connection may read and not change anything.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        read_only: bool,
        /// A Production database: a change is asked about before it runs.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        production: bool,
        /// How to sign in: empty for an account and password; for SQL Server, integrated (this
        /// computer's own sign-in) or windows (a Windows account and its password, on Windows).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        auth: String,
        /// The id of a saved SSH session to reach the server through; empty to reach it directly.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tunnel: String,
    },
}

impl Settings {
    pub fn protocol_name(&self) -> &'static str {
        match self {
            Self::Ssh { .. } => "SSH",
            Self::Rdp { .. } => "RDP",
            Self::Telnet { .. } => "Telnet",
            Self::Rlogin { .. } => "Rlogin",
            Self::Rsh { .. } => "Rsh",
            Self::Serial { .. } => "Serial",
            Self::Mosh { .. } => "Mosh",
            Self::Xdmcp { .. } => "Xdmcp",
            Self::Wsl { .. } => "WSL",
            Self::Shell { .. } => "Shell",
            Self::Ftp { .. } => "FTP",
            Self::File { .. } => "File",
            Self::S3 { .. } => "S3",
            Self::Sftp { .. } => "SFTP",
            Self::Vnc { .. } => "VNC",
            Self::Browser { .. } => "Browser",
            Self::Database { .. } => "Database",
        }
    }
    /// Runs in a terminal tab with no sign-in of LinXTerm's own. Reconnecting is only ever by
    /// request for these, and they have no file connection.
    pub fn is_direct_terminal(&self) -> bool {
        !matches!(
            self,
            Self::Ssh { .. }
                | Self::Rdp { .. }
                | Self::Ftp { .. }
                | Self::File { .. }
                | Self::S3 { .. }
                | Self::Sftp { .. }
                | Self::Vnc { .. }
                | Self::Browser { .. }
        )
    }
    /// Whether a browser session's pages join the history; never for one in an installed browser, which
    /// keeps its own.
    pub fn keeps_history(&self) -> bool {
        matches!(
            self,
            Self::Browser { keep_signins, keep_history, open_in: None, .. }
                if keep_history.unwrap_or(*keep_signins)
        )
    }
    /// Runs something on this computer, so it is local access as far as agents are concerned.
    pub fn runs_locally(&self) -> bool {
        matches!(
            self,
            Self::Wsl { .. } | Self::Shell { .. } | Self::File { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub host: String,
    pub port: u16,
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "TerminalOptions::is_default")]
    pub terminal: TerminalOptions,
    #[serde(
        default,
        skip_serializing_if = "reconnect::ReconnectOptions::is_default"
    )]
    pub reconnect: reconnect::ReconnectOptions,
    /// Saved definitions only: a tunnel starts when the user asks, never on connecting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tunnels: Vec<SavedTunnel>,
    /// A saved VPN, by its id in `vpn.json`, that the session goes through: LinXTerm's own client
    /// reaches the computer through the VPN's SOCKS5 port, or a port forwarded through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vpn: Option<String>,
}
/// What an RDP session lets the remote computer use of this one. Sound plays here by default, as
/// RDP clients do; the rest stays private unless chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RdpDevices {
    /// "local" plays the remote computer's sound here, "remote" leaves it there, "off" plays none.
    pub audio: String,
    pub microphone: bool,
    pub printers: bool,
    pub smart_cards: bool,
    /// This computer's serial and parallel ports.
    pub ports: bool,
    /// Every drive of this computer, beside or instead of one shared folder.
    pub drives: bool,
}
impl Default for RdpDevices {
    fn default() -> Self {
        Self {
            audio: "local".into(),
            microphone: false,
            printers: false,
            smart_cards: false,
            ports: false,
            drives: false,
        }
    }
}
impl RdpDevices {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

/// How an RDP session signs in, starts, looks and is reached, beyond its basics.
/// Each choice keeps the earlier behaviour until it is made, apart from the desktop experience,
/// which now asks for font smoothing too. Desktop composition stays off unless chosen, and Windows'
/// RDP control is never asked for it: with it, the control made LinXTerm crash on quitting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RdpOptions {
    /// The computer's console session, as `mstsc /admin` connects.
    pub admin_console: bool,
    /// A program started in place of the desktop, and the folder it starts in. Windows starts it
    /// only where its policy allows a start program.
    pub start_program: String,
    pub start_folder: String,
    /// When the computer's certificate cannot be checked: "warn" asks, "refuse" does not connect.
    pub server_check: String,
    /// Where Windows key combinations such as Alt+Tab go: "fullscreen" (to the remote computer in
    /// full screen only), "remote" (always) or "local" (never).
    pub key_combinations: String,
    /// A fixed size for the remote desktop, as width and height, used when it does not follow the
    /// tab; none takes the tab's size when connecting.
    pub resolution: Option<[u16; 2]>,
    /// Colour depth in bits: 15, 16, 24 or 32.
    pub colour_depth: u8,
    /// The desktop experience: each is shown when true.
    pub wallpaper: bool,
    pub font_smoothing: bool,
    pub visual_styles: bool,
    pub window_drag: bool,
    pub animations: bool,
    pub composition: bool,
    /// A saved SSH session, by its id, that the connection goes through: LinXTerm signs in to it
    /// and carries the RDP connection over it.
    pub ssh_gateway: String,
    /// A Remote Desktop Gateway, as host or host:port, signed in to with the session's account.
    pub rd_gateway: String,
}
impl Default for RdpOptions {
    fn default() -> Self {
        Self {
            admin_console: false,
            start_program: String::new(),
            start_folder: String::new(),
            server_check: "warn".into(),
            key_combinations: "fullscreen".into(),
            resolution: None,
            colour_depth: 32,
            wallpaper: true,
            font_smoothing: true,
            visual_styles: true,
            window_drag: true,
            animations: true,
            composition: false,
            ssh_gateway: String::new(),
            rd_gateway: String::new(),
        }
    }
}
impl RdpOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    /// The RDP performance flags for the desktop experience, as both clients take them.
    pub fn performance_flags(&self) -> u32 {
        let mut flags = 0;
        if !self.wallpaper {
            flags |= 0x1;
        }
        if !self.window_drag {
            flags |= 0x2;
        }
        if !self.animations {
            flags |= 0x4;
        }
        if !self.visual_styles {
            flags |= 0x8;
        }
        if self.font_smoothing {
            flags |= 0x80;
        }
        if self.composition {
            flags |= 0x100;
        }
        flags
    }
    /// The RD Gateway as host and port; 443 unless named.
    pub fn rd_gateway_address(&self) -> Option<(String, u16)> {
        let text = self.rd_gateway.trim();
        if text.is_empty() {
            return None;
        }
        match text.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') || host.ends_with(']') => Some((
                host.trim_matches(['[', ']']).to_string(),
                port.parse().ok()?,
            )),
            _ => Some((text.trim_matches(['[', ']']).to_string(), 443)),
        }
    }
    pub fn validate(&self, has_proxy: bool) -> Result<(), String> {
        if !["warn", "refuse"].contains(&self.server_check.as_str()) {
            return Err("Choose whether to be asked or not to connect when the computer's certificate cannot be checked.".into());
        }
        if !["fullscreen", "remote", "local"].contains(&self.key_combinations.as_str()) {
            return Err("Choose where Windows key combinations go: in full screen only, always to the remote computer, or to this computer.".into());
        }
        if ![15, 16, 24, 32].contains(&self.colour_depth) {
            return Err("Choose a colour depth of 15, 16, 24 or 32 bits.".into());
        }
        if let Some([width, height]) = self.resolution {
            if !(640..=8192).contains(&width) || !(480..=8192).contains(&height) {
                return Err("Choose a remote desktop size from 640 × 480 to 8192 × 8192.".into());
            }
        }
        for (value, name) in [
            (&self.start_program, "Start program"),
            (&self.start_folder, "Start folder"),
        ] {
            clean_field(value, name)?;
            if value.chars().count() > 1024 {
                return Err(format!("{name} is longer than 1024 characters."));
            }
        }
        if !self.start_folder.is_empty() && self.start_program.is_empty() {
            return Err("A start folder is used with a start program.".into());
        }
        if !self.ssh_gateway.is_empty()
            && (self.ssh_gateway.len() > 64
                || !self
                    .ssh_gateway
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-'))
        {
            return Err("The SSH gateway must be one of the saved SSH sessions.".into());
        }
        if !self.rd_gateway.is_empty() {
            let valid = self.rd_gateway.len() <= 260
                && !self
                    .rd_gateway
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '@')
                && self
                    .rd_gateway_address()
                    .is_some_and(|(host, port)| !host.is_empty() && port > 0);
            if !valid {
                return Err(
                    "Enter the Remote Desktop Gateway as a host name, or host:port.".into(),
                );
            }
        }
        let ways = usize::from(has_proxy)
            + usize::from(!self.ssh_gateway.is_empty())
            + usize::from(!self.rd_gateway.is_empty());
        if ways > 1 {
            return Err("An RDP session reaches its computer one way: directly, or through a proxy, an SSH gateway or a Remote Desktop Gateway.".into());
        }
        Ok(())
    }
}
/// Limits a session's saved list; the live limit per connection is separate.
pub const MAX_SAVED_TUNNELS: usize = 32;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedTunnel {
    pub name: String,
    pub forward: sftp::ForwardSpec,
    /// When it starts by itself; by default only when asked. Saved only when set.
    #[serde(default, skip_serializing_if = "TunnelStart::is_manual")]
    pub start: TunnelStart,
    /// Connects again after the connection is lost; for tunnels started without a tab.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reconnect: bool,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TunnelStart {
    #[default]
    Manual,
    /// With the session's tab, once its files connection is ready.
    Connect,
    /// When LinXTerm starts, a connection the user has confirmed they want.
    Launch,
}
impl TunnelStart {
    pub fn is_manual(&self) -> bool {
        *self == Self::Manual
    }
}

fn clean_network_user(username: &str) -> Result<(), String> {
    clean_field(username, "Username")?;
    if username.len() > 256 {
        return Err("The username must be at most 256 bytes.".into());
    }
    Ok(())
}

/// A shared folder is a full local path on Windows or Linux, never a network share.
pub fn shared_folder_rule(folder: &str) -> Result<(), String> {
    clean_field(folder, "Shared folder")?;
    let bytes = folder.as_bytes();
    let windows = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unix = folder.starts_with('/') && !folder.starts_with("//");
    if !(windows || unix) {
        return Err("Shared folder must be a full local path, such as C:\\Users\\me\\Share or /home/me/share.".into());
    }
    if folder.chars().count() > 1024 {
        return Err("Shared folder path is longer than 1024 characters.".into());
    }
    if folder.split(['/', '\\']).any(|part| part == "..") {
        return Err("Shared folder path must not contain '..'.".into());
    }
    Ok(())
}

fn clean_field(value: &str, name: &str) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err(format!("{name} contains a control character"));
    }
    Ok(())
}

/// The address a host name is compared by: without brackets or a final dot, in small letters.
fn plain_host(host: &str) -> String {
    host.trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_lowercase()
}

impl Session {
    /// What makes two saved sessions the same connection: their kind, address,
    /// port and user, with case ignored in the address and the user, and an RDP account's domain
    /// taken with it. None for a session with no address to compare, such as a local shell.
    pub fn identity(&self) -> Option<String> {
        let host = plain_host(&self.host);
        let user = |u: &str| u.trim().to_lowercase();
        let who = match &self.settings {
            Settings::Ssh { username, .. }
            | Settings::Sftp { username, .. }
            | Settings::Ftp { username, .. }
            | Settings::Telnet { username, .. }
            | Settings::Rlogin { username }
            | Settings::Rsh { username, .. }
            | Settings::Mosh { username, .. } => user(username),
            Settings::Rdp {
                username, domain, ..
            } => {
                if username.contains('\\') || domain.trim().is_empty() {
                    user(username)
                } else {
                    user(&format!("{}\\{}", domain.trim(), username.trim()))
                }
            }
            Settings::Vnc { .. } => String::new(),
            Settings::Database {
                engine,
                username,
                database,
                ..
            } => format!("{engine}/{}/{}", user(username), database.trim()),
            Settings::S3 {
                access_key, bucket, ..
            } => format!("{}/{}", access_key.trim(), bucket.trim()),
            Settings::Serial { device, .. } => {
                return Some(format!("Serial {}", device.trim().to_lowercase()))
            }
            _ => return None,
        };
        if host.is_empty() {
            return None;
        }
        Some(format!(
            "{} {who}@{host}:{}",
            self.settings.protocol_name(),
            self.port
        ))
    }
}

/// Saved sessions that are the same connection, in groups of two or more, each in the order saved.
pub fn duplicate_groups(sessions: &[Session]) -> Vec<Vec<usize>> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, session) in sessions.iter().enumerate() {
        let Some(identity) = session.identity() else {
            continue;
        };
        match groups.iter_mut().find(|(key, _)| *key == identity) {
            Some((_, members)) => members.push(index),
            None => groups.push((identity, vec![index])),
        }
    }
    groups
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .map(|(_, members)| members)
        .collect()
}

impl Session {
    /// The kinds LinXTerm reaches itself over TCP can go through a VPN, never with a proxy too.
    fn validate_vpn(&self, vpn: &str) -> Result<(), String> {
        if vpn.is_empty()
            || vpn.len() > 64
            || !vpn.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("The VPN must be one of the saved VPNs.".into());
        }
        let proxied = match &self.settings {
            Settings::Ssh { options, .. } | Settings::Sftp { options, .. } => {
                if !options.jump_host.is_empty() {
                    return Err(
                        "A session through a VPN cannot also go through a jump host.".into(),
                    );
                }
                options.proxy.is_some()
            }
            Settings::Rdp { proxy, options, .. } => {
                if !options.ssh_gateway.is_empty() || !options.rd_gateway.is_empty() {
                    return Err("A session through a VPN cannot also go through a gateway.".into());
                }
                proxy.is_some()
            }
            Settings::Telnet { proxy, .. }
            | Settings::Vnc { proxy, .. }
            | Settings::S3 { proxy, .. } => proxy.is_some(),
            Settings::Ftp { proxy, active, .. } => {
                if *active {
                    return Err(
                        "Active mode has the server connect back, which a VPN's port cannot carry."
                            .into(),
                    );
                }
                proxy.is_some()
            }
            Settings::Browser {
                open_in,
                usual_profile,
                proxy,
                ..
            } => {
                if open_in.is_none() || *usual_profile {
                    return Err("A browser session goes through a VPN when it opens in an installed browser with LinXTerm's own profile for it: LinXTerm's built-in browser has one network setting for all its tabs.".into());
                }
                proxy.is_some()
            }
            other => {
                return Err(format!(
                    "A {} session cannot go through a VPN.",
                    other.protocol_name()
                ))
            }
        };
        if proxied {
            return Err("A session goes through a VPN or a proxy, not both.".into());
        }
        Ok(())
    }

    /// This session as it connects through a VPN's SOCKS5 port on this computer: names are
    /// looked up by the VPN's own name servers.
    pub fn through_vpn_socks(&self, port: u16) -> Session {
        let mut routed = self.clone();
        let socks = Some(proxy::Proxy {
            kind: proxy::ProxyKind::Socks5,
            host: "127.0.0.1".into(),
            port,
            username: String::new(),
        });
        match &mut routed.settings {
            Settings::Ssh { options, .. } | Settings::Sftp { options, .. } => options.proxy = socks,
            Settings::Telnet { proxy, .. }
            | Settings::Vnc { proxy, .. }
            | Settings::Rdp { proxy, .. }
            | Settings::S3 { proxy, .. }
            | Settings::Ftp { proxy, .. }
            | Settings::Browser { proxy, .. } => *proxy = socks,
            _ => {}
        }
        routed.vpn = None;
        routed
    }
    /// Every connection starts here: a session that goes through a VPN is routed into it first, by
    /// whoever holds the VPN. One that was not is refused, so that nothing goes around its VPN by
    /// forgetting it.
    pub fn routed(&self) -> Result<(), String> {
        match &self.vpn {
            None => Ok(()),
            Some(_) => Err(format!(
                "{} goes through a VPN that is not connected here. Connect the VPN in LinXTerm's window and use the session there.",
                self.name
            )),
        }
    }
    /// Whether a person had this RDP session go another way than straight to its computer.
    pub fn reached_indirectly(&self) -> bool {
        self.vpn.is_some()
            || matches!(&self.settings, Settings::Rdp { proxy, options, .. }
                if proxy.is_some() || !options.ssh_gateway.is_empty())
    }
    /// Whether `other` is this session as it goes through its VPN, by whatever port.
    pub fn goes_as(&self, other: &Session) -> bool {
        let proxy = match &other.settings {
            Settings::Ssh { options, .. } | Settings::Sftp { options, .. } => &options.proxy,
            _ => return false,
        };
        proxy
            .as_ref()
            .is_some_and(|p| self.through_vpn_socks(p.port).settings == other.settings)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("Session id must contain letters, digits or hyphens".into());
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            return Err("Session name must contain 1–120 characters".into());
        }
        clean_field(&self.name, "Name")?;
        clean_field(&self.folder, "Folder")?;
        self.terminal.validate()?;
        self.reconnect.validate()?;
        if self.host.is_empty()
            || self.host.len() > 253
            || self.host.starts_with('-')
            || !self.host.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | ':' | '[' | ']')
            })
        {
            return Err("Enter a hostname or IP address without a URL, username or spaces".into());
        }
        if self.port == 0 {
            return Err("Port must be between 1 and 65535".into());
        }
        if !self.tunnels.is_empty() && !matches!(self.settings, Settings::Ssh { .. }) {
            return Err("Only SSH sessions can have saved tunnels.".into());
        }
        if self.tunnels.len() > MAX_SAVED_TUNNELS {
            return Err("A session can save at most 32 tunnels.".into());
        }
        let mut names = HashSet::new();
        for tunnel in &self.tunnels {
            if tunnel.name.trim().is_empty() || tunnel.name.chars().count() > 120 {
                return Err("A tunnel name must contain 1–120 characters.".into());
            }
            clean_field(&tunnel.name, "Tunnel name")?;
            if !names.insert(tunnel.name.as_str()) {
                return Err(format!("A saved tunnel is already called {}.", tunnel.name));
            }
            tunnel.forward.validate()?;
        }
        if let Some(vpn) = &self.vpn {
            self.validate_vpn(vpn)?;
        }
        match &self.settings {
            Settings::Ssh {
                username,
                identity_file,
                options,
            }
            | Settings::Sftp {
                username,
                identity_file,
                options,
            } => {
                options.validate()?;
                clean_field(username, "Username")?;
                if let Some(path) = identity_file {
                    clean_field(path, "Identity file")?;
                    if path.is_empty() {
                        return Err("Identity file must be a path or null".into());
                    }
                }
            }
            Settings::Rdp {
                remote_scale,
                keyboard_layout,
                devices,
                ..
            } if remote_scale.is_some_and(|s| !(100..=500).contains(&s))
                || !["local", "remote", "off"].contains(&devices.audio.as_str())
                || keyboard_layout
                    .as_deref()
                    .is_some_and(|l| l.len() != 8 || !l.bytes().all(|b| b.is_ascii_hexdigit())) =>
            {
                return Err("Choose a remote scale from 100 to 500 percent, and a keyboard layout as eight hexadecimal digits.".into());
            }
            Settings::Rdp {
                username,
                domain,
                shared_folder,
                proxy,
                options,
                ..
            } => {
                clean_field(username, "Username")?;
                clean_field(domain, "Domain")?;
                options.validate(proxy.is_some())?;
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                    if proxy.needs_password() {
                        return Err(
                            "An RDP session cannot use a proxy that asks for a password.".into(),
                        );
                    }
                    if proxy.kind == proxy::ProxyKind::Socks4 {
                        return Err("An RDP session can use a SOCKS5 or HTTP proxy.".into());
                    }
                }
                if let Some(folder) = shared_folder {
                    shared_folder_rule(folder)?;
                }
            }
            Settings::Telnet { username, proxy } => {
                clean_network_user(username)?;
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                    // A terminal tab has no place to ask for it before the connection opens.
                    if proxy.needs_password() {
                        return Err(
                            "A Telnet session cannot use a proxy that asks for a password.".into(),
                        );
                    }
                }
            }
            Settings::Rlogin { username } => {
                clean_network_user(username)?;
            }
            Settings::Rsh { username, command } => {
                clean_network_user(username)?;
                clean_field(command, "Command")?;
                if command.trim().is_empty() {
                    return Err("Rsh runs one command. Enter the command to run.".into());
                }
                if command.len() > 4096 {
                    return Err("The command must be at most 4096 bytes.".into());
                }
            }
            Settings::Serial {
                device,
                baud,
                data_bits,
                parity,
                stop_bits,
                flow,
                ..
            } => serial::validate(device, *baud, *data_bits, parity, *stop_bits, flow)?,
            Settings::Mosh { username } => {
                clean_network_user(username)?;
                if username.chars().any(char::is_whitespace) || username.starts_with('-') {
                    return Err("A Mosh username cannot hold spaces or start with a dash.".into());
                }
            }
            Settings::Xdmcp {} => {
                if self.host.starts_with('-') || self.host.chars().any(char::is_whitespace) {
                    return Err("An XDMCP host cannot start with a dash or hold spaces.".into());
                }
            }
            Settings::Wsl { distribution } => {
                clean_field(distribution, "Distribution")?;
                if distribution.len() > 128 || distribution.starts_with('-') {
                    return Err("Enter the name of a WSL distribution.".into());
                }
            }
            Settings::Vnc { proxy, pointer, .. } => {
                if !pointer.is_empty() && !VNC_POINTERS.contains(&pointer.as_str()) {
                    return Err("Choose how the pointer looks over a VNC desktop.".into());
                }
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                    if proxy.needs_password() {
                        return Err(
                            "A VNC session cannot use a proxy that asks for a password.".into()
                        );
                    }
                }
            }
            Settings::Browser {
                url,
                open_in,
                usual_profile,
                proxy,
                identity,
                chrome,
                firefox,
                ..
            } => {
                browser::parse_address(url)?;
                if *chrome && *firefox {
                    return Err("Choose Chrome or Firefox in this tab, not both.".into());
                }
                if (*chrome || *firefox) && open_in.is_some() {
                    return Err(
                        "Choose a browser in this tab or one in a window of its own, not both."
                            .into(),
                    );
                }
                if identity.is_some() && open_in.is_some() {
                    return Err("An installed browser tells sites what it is itself: what sites are told can be chosen for LinXTerm's own browser.".into());
                }
                if *usual_profile && open_in.is_none() {
                    return Err(
                        "The usual profile belongs to another browser: choose which one.".into(),
                    );
                }
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                    if proxy.needs_password() {
                        return Err(
                            "A browser session cannot use a proxy that asks for a password.".into(),
                        );
                    }
                    if *usual_profile {
                        return Err("A proxy needs LinXTerm's own profile for the browser: its usual profile may already be open with its own settings.".into());
                    }
                }
            }
            Settings::Ftp {
                username,
                security,
                active,
                proxy,
            } => {
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                    if *active {
                        return Err(
                            "Active mode has the server connect back, which a proxy cannot carry."
                                .into(),
                        );
                    }
                }
                clean_network_user(username)?;
                if !matches!(security.as_str(), "explicit" | "implicit" | "none") {
                    return Err("Choose how to secure this FTP connection.".into());
                }
            }
            Settings::File { folder } => {
                clean_field(folder, "Folder")?;
                if folder.len() > 4096 {
                    return Err("The folder must be at most 4096 bytes.".into());
                }
            }
            Settings::S3 {
                access_key,
                region,
                bucket,
                proxy,
                ..
            } => {
                if let Some(proxy) = proxy {
                    proxy.validate()?;
                }
                if access_key.is_empty()
                    || access_key.len() > 128
                    || !access_key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    return Err("Enter the access key ID.".into());
                }
                if region.is_empty()
                    || region.len() > 64
                    || !region
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    return Err("Enter a region, such as us-east-1.".into());
                }
                if bucket.len() > 255
                    || !bucket
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    return Err(
                        "A bucket name holds letters, digits, dots, dashes and underscores.".into(),
                    );
                }
            }
            Settings::Database {
                engine,
                username,
                database,
                tls,
                auth,
                tunnel,
                ..
            } => {
                if !tunnel
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    return Err("Choose a saved SSH session for the tunnel.".into());
                }
                if engine == "sqlite" && !tunnel.is_empty() {
                    return Err("A SQLite file is on this computer, so it needs no tunnel.".into());
                }
                if !database::ENGINES.iter().any(|e| e.0 == engine) {
                    return Err("Choose the kind of database.".into());
                }
                clean_field(database, "Database")?;
                if database.len() > 4096 {
                    return Err("The database must be at most 4096 bytes.".into());
                }
                if engine == "sqlite" {
                    if database.is_empty() {
                        return Err("Choose the SQLite file.".into());
                    }
                } else if engine == "oracle"
                    && (database.is_empty()
                        || !database
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "._$#-".contains(c)))
                {
                    return Err("Enter the Oracle service name, such as FREEPDB1.".into());
                }
                if engine != "sqlite" {
                    clean_network_user(username)?;
                    if username.is_empty() && auth != "integrated" {
                        return Err("Enter the account to sign in with.".into());
                    }
                }
                if !matches!(auth.as_str(), "" | "integrated" | "windows")
                    || (!auth.is_empty() && engine != "sqlserver")
                {
                    return Err("That way of signing in is offered for SQL Server only.".into());
                }
                if !matches!(tls.as_str(), "" | "prefer" | "require" | "verify" | "off") {
                    return Err("Choose how to encrypt this connection.".into());
                }
                if engine == "oracle" && tls == "require" {
                    return Err("Oracle checks the certificate whenever it encrypts with TLS: choose Always, certificate checked.".into());
                }
                if engine == "oracle" && tls == "verify" && !tunnel.is_empty() {
                    return Err("Through a tunnel, Oracle's certificate check fails on the server's name: reach it directly to encrypt with TLS.".into());
                }
            }
            Settings::Shell { program, folder } => {
                clean_field(program, "Program")?;
                clean_field(folder, "Folder")?;
                if program.len() > 1024 || folder.len() > 1024 {
                    return Err("The program and folder must each be at most 1024 bytes.".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionStore {
    pub schema_version: u32,
    pub sessions: Vec<Session>,
    /// Logins and key files that sessions can share; never passwords. Saved only when set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<Identity>,
}

/// A login and key used by several sessions: changing it here changes them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_file: Option<String>,
}

impl Identity {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 80
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err("An identity needs a simple id.".into());
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            return Err("An identity's name must contain 1–120 characters.".into());
        }
        clean_field(&self.name, "Identity name")?;
        clean_network_user(&self.username)?;
        if self.username.starts_with('-') || self.username.contains(char::is_whitespace) {
            return Err("Enter a login without spaces.".into());
        }
        if let Some(path) = &self.identity_file {
            clean_field(path, "Private key")?;
            if path.is_empty() || path.starts_with('-') || path.chars().count() > 1024 {
                return Err("Enter the path of the private key.".into());
            }
        }
        Ok(())
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            sessions: Vec::new(),
            identities: Vec::new(),
        }
    }
}

impl Session {
    /// The session as the file connection sees it. An SFTP session signs in exactly as an SSH session
    /// does, so it is given to the file connection as one, and everything there serves both.
    pub fn for_files(&self) -> Session {
        let mut session = self.clone();
        if let Settings::Sftp {
            username,
            identity_file,
            options,
        } = &self.settings
        {
            session.settings = Settings::Ssh {
                username: username.clone(),
                identity_file: identity_file.clone(),
                options: options.clone(),
            };
        }
        session
    }
    /// An RDP session's computer reached through its own OpenSSH Server instead of the file
    /// helper: the same host and account, on `port`, unless the person names another account.
    /// Only a person's request in the window uses it; nothing about it is saved.
    pub fn rdp_over_ssh(&self, port: u16, username: Option<&str>) -> Result<Session, String> {
        let Settings::Rdp {
            username: account,
            domain,
            proxy,
            options,
            ..
        } = &self.settings
        else {
            return Err("Only an RDP session's computer is reached this way.".into());
        };
        if !options.ssh_gateway.is_empty() {
            return Err("This session goes through an SSH gateway, which its computer's OpenSSH Server is not reached through. Use the file helper.".into());
        }
        if port == 0 {
            return Err("Choose the OpenSSH Server's port.".into());
        }
        let username = match username.map(str::trim) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ if domain.is_empty() || account.contains(['\\', '@']) => account.clone(),
            _ => format!("{domain}\\{account}"),
        };
        if username.is_empty() {
            return Err("Enter the account to sign in to the OpenSSH Server with.".into());
        }
        let mut session = self.clone();
        session.port = port;
        session.settings = Settings::Ssh {
            username,
            identity_file: None,
            options: SshOptions {
                proxy: proxy.clone(),
                ..SshOptions::default()
            },
        };
        session.tunnels.clear();
        session.terminal = TerminalOptions::default();
        session.reconnect = reconnect::ReconnectOptions::default();
        session.validate()?;
        Ok(session)
    }
}

impl Session {
    /// Settles what a session from another computer names there by an id, which can be something
    /// else's here: what came with it is found under its new id, and the rest is to be chosen again.
    /// Nothing it brings starts by itself. Says whether something is to be chosen again.
    pub(crate) fn settle_here(
        &mut self,
        sessions: &std::collections::BTreeMap<String, String>,
        logins: &std::collections::BTreeMap<String, String>,
    ) -> bool {
        let mut unmet = false;
        let mut through = |id: &mut String| {
            if !id.is_empty() {
                *id = match sessions.get(id).filter(|new| new.len() <= 64) {
                    Some(new) => new.clone(),
                    None => {
                        unmet = true;
                        NOT_BROUGHT.into()
                    }
                };
            }
        };
        match &mut self.settings {
            Settings::Rdp { options, .. } => through(&mut options.ssh_gateway),
            Settings::Database { tunnel, .. } => through(tunnel),
            Settings::Ssh { options, .. } | Settings::Sftp { options, .. } => {
                options.identity = logins.get(&options.identity).cloned().unwrap_or_default();
            }
            _ => {}
        }
        if let Some(vpn) = &mut self.vpn {
            *vpn = NOT_BROUGHT.into();
            unmet = true;
        }
        self.terminal.startup_macro = None;
        for tunnel in &mut self.tunnels {
            tunnel.start = Default::default();
        }
        unmet
    }
}

impl SessionStore {
    /// Adds or changes an identity, and every session that follows it.
    pub fn put_identity(&mut self, identity: Identity) -> Result<(), String> {
        identity.validate()?;
        if self
            .identities
            .iter()
            .any(|i| i.id != identity.id && i.name.eq_ignore_ascii_case(&identity.name))
        {
            return Err("Another identity already has that name.".into());
        }
        for session in &mut self.sessions {
            let (Settings::Ssh {
                username,
                identity_file,
                options,
            }
            | Settings::Sftp {
                username,
                identity_file,
                options,
            }) = &mut session.settings
            else {
                continue;
            };
            if options.identity == identity.id {
                *username = identity.username.clone();
                *identity_file = identity.identity_file.clone();
            }
        }
        match self.identities.iter_mut().find(|i| i.id == identity.id) {
            Some(existing) => *existing = identity,
            None => self.identities.push(identity),
        }
        Ok(())
    }
    /// Sessions that followed it keep their login and key, and stop following.
    pub fn remove_identity(&mut self, id: &str) -> Result<(), String> {
        let before = self.identities.len();
        self.identities.retain(|i| i.id != id);
        if self.identities.len() == before {
            return Err("That identity no longer exists.".into());
        }
        for session in &mut self.sessions {
            if let Settings::Ssh { options, .. } | Settings::Sftp { options, .. } =
                &mut session.settings
            {
                if options.identity == id {
                    options.identity.clear();
                }
            }
        }
        Ok(())
    }
    pub fn next_identity_id(&self) -> String {
        (1..)
            .map(|n| format!("identity-{n}"))
            .find(|id| !self.identities.iter().any(|i| &i.id == id))
            .unwrap()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "Unsupported session format version {}",
                self.schema_version
            ));
        }
        let mut ids = HashSet::new();
        for session in &self.sessions {
            session.validate()?;
            if !ids.insert(&session.id) {
                return Err(format!("Duplicate session id: {}", session.id));
            }
        }
        let mut ids = HashSet::new();
        for identity in &self.identities {
            identity.validate()?;
            if !ids.insert(&identity.id) {
                return Err(format!("Duplicate identity id: {}", identity.id));
            }
        }
        Ok(())
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let store: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        store.validate()?;
        Ok(store)
    }

    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Cannot read sessions: {e}")),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = self.to_json()?;
        let parent = path.parent().ok_or("Session path has no parent")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&path, &json)
            .map_err(|e| format!("Cannot commit session update: {e}"))
    }

    pub fn next_id(&self) -> String {
        new_id("session", |id| self.sessions.iter().any(|s| s.id == id))
    }

    /// The chosen sessions as a file of their own, with only the shared logins they follow.
    pub fn portion(&self, chosen: impl Fn(&Session) -> bool) -> Self {
        let sessions: Vec<Session> = self
            .sessions
            .iter()
            .filter(|s| chosen(s))
            .cloned()
            .collect();
        let used = |identity: &Identity| {
            sessions.iter().any(|s| {
                matches!(&s.settings, Settings::Ssh { options, .. } | Settings::Sftp { options, .. }
                    if options.identity == identity.id)
            })
        };
        Self {
            schema_version: self.schema_version,
            identities: self
                .identities
                .iter()
                .filter(|i| used(i))
                .cloned()
                .collect(),
            sessions,
        }
    }

    /// Adds another file's sessions, under `folder` when one is given, each with an id of its own.
    /// Those that go through each other still do, and shared logins come with them. Gives how many
    /// were added, and how many go through something that was not in the file.
    pub fn take_in(&mut self, incoming: Self, folder: &str) -> Result<(usize, usize), String> {
        let (count, most) = (incoming.sessions.len(), 10_000);
        if self.sessions.len() + count > most {
            return Err(format!("Import would exceed {most} saved sessions."));
        }
        let mut next = self.clone();
        let mut logins = std::collections::BTreeMap::new();
        for mut login in incoming.identities {
            let old = login.id.clone();
            let same = next.identities.iter().find(|i| {
                i.name == login.name
                    && i.username == login.username
                    && i.identity_file == login.identity_file
            });
            let id = match same {
                Some(same) => same.id.clone(),
                None => {
                    let name = login.name.chars().take(110).collect::<String>();
                    let mut n = 2;
                    while next
                        .identities
                        .iter()
                        .any(|i| i.name.eq_ignore_ascii_case(&login.name))
                    {
                        login.name = format!("{name} ({n})");
                        n += 1;
                    }
                    login.id = next.next_identity_id();
                    let id = login.id.clone();
                    next.put_identity(login)?;
                    id
                }
            };
            logins.insert(old, id);
        }
        let mut ids = std::collections::BTreeMap::new();
        for session in &incoming.sessions {
            let id = new_id("session", |id| {
                next.sessions.iter().any(|s| s.id == id) || ids.values().any(|v| v == id)
            });
            ids.insert(session.id.clone(), id);
        }
        let mut unmet = 0;
        for mut session in incoming.sessions {
            session.id = ids[&session.id].clone();
            unmet += usize::from(session.settle_here(&ids, &logins));
            if session.folder.is_empty() {
                session.folder = folder.into();
            } else if !folder.is_empty() {
                session.folder = session_tree::join(folder, &session.folder);
            }
            next.sessions.push(session);
        }
        next.validate()?;
        *self = next;
        Ok((count, unmet))
    }
}

/// An id nothing saved has had before. One that was given out again would hand a deleted session's
/// desktop shortcut, or what goes through it, to whatever was made next.
pub(crate) fn new_id(kind: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut random = [0u8; 8];
    loop {
        if getrandom::fill(&mut random).is_err() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            random = (now.as_nanos() as u64).to_be_bytes();
        }
        let id = format!("{kind}-{:010x}", u64::from_be_bytes(random) >> 24);
        if !taken(&id) {
            return id;
        }
    }
}

/// Stands for a session or VPN that did not come with an imported one. Nothing has this id, so what
/// goes through it says that it is no longer saved instead of going another way.
pub const NOT_BROUGHT: &str = "not-brought";

/// Creates a folder and any missing folders above it. On Linux the folders it creates are the
/// owner's alone (0700): LinXTerm's data holds connection metadata and audit records. Folders that
/// already exist keep their permissions.
pub fn create_private_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(path)
    }
}

/// Makes the data folder private on Linux before anything writes to it (a new user's
/// ~/.config/LinXTerm was created readable by everyone, kept out only by the home folder's own mode).
pub fn prepare_data_folder() {
    if let Some(folder) = default_store_path()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
    {
        let _ = create_private_folder(&folder);
    }
}

/// How this computer's pointer can look over a VNC desktop, which usually shows a pointer of its own.
pub const VNC_POINTERS: [&str; 4] = ["dot", "crosshair", "arrow", "none"];

pub fn default_store_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("LINXTERM_DATA_DIR") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err("LINXTERM_DATA_DIR must be absolute".into());
        }
        return Ok(path.join("sessions.json"));
    }
    #[cfg(windows)]
    let root =
        store_app::data_root().or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from));
    #[cfg(target_os = "macos")]
    let root =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    root.map(|p| p.join("LinXTerm").join("sessions.json"))
        .ok_or_else(|| "Cannot locate application data directory".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    Windows,
    Linux,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaunchPlan {
    pub executable: String,
    pub arguments: Vec<String>,
    pub presentation: &'static str,
}

/// Bootstrap integration only: clients run separately, without a shell command string.
/// Embedded terminal/RDP engines will replace this adapter without changing session storage.
/// The same session with X11 forwarding off: what an SSH tab starts while LinXTerm's settings do
/// not allow X11.
pub fn without_x11(session: &Session) -> Session {
    let mut session = session.clone();
    if let Settings::Ssh { options, .. } = &mut session.settings {
        options.forward_x11 = false;
    }
    session
}

pub fn ssh_arguments(session: &Session) -> Result<Vec<String>, String> {
    session.validate()?;
    let Settings::Ssh {
        username,
        identity_file,
        options,
    } = &session.settings
    else {
        return Err("This session is not SSH.".into());
    };
    let mut args = vec!["-p".into(), session.port.to_string()];
    if !username.is_empty() {
        args.extend(["-l".into(), username.clone()]);
    }
    if let Some(path) = identity_file {
        args.extend(["-i".into(), path.clone()]);
    }
    if options.compression {
        args.push("-C".into());
    }
    if !options.jump_host.is_empty() {
        args.extend(["-J".into(), options.jump_host.clone()]);
    }
    if options.forward_x11 {
        args.push("-X".into());
    }
    if options.forward_agent {
        args.push("-A".into());
    }
    if !options.command.is_empty() {
        args.push("-t".into());
    }
    // Off leaves it to the person's own SSH configuration.
    if let Some(seconds) = options.keepalive() {
        args.extend(["-o".into(), format!("ServerAliveInterval={seconds}")]);
    }
    if options.connect_timeout != 0 {
        args.extend([
            "-o".into(),
            format!("ConnectTimeout={}", options.connect_timeout),
        ]);
    }
    let host = session
        .host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&session.host);
    args.extend(["--".into(), host.to_string()]);
    if !options.command.is_empty() {
        args.push(options.command.clone());
    }
    Ok(args)
}

pub fn launch_plan(session: &Session, platform: HostPlatform) -> Result<LaunchPlan, String> {
    // The outside client would connect directly, which is what the proxy was set to prevent.
    if matches!(&session.settings, Settings::Ssh { options, .. } if options.proxy.is_some()) {
        return Err("A session with a proxy opens only in a LinXTerm tab.".into());
    }
    // mstsc and xfreerdp would be given the computer alone, and would reach for it directly.
    if matches!(&session.settings, Settings::Rdp { proxy, options, .. }
        if proxy.is_some() || !options.ssh_gateway.is_empty() || !options.rd_gateway.is_empty())
    {
        return Err("A session with a proxy or a gateway opens only in a LinXTerm tab.".into());
    }
    session.routed()?;
    session.validate()?;
    let plan = match &session.settings {
        settings @ (Settings::Telnet { .. }
        | Settings::Rlogin { .. }
        | Settings::Rsh { .. }
        | Settings::Serial { .. }
        | Settings::Mosh { .. }
        | Settings::Xdmcp { .. }
        | Settings::Wsl { .. }
        | Settings::Shell { .. }
        | Settings::Vnc { .. }
        | Settings::Browser { .. }
        | Settings::Ftp { .. }
        | Settings::File { .. }
        | Settings::S3 { .. }
        | Settings::Database { .. }
        | Settings::Sftp { .. }) => {
            return Err(format!(
                "{} runs in a LinXTerm terminal tab, so there is nothing to launch separately.",
                settings.protocol_name()
            ))
        }
        Settings::Ssh { .. } => {
            let args = ssh_arguments(session)?;
            match platform {
                HostPlatform::Windows => LaunchPlan {
                    executable: "ssh.exe".into(),
                    arguments: args,
                    presentation: "external-console",
                },
                HostPlatform::Linux => {
                    let mut terminal_args = vec!["--separate".into(), "-e".into(), "ssh".into()];
                    terminal_args.extend(args);
                    LaunchPlan {
                        executable: "konsole".into(),
                        arguments: terminal_args,
                        presentation: "external-terminal",
                    }
                }
            }
        }
        Settings::Rdp {
            username,
            domain,
            dynamic_resolution,
            clipboard,
            ..
        } => {
            let endpoint = if session.host.contains(':') && !session.host.starts_with('[') {
                format!("[{}]:{}", session.host, session.port)
            } else {
                format!("{}:{}", session.host, session.port)
            };
            match platform {
                HostPlatform::Windows => {
                    // mstsc owns authentication and clipboard/display settings in this bootstrap adapter.
                    LaunchPlan {
                        executable: "mstsc.exe".into(),
                        arguments: vec![format!("/v:{endpoint}")],
                        presentation: "external-desktop",
                    }
                }
                HostPlatform::Linux => {
                    let mut args = vec![format!("/v:{endpoint}")];
                    if !username.is_empty() {
                        args.push(format!("/u:{username}"));
                    }
                    if !domain.is_empty() {
                        args.push(format!("/d:{domain}"));
                    }
                    if *dynamic_resolution {
                        args.push("/dynamic-resolution".into());
                    }
                    args.push(
                        if *clipboard {
                            "+clipboard"
                        } else {
                            "-clipboard"
                        }
                        .into(),
                    );
                    LaunchPlan {
                        executable: "xfreerdp3".into(),
                        arguments: args,
                        presentation: "external-desktop",
                    }
                }
            }
        }
    };
    Ok(plan)
}

/// What `wsl.exe` lists. Empty off Windows, or when it does not answer in a few seconds.
pub fn wsl_distributions() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let child = std::process::Command::new("wsl.exe")
            .args(["--list", "--quiet"])
            .creation_flags(NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(child) = child else {
            return Vec::new();
        };
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait_with_output());
        });
        match wait.recv_timeout(std::time::Duration::from_secs(4)) {
            Ok(Ok(output)) if output.status.success() => parse_wsl_list(&output.stdout),
            _ => Vec::new(),
        }
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// `wsl.exe` writes UTF-16.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_wsl_list(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = (0..bytes.len() / 2)
        .map(|index| u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]))
        .collect();
    String::from_utf16_lossy(&units)
        .lines()
        .map(|line| line.trim().trim_matches('\u{feff}').to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// What one area of LinXTerm offers today, as the About box's roadmap shows it.
#[derive(Serialize)]
pub struct Feature {
    pub name: &'static str,
    /// One of [`AVAILABLE`], [`MORE_TO_COME`] and [`PLANNED`].
    pub state: &'static str,
    pub status: &'static str,
}
/// Usable today, as described.
pub const AVAILABLE: &str = "Available";
/// Usable today, with the parts named after "remain" still to come.
pub const MORE_TO_COME: &str = "Available · more to come";
/// Not usable yet.
pub const PLANNED: &str = "Planned";

pub fn features() -> Vec<Feature> {
    [
        (
            "Sessions",
            AVAILABLE,
            "Saved sessions in folders with icons, tab colours and desktop shortcuts; passwords kept in the system's own credential store, shown and moved to another computer only after a master password; import from MobaXterm, PuTTY, OpenSSH, WinSCP and FileZilla without any passwords",
        ),
        (
            "SSH",
            AVAILABLE,
            "Built-in terminal with jump hosts, proxies, tunnels and agent forwarding; the file panel follows the shell's folder",
        ),
        (
            "RDP",
            AVAILABLE,
            "Remote desktops inside tabs on Windows and Linux: clipboard, resizing to the window or a fixed size, colour depth, the desktop experience, the console session, a start program, Windows key combinations, every screen of the computer, and reconnecting; sound, microphone, printers, smart cards, ports, every drive or one folder; files through LinXTerm's helper, the computer's OpenSSH Server or its shares; proxies, SSH gateways, Remote Desktop Gateways and VPNs; screenshots, input and macros for AI agents",
        ),
        (
            "Files",
            AVAILABLE,
            "SFTP, SCP, FTP and FTPS, Amazon S3 and this computer in the file panel and in two-pane File tabs, with a transfer queue, dragging between panes, two folders of one server side by side, comparing and synchronising folders, copying straight between servers, mirroring with a preview of every deletion, and a text editor with tabs that shows what changed before it is saved, compares a file with the one on the server, on another system or on this computer, knows a file's language, keeps its indenting and shows its colours, for 38 languages and those a person adds",
        ),
        (
            "Remote monitoring",
            AVAILABLE,
            "The processor, memory, network, every filesystem, uptime, temperature, open files and users of Linux, the BSDs and Windows servers, remembered for each system, where the disk space under a folder goes, and reports that poll every chosen system in each round, by hand for a time or on a schedule, with alerts on measurements and on processes followed by name, such as one that stops, a system that does not answer tried again, runs side by side and a history kept for the days chosen; scheduled reports can go on polling while LinXTerm is closed, in a background program a person switches on",
        ),
        (
            "AI agents",
            AVAILABLE,
            "LinXTerm's MCP server, with access granted explicitly, approvals a person answers and a risk meter that scores each line an agent sends and stops a session that goes too far, for terminals, several tabs at once, files and folder comparisons, RDP and VNC desktops, browser pages, Database tabs, the window's panes, tabs and tab groups, layouts, saved sessions and macros, saved tunnels, local servers, reports, the network tools, file-panel bookmarks and pushed events, with a table of what agents can use; a person's own settings and secrets stay in the window",
        ),
        (
            "Tunnels and proxies",
            AVAILABLE,
            "Local, remote and SOCKS tunnels that can start with their session; SOCKS and HTTP proxies for SSH, FTP, S3, Telnet, VNC, RDP and browser sessions, in an installed browser or LinXTerm's own, where a session's proxy carries its site and one proxy can carry every other page",
        ),
        (
            "Panes and layouts",
            AVAILABLE,
            "One, two or four terminal panes, tabs that detach into windows, named layouts, reopening the last workspace, marks on tabs with new output, the bell or a watched silence, and tab groups with a drop-down for their tabs",
        ),
        (
            "Macros and MultiExec",
            AVAILABLE,
            "Recorded and edited terminal macros with waits, import and export, a session's startup macro, macros for VNC and RDP desktops, and typing into many terminals at once",
        ),
        (
            "VNC",
            AVAILABLE,
            "A built-in view with keyboard, mouse, clipboard and VeNCrypt encryption, shared with AI agents when granted",
        ),
        (
            "Telnet, Rlogin, Rsh and serial",
            AVAILABLE,
            "Built-in terminal sessions without an outside client; the network ones are unencrypted by design",
        ),
        (
            "Mosh, WSL and shells",
            AVAILABLE,
            "Terminal tabs running the installed mosh client, a WSL distribution, or a chosen program in a chosen folder",
        ),
        (
            "Browser",
            AVAILABLE,
            "Web pages in tabs through an optional Chromium engine, with favourites, history and downloads straight to a connected system, extensions from the Chrome Web Store whose blocking rules LinXTerm applies, so ad blockers work; the installed Chrome or Firefox inside the tab, or a session opened in any installed browser",
        ),
        (
            "Databases",
            AVAILABLE,
            "Database sessions for PostgreSQL, MariaDB and MySQL, SQL Server, Oracle (its client downloaded when first needed) and SQLite files, and CockroachDB, YugabyteDB, Amazon Redshift, TiDB and SingleStore through PostgreSQL's or MySQL's protocol: the databases, schemas, tables, views, procedures and columns in the side panel, a query editor above a results grid that sorts, filters, copies and exports, transactions, Production sessions that ask first, read-only sessions, Windows and Kerberos sign-ins for SQL Server, SSH tunnels, passwords in the vault, and agents' tools with sql approval rules, and a table's rows edited in the grid, reviewed and applied in a transaction",
        ),
        (
            "Local servers",
            AVAILABLE,
            "HTTP, TFTP, FTP, SSH with SFTP, and Telnet servers on this computer, started and stopped by a person",
        ),
        (
            "Network tools",
            AVAILABLE,
            "Port verify (the ports you name), name lookup, ping, trace route, Wake on LAN, listening ports with their programs, comparing two text files, a file viewer for text, pictures and hex, an ASCII table, SSH key generation, a text editor and a hex editor for files on this computer, a server's TLS certificate checked, and a subnet calculator",
        ),
        (
            "Look",
            AVAILABLE,
            "Dark and light, following the system or chosen; themes from a folder or zip with their own colours, rounded corners, borders and background pictures, glass, shadows, gradients, icon sets, fonts and terminal colours, nine built in, words and patterns highlighted in every terminal with a pattern guide and tester, a theme builder with a live preview, export and a checker, and a safe start",
        ),
        (
            "X11 and XDMCP",
            AVAILABLE,
            "An installed X server started for forwarded X11 programs, or the desktop's own on Linux, and XDMCP sessions drawn in their tab with Xvnc (TigerVNC on Linux, Cygwin's on Windows) or in an X server's window; LinXTerm bundles no X server",
        ),
        (
            "Unix tools and packages",
            AVAILABLE,
            "The Unix environments on this computer (Git for Windows, MSYS2, Cygwin, WSL, or Linux itself) as shells in tabs, packages searched, installed, removed and updated with their own manager in a tab, and BusyBox for Windows downloaded on request and checked against its published SHA-256",
        ),
        (
            "Updates",
            AVAILABLE,
            "Updating LinXTerm from within it: a manifest signed with Ed25519, at an address built in or set in Configuration, checked only when asked or at start if chosen, each package downloaded and checked by size and SHA-256 and installed by the person, with the built-in tools pinned per release; on Ubuntu and Kubuntu, LinXTerm's own update source brings new versions with the system's updates",
        ),
        (
            "Signing on Linux",
            MORE_TO_COME,
            "Ubuntu's own updates check LinXTerm: its update source is signed with LinXTerm's key, whose fingerprint is published, and apt refuses a list or a package that was changed on the way; signatures on the AppImage and on the other downloads, which have published SHA-256 checksums today, remain",
        ),
        (
            "Signing on Windows",
            PLANNED,
            "Today the programs carry LinXTerm's name and version but no signature, so Windows says at the first start that the publisher is unknown, and each download has a published SHA-256 to check. Two ways are prepared: SignPath Foundation, which signs open-source programs free of charge under its own name, and is asked once LinXTerm has been in use for a while; and LinXTerm in the Microsoft Store, where Microsoft signs it, built and checked and waiting for version 1.0. A new signature does not end Windows' warning at once, a Store installation has none",
        ),
        (
            "Signing on the Mac",
            PLANNED,
            "Today the preview for Apple silicon has no signature Apple knows, so macOS asks a person to allow each new version once, under Privacy & Security, and can ask again about passwords kept in the Keychain. A signature with an Apple Developer ID and Apple's own check of each version, called notarising, end both; they need a paid developer account",
        ),
        (
            "VPN connections",
            AVAILABLE,
            "GlobalProtect, Cisco AnyConnect, FortiGate SSL VPN and WireGuard built in: a portal, gateway or server signed in to with a password and a one-time code, or on the company's web page for GlobalProtect (SAML), and WireGuard with keys from an imported configuration; certificates checked or trusted by fingerprint, and each VPN reached through a SOCKS5 port and forwarded ports on this computer alone, in LinXTerm's own network stack, without changing this computer's routes; passwords kept in the vault once a VPN connects; saved sessions go through a VPN, which is connected first, and agents list, connect and forward once a person agrees",
        ),
        (
            "Shared sessions",
            AVAILABLE,
            "A team's saved sessions read from a shared file or folder, under Shared in the sidebar and changed only as each person's own copy; and a terminal tab shared live with another LinXTerm, over TLS with the certificate and a one-time code in the invitation, each guest let in by the host to watch or to type",
        ),
        (
            "Problem reports",
            AVAILABLE,
            "A trace of what LinXTerm does while a person makes a problem happen again, saved as one file to attach to a report: actions and their times, connections' states, notices, Qt's warnings, pauses and crashes, with application details only (no passwords, terminal text or pictures, and names, hosts, addresses and paths as labels), reviewed before sending; it can go on after a restart for a problem at start or a crash, and agents can start and stop one",
        ),
    ]
    .into_iter()
    .map(|(name, state, status)| Feature {
        name,
        state,
        status,
    })
    .collect()
}

/// Runs a connection's work, so that a fault in it ends that connection with a message rather than
/// leaving its tab waiting for ever. A trace, when one is kept, has the fault itself.
pub(crate) fn contained<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err("LinXTerm met a fault of its own, so this connection was ended. Connect again; if it happens again, turn on traces and report it.".into())
    })
}

pub mod session_tree;
pub mod shortcuts;
pub mod terminal;
pub mod terminal_colors;
pub mod terminal_compat;
pub mod terminal_input;
pub mod terminal_log;
pub mod text_compare;

pub mod desktop;
pub mod import;
pub mod import_passwords;
pub mod mac_app;
pub mod web_fetch;

/// The version in the `VERSION` file a package puts beside its programs (or up to two folders above),
/// such as `1.0.0`; none in a development build.
pub fn package_version() -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.ancestors()
                .skip(1)
                .take(3)
                .map(|dir| dir.join("VERSION"))
                .chain(mac_app::resources(&exe).map(|r| r.join("VERSION")))
                .find_map(|file| std::fs::read_to_string(file).ok())
        })
        .map(|text| {
            text.trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || ".-+".contains(*c))
                .take(64)
                .collect::<String>()
        })
        .filter(|version| !version.is_empty())
}
