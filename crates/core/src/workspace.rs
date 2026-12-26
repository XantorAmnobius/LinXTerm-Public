//! Desktop preferences and explicitly recorded terminal macros. No Qt dependency.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};
/// Icons a session can show in the sidebar instead of its protocol's.
pub const SESSION_ICONS: &[&str] = &[
    "ssh",
    "rdp",
    "vnc",
    "telnet",
    "serial",
    "mosh",
    "wsl",
    "terminal",
    "servers",
    "network",
    "globe",
    "user",
    "key",
    "tools",
    "system",
    "files",
    "xserver",
    "session",
    "database",
    "db-postgresql",
    "db-mysql",
    "db-sqlserver",
    "db-oracle",
    "db-sqlite",
];

fn is_true(value: &bool) -> bool {
    *value
}
fn is_false(value: &bool) -> bool {
    !*value
}
fn is_default_scrollback(value: &u32) -> bool {
    *value == DEFAULT_SCROLLBACK_LINES
}
fn is_zero(value: &u16) -> bool {
    *value == 0
}
const DEFAULT_SERIAL_BAUD: u32 = 9600;
fn default_serial_baud(value: &u32) -> bool {
    *value == DEFAULT_SERIAL_BAUD
}
fn default_vnc_pointer(value: &str) -> bool {
    value == "dot"
}
fn default_ftp_security(value: &str) -> bool {
    value == "explicit"
}
fn is_default_scheme(value: &str) -> bool {
    value == crate::terminal_colors::DEFAULT_SCHEME
}
/// What ends a word for double-click selection in a terminal, besides line ends.
pub const DEFAULT_WORD_SEPARATORS: &str = " \t'\"()[]{}<>,;|`";
fn is_default_separators(value: &str) -> bool {
    value == DEFAULT_WORD_SEPARATORS
}
fn hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
pub const DEFAULT_SCROLLBACK_LINES: u32 = 10_000;
pub const DRAWING_CHOICES: [&str; 3] = ["automatic", "graphics", "software"];
pub const MOST_SCROLLBACK_LINES: u32 = 100_000;
pub const MOST_PASTE_DELAY_MS: u16 = 2_000;
/// File connections open at once (file panels, File tabs and hosts carrying tunnels): the default,
/// and the most a person may choose (eight, fixed, before).
pub const DEFAULT_FILE_CONNECTIONS: u16 = 16;
pub const MOST_FILE_CONNECTIONS: u16 = 64;
fn is_default_file_connections(value: &u16) -> bool {
    *value == DEFAULT_FILE_CONNECTIONS
}
fn is_default_listed_items(value: &u32) -> bool {
    *value == crate::listing::DEFAULT
}
/// What the remote monitoring strip can show.
pub const MONITORING_FIELDS: [&str; 15] = [
    "host", "os", "cpu", "load", "procs", "ram", "swap", "temp", "files", "users", "upload",
    "download", "uptime", "disk", "nfs",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub ui_font_family: String,
    pub ui_font_size: u8,
    pub ui_font_weight: u16,
    pub ui_font_italic: bool,
    pub ui_text_rendering: String,
    pub control_density: String,
    /// How the window is drawn: "automatic" uses the graphics card when a real one is found and
    /// software otherwise, "graphics" uses any graphics card there is, and "software" never does.
    /// It applies when LinXTerm starts.
    pub drawing: String,
    pub control_height: u8,
    pub checkbox_size: u8,
    pub control_padding: u8,
    pub fullscreen_bar_pinned: bool,
    pub font_family: String,
    pub font_size: u8,
    pub foreground: String,
    pub background: String,
    pub backspace_ctrl_h: bool,
    pub sidebar_width: u16,
    pub sidebar_visible: bool,
    pub toolbar_captions: bool,
    pub right_click_paste: bool,
    pub warn_multiline_paste: bool,
    pub auto_copy_selection: bool,
    /// Only saved when off, so that older versions, which refuse unknown fields, can read the file.
    #[serde(skip_serializing_if = "is_true")]
    pub mouse_reporting: bool,
    /// Whether starting offers to reopen the last workspace. Saved only when off; the workspace is
    /// still recorded as it changes, so turning this back on offers the one last open.
    #[serde(skip_serializing_if = "is_true")]
    pub reopen_offer: bool,
    /// Whether switching workspaces in a window slides the new one in. Saved
    /// only when off, so that older versions read the file.
    #[serde(skip_serializing_if = "is_true")]
    pub slide_workspaces: bool,
    // The same for these: only saved once changed.
    #[serde(skip_serializing_if = "is_default_scrollback")]
    pub scrollback_lines: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub paste_delay_ms: u16,
    /// Whether a paste is marked as one when the program asks (bracketed paste). Off, the program
    /// sees it as typing: Bash then does not highlight it, and each line runs as it arrives, so
    /// the multiline paste warning matters more. Only saved when on.
    #[serde(skip_serializing_if = "is_false")]
    pub bracketed_paste: bool,
    /// Whether the file editor opens maximized: it does when it was maximized when last closed.
    #[serde(skip_serializing_if = "is_false")]
    pub editor_maximized: bool,
    /// Whether the left panel hides itself to its icon strip, sliding out over the tabs while it
    /// is used, instead of staying pinned beside them.
    #[serde(skip_serializing_if = "is_false")]
    pub sidebar_autohide: bool,
    /// The proxy every page of the built-in browser goes through, apart from sites on this computer
    /// and sessions with a proxy of their own. Never one that asks for a password.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_proxy: Option<crate::proxy::Proxy>,
    /// LinXTerm's look: empty follows the system's light or dark setting, "dark" or "light" keeps
    /// to one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub appearance: String,
    /// The theme drawn over the look: empty for none, a built-in theme's id or an imported one's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub theme: String,
    /// The first theme applied told the person how to start without it; once is enough.
    #[serde(skip_serializing_if = "is_false")]
    pub theme_notice_seen: bool,
    #[serde(skip_serializing_if = "is_default_scheme")]
    pub color_scheme: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub log_folder: String,
    #[serde(skip_serializing_if = "is_false")]
    pub log_all_terminals: bool,
    pub confirm_exit: bool,
    pub confirm_tab_close: bool,
    pub ssh_default_username: String,
    /// 0 is the standard interval; see `SshOptions::keepalive`.
    pub ssh_keepalive: u16,
    pub ssh_keepalive_off: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub ssh_connect_timeout: u16,
    pub ssh_compression: bool,
    pub ssh_forward_x11: bool,
    /// Whether SSH sessions may forward X11 at all. Off unless a person turns it on,
    /// whatever a saved or imported session asks for; X11 forwarding lets the server reach this
    /// computer's display. Saved only when on.
    #[serde(skip_serializing_if = "is_false")]
    pub x11_allowed: bool,
    #[serde(skip_serializing_if = "crate::reconnect::ReconnectOptions::is_default")]
    pub reconnect_default: crate::reconnect::ReconnectOptions,
    #[serde(skip_serializing_if = "is_true")]
    pub rdp_clipboard_default: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub rdp_dynamic_resolution_default: bool,
    /// Agent forwarding for new SSH sessions.
    #[serde(skip_serializing_if = "is_false")]
    pub ssh_forward_agent: bool,
    /// Scale for new RDP sessions in percent; zero follows the display.
    #[serde(skip_serializing_if = "is_zero")]
    pub rdp_remote_scale_default: u16,
    /// Keyboard layout id for new RDP sessions; empty follows this computer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rdp_keyboard_layout_default: String,
    #[serde(skip_serializing_if = "crate::RdpDevices::is_default")]
    pub rdp_devices_default: crate::RdpDevices,
    #[serde(skip_serializing_if = "is_false")]
    pub rdp_file_helper_default: bool,
    #[serde(skip_serializing_if = "default_ftp_security")]
    pub ftp_security_default: String,
    #[serde(skip_serializing_if = "default_serial_baud")]
    pub serial_baud_default: u32,
    #[serde(skip_serializing_if = "is_false")]
    pub vnc_view_only_default: bool,
    /// One of `VNC_POINTERS`, for VNC sessions that do not choose their own.
    #[serde(skip_serializing_if = "default_vnc_pointer")]
    pub vnc_pointer: String,
    pub tab_numbers: bool,
    pub tab_close_buttons: bool,
    pub menu_visible: bool,
    pub toolbar_visible: bool,
    pub toolbar_order: Vec<String>,
    /// The fill of progress bars as #rrggbb, or empty for the theme's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub progress_color: String,
    /// How file panels put names in order: "windows" (capitals and small letters alike, numbers by
    /// value) or "linux" (by character). Empty is Windows order.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file_name_order: String,
    pub new_tab_action: String,
    pub close_last_tab_exits: bool,
    pub password_policy: String,
    /// How many file connections may be open at once, 1 to [`MOST_FILE_CONNECTIONS`]. Each SSH tab's
    /// file panel is one, so this also bounds SSH tabs with their files.
    #[serde(skip_serializing_if = "is_default_file_connections")]
    pub file_connections: u16,
    /// The most items a folder shows in the file panels, the local file list and the database
    /// tree; zero for no limit. See [`crate::listing`].
    #[serde(skip_serializing_if = "is_default_listed_items")]
    pub listed_items: u32,
    /// Remote monitoring for a system's first connection; a choice made since is kept per system.
    #[serde(skip_serializing_if = "is_false")]
    pub monitoring_default: bool,
    /// Alt sets the eighth bit of an ASCII character instead of sending Escape before it.
    #[serde(skip_serializing_if = "is_false")]
    pub alt_meta: bool,
    /// The remote monitoring strip's fields, in order; empty shows the usual ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub monitoring_fields: Vec<String>,
    /// Keypad keys send application sequences when a program asks for them (DECKPAM), as with
    /// NumLock off; otherwise they type what is on them.
    #[serde(skip_serializing_if = "is_false")]
    pub keypad_application: bool,
    #[serde(skip_serializing_if = "is_default_separators")]
    pub word_separators: String,
    /// The sixteen colours, changed from the scheme's; empty means the scheme's own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    /// Words and patterns coloured in terminals; LinXTerm's starter sets until changed.
    #[serde(skip_serializing_if = "crate::highlight::Highlighting::is_default")]
    pub highlighting: crate::highlight::Highlighting,
    /// Shared session lists, read from a team's file or folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_sessions: Vec<crate::shared_sessions::Source>,
    /// Where updates are published and the key that signs them; empty until set.
    #[serde(skip_serializing_if = "crate::updates::Settings::is_default")]
    pub updates: crate::updates::Settings,
    /// The page Help › Record a trace opens to report a problem; empty for the
    /// project's own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub report_page: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            ui_font_family: String::new(),
            ui_font_size: 12,
            ui_font_weight: 400,
            ui_font_italic: false,
            ui_text_rendering: "native".into(),
            control_density: "balanced".into(),
            drawing: "automatic".into(),
            control_height: 28,
            checkbox_size: 18,
            control_padding: 8,
            fullscreen_bar_pinned: false,
            font_family: if cfg!(windows) {
                "Consolas"
            } else if cfg!(target_os = "macos") {
                "Menlo"
            } else {
                "DejaVu Sans Mono"
            }
            .into(),
            font_size: 14,
            foreground: "#dedede".into(),
            background: "#202020".into(),
            backspace_ctrl_h: false,
            sidebar_width: 240,
            sidebar_visible: true,
            toolbar_captions: true,
            right_click_paste: false,
            warn_multiline_paste: true,
            auto_copy_selection: false,
            mouse_reporting: true,
            reopen_offer: true,
            slide_workspaces: true,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            paste_delay_ms: 0,
            bracketed_paste: false,
            editor_maximized: false,
            sidebar_autohide: false,
            browser_proxy: None,
            appearance: String::new(),
            theme: String::new(),
            theme_notice_seen: false,
            progress_color: String::new(),
            file_name_order: String::new(),
            color_scheme: crate::terminal_colors::DEFAULT_SCHEME.into(),
            log_folder: String::new(),
            log_all_terminals: false,
            confirm_exit: true,
            confirm_tab_close: true,
            ssh_default_username: String::new(),
            ssh_keepalive: 0,
            ssh_keepalive_off: false,
            ssh_connect_timeout: 0,
            ssh_compression: false,
            ssh_forward_x11: false,
            x11_allowed: false,
            reconnect_default: crate::reconnect::ReconnectOptions::default(),
            rdp_clipboard_default: true,
            rdp_dynamic_resolution_default: true,
            ssh_forward_agent: false,
            rdp_remote_scale_default: 0,
            rdp_keyboard_layout_default: String::new(),
            rdp_devices_default: crate::RdpDevices::default(),
            rdp_file_helper_default: false,
            ftp_security_default: "explicit".into(),
            serial_baud_default: DEFAULT_SERIAL_BAUD,
            vnc_view_only_default: false,
            vnc_pointer: "dot".into(),
            tab_numbers: true,
            tab_close_buttons: true,
            menu_visible: true,
            toolbar_visible: true,
            toolbar_order: [
                "session",
                "terminal",
                "rdp",
                "tools",
                "sessions",
                "view",
                "split",
                "multiexec",
                "tunnel",
                "packages",
                "close-all",
                "settings",
                "help",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            new_tab_action: "menu".into(),
            close_last_tab_exits: false,
            alt_meta: false,
            monitoring_fields: Vec::new(),
            keypad_application: false,
            word_separators: DEFAULT_WORD_SEPARATORS.into(),
            palette: Vec::new(),
            highlighting: Default::default(),
            shared_sessions: Vec::new(),
            updates: Default::default(),
            report_page: String::new(),
            password_policy: "ask".into(),
            file_connections: DEFAULT_FILE_CONNECTIONS,
            listed_items: crate::listing::DEFAULT,
            monitoring_default: false,
        }
    }
}
impl Preferences {
    pub fn export_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(&Configuration {
            schema_version: 1,
            preferences: self.clone(),
        })
        .map_err(|e| e.to_string())
    }
    pub fn import_json(text: &str) -> Result<Self, String> {
        let file: Configuration = serde_json::from_str(text)
            .map_err(|e| format!("Invalid LinXTerm configuration: {e}"))?;
        if file.schema_version != 1 {
            return Err("Unsupported configuration version.".into());
        }
        file.preferences.validate()?;
        Ok(file.preferences)
    }
    pub fn validate(&self) -> Result<(), String> {
        self.highlighting.validate()?;
        crate::shared_sessions::validate_all(&self.shared_sessions)?;
        self.updates.validate()?;
        crate::trace::check_report_page(&self.report_page)?;
        if let Some(proxy) = &self.browser_proxy {
            proxy.validate()?;
            if proxy.needs_password() {
                return Err(
                    "The browser's proxy cannot ask for a password: pages have no one to ask."
                        .into(),
                );
            }
        }
        if !(100..=MOST_SCROLLBACK_LINES).contains(&self.scrollback_lines) {
            return Err(format!(
                "Choose 100–{MOST_SCROLLBACK_LINES} lines of scrollback."
            ));
        }
        if self.listed_items > crate::listing::MOST {
            return Err(format!(
                "Show at most {} items in a folder, or 0 for no limit.",
                crate::listing::MOST
            ));
        }
        if !(1..=MOST_FILE_CONNECTIONS).contains(&self.file_connections) {
            return Err(format!(
                "Allow 1–{MOST_FILE_CONNECTIONS} file connections at once."
            ));
        }
        if self.paste_delay_ms > MOST_PASTE_DELAY_MS {
            return Err(format!(
                "Choose a paste delay of 0–{MOST_PASTE_DELAY_MS} milliseconds."
            ));
        }
        if crate::terminal_colors::scheme(&self.color_scheme).is_none() {
            return Err("Choose a supported color scheme.".into());
        }
        if !(self.palette.is_empty() || self.palette.len() == 16)
            || !self.palette.iter().all(|c| hex_color(c))
        {
            return Err("Give all sixteen terminal colours as #RRGGBB, or none.".into());
        }
        if self.word_separators.chars().count() > 64
            || self
                .word_separators
                .chars()
                .any(|c| c.is_control() && c != '\t')
        {
            return Err("Use up to 64 printable word separators.".into());
        }
        if self.log_folder.len() > 4096 || self.log_folder.chars().any(char::is_control) {
            return Err("Enter a printable log folder.".into());
        }
        if !self.log_folder.is_empty() && !std::path::Path::new(&self.log_folder).is_absolute() {
            return Err("Enter a full path for the log folder.".into());
        }
        if self.log_all_terminals && self.log_folder.is_empty() {
            return Err("Choose a log folder to log every terminal.".into());
        }
        if self.ui_font_family.len() > 256
            || self.ui_font_family.chars().any(char::is_control)
            || !(10..=22).contains(&self.ui_font_size)
            || !(100..=900).contains(&self.ui_font_weight)
            || !self.ui_font_weight.is_multiple_of(100)
            || !["native", "native_default", "qt"].contains(&self.ui_text_rendering.as_str())
        {
            return Err("Choose a printable interface font name, size 10–22, weight 100–900 and a supported text rendering mode.".into());
        }
        if !["", "dark", "light"].contains(&self.appearance.as_str()) {
            return Err("Choose the system's look, dark or light.".into());
        }
        if !self.theme.is_empty() && !crate::theme::valid_id(&self.theme) {
            return Err("Choose a theme by its id.".into());
        }
        if !DRAWING_CHOICES.contains(&self.drawing.as_str()) {
            return Err("Choose automatic, graphics card or software drawing.".into());
        }
        if !["compact", "balanced", "roomy", "custom"].contains(&self.control_density.as_str())
            || !(24..=40).contains(&self.control_height)
            || !(14..=24).contains(&self.checkbox_size)
            || !(4..=14).contains(&self.control_padding)
            || self.checkbox_size > self.control_height.saturating_sub(4)
        {
            return Err("Choose a control preset, height 24–40, checkbox 14–24 and padding 4–14; leave at least 4 pixels around the checkbox.".into());
        }
        if !["ask", "always", "never"].contains(&self.password_policy.as_str()) {
            return Err("Choose Ask, Always or Never for password saving.".into());
        }
        if self.ssh_keepalive > 3600
            || self.ssh_default_username.len() > 256
            || self.ssh_default_username.starts_with('-')
            || self
                .ssh_default_username
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("Enter a printable SSH login without spaces and a keepalive interval of 0–3600 seconds.".into());
        }
        crate::SshOptions {
            connect_timeout: self.ssh_connect_timeout,
            ..crate::SshOptions::default()
        }
        .validate()?;
        self.reconnect_default.validate()?;
        if self.rdp_remote_scale_default != 0
            && !(100..=500).contains(&self.rdp_remote_scale_default)
        {
            return Err("Choose a default RDP scale of 100–500 percent.".into());
        }
        if !self.rdp_keyboard_layout_default.is_empty()
            && (self.rdp_keyboard_layout_default.len() != 8
                || !self
                    .rdp_keyboard_layout_default
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit()))
        {
            return Err("Choose a supported default RDP keyboard layout.".into());
        }
        if !["local", "remote", "off"].contains(&self.rdp_devices_default.audio.as_str()) {
            return Err("Choose where default RDP sound plays.".into());
        }
        if !["explicit", "implicit", "none"].contains(&self.ftp_security_default.as_str()) {
            return Err("Choose a default FTP security setting.".into());
        }
        if !crate::VNC_POINTERS.contains(&self.vnc_pointer.as_str()) {
            return Err("Choose how the pointer looks over a VNC desktop.".into());
        }
        if !(50..=4_000_000).contains(&self.serial_baud_default) {
            return Err("Choose a default serial speed between 50 and 4000000.".into());
        }
        if !["menu", "terminal", "session"].contains(&self.new_tab_action.as_str()) {
            return Err("Choose the new-tab button's menu, terminal or session action.".into());
        }
        let allowed = [
            "session",
            "terminal",
            "rdp",
            "tools",
            "sessions",
            "view",
            "split",
            "multiexec",
            "tunnel",
            "packages",
            "settings",
            "help",
            // Buttons a person may add; none is on the toolbar unless added.
            "new-telnet",
            "new-rlogin",
            "new-rsh",
            "new-xdmcp",
            "new-vnc",
            "new-ftp",
            "new-sftp",
            "new-serial",
            "new-file",
            "new-shell",
            "new-browser",
            "new-mosh",
            "new-s3",
            "new-wsl",
            "new-database",
            "workspaces",
            "lock",
            "vpn",
            "theme-builder",
            "reports",
            "macros",
            "transfers",
            "network-tools",
            "local-servers",
            "agent-access",
            "approvals",
            "fullscreen",
            "close-all",
        ];
        let mut seen = HashSet::new();
        if self.toolbar_order.len() > allowed.len()
            || self
                .toolbar_order
                .iter()
                .any(|name| !allowed.contains(&name.as_str()) || !seen.insert(name))
        {
            return Err("Toolbar entries must be unique supported actions.".into());
        }
        if !self.progress_color.is_empty() && !hex_color(&self.progress_color) {
            return Err("The progress bar colour is #rrggbb, or empty for the theme's.".into());
        }
        if !["", "windows", "linux"].contains(&self.file_name_order.as_str()) {
            return Err("Names are in Windows or Linux order.".into());
        }
        let mut fields = HashSet::new();
        if self.monitoring_fields.len() > MONITORING_FIELDS.len()
            || self
                .monitoring_fields
                .iter()
                .any(|name| !MONITORING_FIELDS.contains(&name.as_str()) || !fields.insert(name))
        {
            return Err("Monitoring fields must be unique known fields.".into());
        }
        if !(9..=28).contains(&self.font_size) || !(190..=1400).contains(&self.sidebar_width) {
            return Err("Invalid font size or sidebar width.".into());
        }
        if self.font_family.is_empty()
            || self.font_family.len() > 120
            || !self
                .font_family
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        {
            return Err(
                "Enter a font family using letters, numbers, spaces, hyphens or underscores."
                    .into(),
            );
        }
        for color in [&self.foreground, &self.background] {
            if color.len() != 7
                || !color.starts_with('#')
                || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Colors must use #RRGGBB, for example #202020.".into());
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Configuration {
    schema_version: u32,
    preferences: Preferences,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MacroStep {
    Paste {
        text: String,
    },
    Text {
        text: String,
        delay_ms: u16,
    },
    Key {
        key: String,
    },
    Sleep {
        ms: u32,
    },
    Wait {
        pattern: String,
        timeout_ms: u32,
        #[serde(default, skip_serializing_if = "is_false")]
        continue_on_timeout: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        wildcard: bool,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalMacro {
    pub id: String,
    pub name: String,
    pub hotkey: String,
    pub steps: Vec<MacroStep>,
}
impl TerminalMacro {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 80
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err("Invalid macro id.".into());
        }
        if self.name.trim().is_empty()
            || self.name.chars().count() > 120
            || self.name.chars().any(char::is_control)
        {
            return Err("Macro name must contain 1-120 printable characters.".into());
        }
        if !self.hotkey.is_empty() && !(1..=12).any(|n| self.hotkey == format!("Ctrl+Shift+F{n}")) {
            return Err("Choose no hotkey or Ctrl+Shift+F1 through F12.".into());
        }
        if self.steps.is_empty() || self.steps.len() > 4096 {
            return Err("A macro must contain 1-4096 steps.".into());
        }
        let mut bytes = 0;
        for step in &self.steps {
            match step {
                MacroStep::Paste { text } => {
                    bytes += text.len();
                    if text.is_empty() {
                        return Err("Paste steps need text.".into());
                    }
                }
                MacroStep::Text { text, delay_ms } => {
                    bytes += text.len();
                    if text.is_empty()
                        || *delay_ms > 1000
                        || text
                            .chars()
                            .any(|c| c.is_control() && c != '\t' && c != '\r' && c != '\n')
                    {
                        return Err(
                            "Text steps need printable text and a delay of 0-1000 ms.".into()
                        );
                    }
                }
                MacroStep::Key { key } => {
                    key_sequence(key, false)?;
                }
                MacroStep::Sleep { ms } if *ms > 3_600_000 => {
                    return Err("Sleep is limited to one hour.".into())
                }
                MacroStep::Wait {
                    pattern,
                    timeout_ms,
                    wildcard,
                    ..
                } => {
                    bytes += pattern.len();
                    if pattern.is_empty()
                        || pattern.len() > 4096
                        || !(100..=300_000).contains(timeout_ms)
                    {
                        return Err("Wait needs a pattern and a timeout of 100-300000 ms.".into());
                    }
                    if *wildcard
                        && (pattern.chars().any(char::is_control)
                            || !pattern.chars().any(|c| c != '*' && !c.is_whitespace()))
                    {
                        return Err("A wildcard wait needs some text on one line.".into());
                    }
                }
                _ => {}
            }
        }
        if bytes > 1_048_576 {
            return Err("Macro text is limited to 1 MiB.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceStore {
    pub schema_version: u32,
    pub preferences: Preferences,
    /// A checkpoint from the last explicit Configuration change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_preferences: Option<Preferences>,
    pub macros: Vec<TerminalMacro>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<SessionFolder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlacement>,
    /// Sessions given their own sidebar icon, by session id. Kept here, not in the session file,
    /// so that the session format is unchanged; saved only when one is set.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub session_icons: BTreeMap<String, String>,
    /// A tab colour's id, by saved session. A session with none, in no folder with one, is not coloured.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub session_environments: BTreeMap<String, String>,
    /// The same by folder, for the sessions in it that have none of their own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_environments: BTreeMap<String, String>,
    /// Terminal settings by folder, for the sessions in it that leave them to it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_terminals: BTreeMap<String, crate::folder_terminal::FolderTerminal>,
    /// The colours a person can give tabs, labelled and changed by them. Saved only once changed,
    /// so that the file stays readable by versions without this.
    #[serde(
        default = "default_tab_colors",
        skip_serializing_if = "is_default_tab_colors"
    )]
    pub tab_colors: Vec<TabColor>,
}
/// One colour for tabs: what it is called, and the colour of the tab in front.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabColor {
    pub id: String,
    pub label: String,
    pub color: String,
}
pub const MOST_TAB_COLORS: usize = 32;
/// The colours offered at first, which a person can rename, change or remove.
pub fn default_tab_colors() -> Vec<TabColor> {
    [
        ("production", "Production", "#c62828"),
        ("nonprod", "Non-production", "#2e7d32"),
        ("test", "Test", "#f2b705"),
    ]
    .into_iter()
    .map(|(id, label, color)| TabColor {
        id: id.into(),
        label: label.into(),
        color: color.into(),
    })
    .collect()
}
fn is_default_tab_colors(colors: &[TabColor]) -> bool {
    colors == default_tab_colors().as_slice()
}
impl TabColor {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 40
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("A tab colour needs an id of lowercase letters, digits and dashes.".into());
        }
        let label = self.label.trim();
        if label.is_empty()
            || self.label.chars().count() > 40
            || self.label.chars().any(char::is_control)
        {
            return Err("A tab colour needs a name of 1 to 40 printable characters.".into());
        }
        if !hex_color(&self.color) {
            return Err("A tab colour needs a colour written as #rrggbb.".into());
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Windowed,
    Maximized,
    Fullscreen,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowPlacement {
    pub mode: WindowMode,
    pub return_maximized: bool,
    pub x: i32,
    pub y: i32,
    pub width: u16,
    pub height: u16,
}
impl WindowPlacement {
    pub fn validate(&self) -> Result<(), String> {
        if !(880..=16384).contains(&self.width)
            || !(560..=16384).contains(&self.height)
            || !(-100_000..=100_000).contains(&self.x)
            || !(-100_000..=100_000).contains(&self.y)
        {
            return Err("Invalid saved window size or position.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFolder {
    pub name: String,
    pub icon: String,
    pub color: String,
}
impl WorkspaceStore {
    /// Replaces the tab colours. A new colour, with no id yet, is given one; sessions and folders
    /// that had a colour now removed are no longer coloured.
    pub fn set_tab_colors(&mut self, mut colors: Vec<TabColor>) -> Result<(), String> {
        let mut taken: std::collections::BTreeSet<String> =
            colors.iter().map(|c| c.id.clone()).collect();
        let mut next = 1;
        for color in colors.iter_mut().filter(|c| c.id.is_empty()) {
            while taken.contains(&format!("colour-{next}")) {
                next += 1;
            }
            color.id = format!("colour-{next}");
            taken.insert(color.id.clone());
        }
        for color in &mut colors {
            color.label = color.label.trim().to_owned();
            color.color = color.color.to_ascii_lowercase();
        }
        let kept: std::collections::BTreeSet<String> =
            colors.iter().map(|c| c.id.clone()).collect();
        self.session_environments.retain(|_, id| kept.contains(id));
        self.folder_environments.retain(|_, id| kept.contains(id));
        self.tab_colors = colors;
        self.validate()
    }
    /// A session's own tab colour, or else the nearest one set on a folder it sits in.
    pub fn environment_of(&self, session_id: &str, folder: &str) -> String {
        if let Some(kind) = self.session_environments.get(session_id) {
            return kind.clone();
        }
        let mut path = folder;
        loop {
            if let Some(kind) = self.folder_environments.get(path) {
                return kind.clone();
            }
            match path.rfind(crate::session_tree::SEPARATOR) {
                Some(at) => path = &path[..at],
                None => return String::new(),
            }
        }
    }
}

impl SessionFolder {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 120
            || self.name.chars().any(char::is_control)
        {
            return Err("Folder name must contain 1–120 printable characters.".into());
        }
        if ![
            "folder", "ssh", "rdp", "servers", "terminal", "network", "user", "globe", "tools",
            "key",
        ]
        .contains(&self.icon.as_str())
        {
            return Err("Choose a supported folder icon.".into());
        }
        if self.color.len() != 7
            || !self.color.starts_with('#')
            || !self.color[1..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("Folder color must be #RRGGBB.".into());
        }
        Ok(())
    }
}
impl Default for WorkspaceStore {
    fn default() -> Self {
        Self {
            schema_version: 1,
            preferences: Preferences::default(),
            previous_preferences: None,
            macros: vec![],
            folders: vec![],
            window: None,
            session_icons: BTreeMap::new(),
            session_environments: BTreeMap::new(),
            folder_environments: BTreeMap::new(),
            folder_terminals: BTreeMap::new(),
            tab_colors: default_tab_colors(),
        }
    }
}
/// Macros saved to a file of their own, to share or keep: `macro_file` writes one, and
/// `import_macros` reads one back.
pub const MACRO_FILE_FORMAT: &str = "linxterm-macros";
const MACRO_FILE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacroFile {
    pub format: String,
    pub version: u32,
    pub macros: Vec<TerminalMacro>,
}

/// What importing a macro file did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MacroImport {
    pub added: usize,
    /// Already saved with the same name and steps.
    pub unchanged: usize,
    /// Added without their hotkey, which a saved macro already uses.
    pub hotkeys_dropped: usize,
}

impl WorkspaceStore {
    pub fn apply_configuration(&mut self, preferences: Preferences) -> Result<(), String> {
        preferences.validate()?;
        if self.preferences != preferences {
            self.previous_preferences = Some(std::mem::replace(&mut self.preferences, preferences));
        }
        Ok(())
    }

    /// The chosen macros, or all of them when none are named, as a macro file.
    pub fn macro_file(&self, ids: &[String]) -> Result<String, String> {
        let macros: Vec<TerminalMacro> = self
            .macros
            .iter()
            .filter(|m| ids.is_empty() || ids.contains(&m.id))
            .cloned()
            .collect();
        if macros.is_empty() {
            return Err("There are no saved macros to export.".into());
        }
        serde_json::to_string_pretty(&MacroFile {
            format: MACRO_FILE_FORMAT.into(),
            version: 1,
            macros,
        })
        .map_err(|e| e.to_string())
    }
    /// Adds a file's macros under new ids. A macro already saved with the same name and steps is
    /// left alone, and a hotkey another macro has is dropped from the newcomer. Nothing changes
    /// unless the whole file reads and every macro in it is valid.
    pub fn import_macros(&mut self, text: &str) -> Result<MacroImport, String> {
        if text.len() > MACRO_FILE_BYTES {
            return Err("A macro file is limited to 8 MiB.".into());
        }
        let file: MacroFile = serde_json::from_str(text)
            .map_err(|e| format!("This is not a LinXTerm macro file: {e}"))?;
        if file.format != MACRO_FILE_FORMAT || file.version != 1 {
            return Err("This is not a version 1 LinXTerm macro file.".into());
        }
        let mut candidate = self.clone();
        let mut result = MacroImport {
            added: 0,
            unchanged: 0,
            hotkeys_dropped: 0,
        };
        for mut item in file.macros {
            item.validate()?;
            if candidate
                .macros
                .iter()
                .any(|m| m.name == item.name && m.steps == item.steps)
            {
                result.unchanged += 1;
                continue;
            }
            item.id = candidate.next_macro_id();
            if !item.hotkey.is_empty() && candidate.macros.iter().any(|m| m.hotkey == item.hotkey) {
                item.hotkey.clear();
                result.hotkeys_dropped += 1;
            }
            candidate.macros.push(item);
            result.added += 1;
        }
        candidate.validate()?;
        *self = candidate;
        Ok(result)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || self.macros.len() > 1000 {
            return Err("Unsupported or oversized workspace format.".into());
        }
        self.preferences.validate()?;
        if let Some(previous) = &self.previous_preferences {
            previous.validate()?;
        }
        if let Some(window) = &self.window {
            window.validate()?;
        }
        if self.folders.len() > 1000 {
            return Err("Too many session folders (limit 1,000).".into());
        }
        if self.tab_colors.len() > MOST_TAB_COLORS {
            return Err(format!("Too many tab colours (limit {MOST_TAB_COLORS})."));
        }
        let mut ids = std::collections::BTreeSet::new();
        for color in &self.tab_colors {
            color.validate()?;
            if !ids.insert(color.id.as_str()) {
                return Err("Two tab colours have the same id.".into());
            }
        }
        let macro_ids: Vec<String> = self.macros.iter().map(|m| m.id.clone()).collect();
        crate::folder_terminal::validate(&self.folder_terminals, &macro_ids)?;
        for map in [&self.session_environments, &self.folder_environments] {
            if map.len() > 10_000
                || map
                    .iter()
                    .any(|(name, kind)| name.len() > 4096 || !ids.contains(kind.as_str()))
            {
                return Err("A session or folder has a tab colour that is not defined.".into());
            }
        }
        if self.session_icons.len() > 10_000
            || self.session_icons.iter().any(|(id, icon)| {
                id.is_empty() || id.len() > 80 || !SESSION_ICONS.contains(&icon.as_str())
            })
        {
            return Err("Choose a supported session icon.".into());
        }
        let mut names = HashSet::new();
        for folder in &self.folders {
            folder.validate()?;
            if !names.insert(&folder.name) {
                return Err("Duplicate session folder.".into());
            }
        }
        let mut ids = HashSet::new();
        let mut hotkeys = HashSet::new();
        for item in &self.macros {
            item.validate()?;
            if !ids.insert(&item.id) {
                return Err("Duplicate macro id.".into());
            }
            if !item.hotkey.is_empty() && !hotkeys.insert(&item.hotkey) {
                return Err("That macro hotkey is already assigned.".into());
            }
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let store: Self =
            serde_json::from_str(&read_text(path, 4_194_304)?).map_err(|e| e.to_string())?;
        store.validate()?;
        Ok(store)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if json.len() > 4_194_304 {
            return Err("Workspace storage is limited to 4 MiB.".into());
        }
        write_text(path, &json)
    }
    pub fn next_macro_id(&self) -> String {
        crate::new_id("macro", |id| self.macros.iter().any(|m| m.id == id))
    }
}

pub fn read_text(path: &Path, limit: u64) -> Result<String, String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > limit {
        return Err("The file is too large.".into());
    }
    Ok(text.trim_start_matches('\u{feff}').to_string())
}
/// Reads a list LinXTerm begins anew when there is none, such as favorites. One that cannot be
/// understood is kept as `<name>.damaged`: read as empty and left in its place, the next change to
/// the list would have been saved over everything it held.
pub(crate) fn read_saved<T: serde::de::DeserializeOwned>(
    path: &Path,
    limit: u64,
    understood: impl Fn(&T) -> bool,
) -> Option<T> {
    for _ in 0..10 {
        match std::fs::metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Ok(m) if m.len() > limit => break,
            _ => {}
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                if let Some(saved) = serde_json::from_slice(bytes).ok().filter(&understood) {
                    return Some(saved);
                }
                break;
            }
            // Another program, a backup perhaps, has it open for a moment.
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    let name = path.file_name()?.to_string_lossy().into_owned();
    let kept = (1..10)
        .map(|n| match n {
            1 => path.with_file_name(format!("{name}.damaged")),
            n => path.with_file_name(format!("{name}.damaged-{n}")),
        })
        .find(|p| !p.exists())?;
    let _ = std::fs::rename(path, kept);
    None
}
pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    write_bytes(path, text.as_bytes())
}
/// Makes way for a save when another one's copy is there. One being written now is given a second to
/// finish. One that a power cut or a crash left is kept under another name, since it may be all that
/// is left of that update, but it stops no later save.
fn put_aside(temporary: &Path, path: &Path) {
    let interrupted = || {
        std::fs::metadata(temporary)
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() >= 10))
    };
    for _ in 0..50 {
        if interrupted() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        if !temporary.exists() {
            return;
        }
    }
    let Some(name) = path.file_name() else { return };
    let kept = path.with_file_name(format!("{}.interrupted", name.to_string_lossy()));
    let _ = std::fs::rename(temporary, kept);
}

/// Replaces the whole file or leaves it as it was.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Choose an absolute file path.")?;
    if !path.is_absolute() || !parent.is_dir() {
        return Err("Choose a file in an existing folder.".into());
    }
    let temporary = path.with_file_name(format!(
        "{}.linxterm-tmp",
        path.file_name().ok_or("Choose a file.")?.to_string_lossy()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut opened = options.open(&temporary);
    if matches!(&opened, Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists) {
        put_aside(&temporary, path);
        opened = options.open(&temporary);
    }
    let mut file = opened.map_err(|e| format!("Cannot create update file: {e}"))?;
    let written = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string());
    drop(file);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    // On Windows the file cannot be replaced while another program has it open, as one reading it
    // or scanning it does for a moment: tried again for a fifth of a second before giving up.
    let mut tries = 0;
    loop {
        match std::fs::rename(&temporary, path) {
            Ok(()) => return Ok(()),
            Err(error)
                if cfg!(windows) && tries < 10 && matches!(error.raw_os_error(), Some(5 | 32)) =>
            {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(format!("Cannot save file: {error}"));
            }
        }
    }
}

impl TerminalMacro {
    /// All that it does, as a person reads it before agreeing to an agent's macro.
    pub fn written_out(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            match step {
                MacroStep::Paste { text } | MacroStep::Text { text, .. } => {
                    out.push_str(&text.replace("\r\n", "\n").replace('\r', "\n"));
                }
                MacroStep::Key { key } if key == "Return" || key == "Enter" => out.push('\n'),
                MacroStep::Key { key } => out.push_str(&format!("[{key}]")),
                MacroStep::Sleep { ms } => out.push_str(&format!("[waits {ms} ms]")),
                MacroStep::Wait { pattern, .. } => {
                    out.push_str(&format!("[waits for \u{201c}{pattern}\u{201d}]"));
                }
            }
        }
        out
    }
}

pub fn key_sequence(key: &str, application_cursor: bool) -> Result<String, String> {
    if key.len() > 64 {
        return Err("Key names are limited to 64 bytes.".into());
    }
    let prefix = if application_cursor { "\x1bO" } else { "\x1b[" };
    let fixed = match key {
        "Return" | "Enter" => "\r",
        "Tab" => "\t",
        "Backspace" => "\x7f",
        "Escape" => "\x1b",
        "Delete" => "\x1b[3~",
        "Insert" => "\x1b[2~",
        "Home" => "\x1b[H",
        "End" => "\x1b[F",
        "PageUp" => "\x1b[5~",
        "PageDown" => "\x1b[6~",
        "Backtab" => "\x1b[Z",
        "Up" => return Ok(format!("{prefix}A")),
        "Down" => return Ok(format!("{prefix}B")),
        "Right" => return Ok(format!("{prefix}C")),
        "Left" => return Ok(format!("{prefix}D")),
        _ => "",
    };
    if !fixed.is_empty() {
        return Ok(fixed.into());
    }
    if let Some(letter) = key.strip_prefix("Ctrl+") {
        if letter.len() == 1 && letter.as_bytes()[0].is_ascii_uppercase() {
            return Ok(char::from(letter.as_bytes()[0] - b'A' + 1).to_string());
        }
    }
    if let Some(letter) = key.strip_prefix("Alt+") {
        if letter.chars().count() == 1 && !letter.chars().any(char::is_control) {
            return Ok(format!("\x1b{letter}"));
        }
        return key_sequence(letter, application_cursor).map(|sequence| format!("\x1b{sequence}"));
    }
    if let Some(n) = key
        .strip_prefix('F')
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (1..=12).contains(n))
    {
        return Ok(if n <= 4 {
            format!("\x1bO{}", char::from(b'P' + n as u8 - 1))
        } else {
            format!("\x1b[{}~", [15, 17, 18, 19, 20, 21, 23, 24][n - 5])
        });
    }
    Err("Use Return, Tab, arrows, Home/End, PageUp/PageDown, Backspace, Delete, Escape, F1-F12, Ctrl+A-Z or Alt+character.".into())
}

pub fn recorded_steps(text: &str) -> Vec<MacroStep> {
    for name in [
        "Return",
        "Tab",
        "Backspace",
        "Escape",
        "Delete",
        "Insert",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Backtab",
        "Up",
        "Down",
        "Right",
        "Left",
    ] {
        if key_sequence(name, false).is_ok_and(|v| v == text)
            || key_sequence(name, true).is_ok_and(|v| v == text)
        {
            return vec![MacroStep::Key { key: name.into() }];
        }
    }
    if let Some(sequence) = text.strip_prefix('\x1b') {
        for key in [
            "Return",
            "Tab",
            "Backspace",
            "Escape",
            "Delete",
            "Insert",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Backtab",
            "Up",
            "Down",
            "Right",
            "Left",
        ] {
            if key_sequence(key, false).is_ok_and(|v| v == sequence)
                || key_sequence(key, true).is_ok_and(|v| v == sequence)
            {
                return vec![MacroStep::Key {
                    key: format!("Alt+{key}"),
                }];
            }
        }
    }
    for n in 1..=12 {
        let key = format!("F{n}");
        if key_sequence(&key, false).is_ok_and(|v| v == text) {
            return vec![MacroStep::Key { key }];
        }
    }
    if text.chars().count() == 1 && text.as_bytes()[0] > 0 && text.as_bytes()[0] <= 26 {
        return vec![MacroStep::Key {
            key: format!("Ctrl+{}", char::from(b'A' + text.as_bytes()[0] - 1)),
        }];
    }
    if let Some(letter) = text
        .strip_prefix('\x1b')
        .filter(|s| s.chars().count() == 1 && !s.chars().any(char::is_control))
    {
        return vec![MacroStep::Key {
            key: format!("Alt+{letter}"),
        }];
    }
    vec![MacroStep::Text {
        text: text.into(),
        delay_ms: 0,
    }]
}

/// A key pressed (`true`) or released on a remote desktop, as an X11 keysym.
pub type DesktopKey = (u32, bool);

#[derive(Debug, PartialEq, Eq)]
pub enum DesktopEvent {
    Pending,
    Keys(Vec<DesktopKey>),
    Finished,
}

const SHIFT: u32 = 0xffe1;
const CONTROL: u32 = 0xffe3;
const ALT: u32 = 0xffe9;

fn tap(keysym: u32) -> [DesktopKey; 2] {
    [(keysym, true), (keysym, false)]
}

fn held(modifier: u32, inner: Vec<DesktopKey>) -> Vec<DesktopKey> {
    let mut keys = vec![(modifier, true)];
    keys.extend(inner);
    keys.push((modifier, false));
    keys
}

/// A character typed on a desktop. Line breaks are Return and a tab is Tab; a capital letter is typed
/// with Shift held (see `typed_char`).
pub fn desktop_char(character: char) -> Vec<DesktopKey> {
    crate::vnc::wire::typed_char(character)
}

/// The key presses for a macro key name: the same names a terminal macro uses.
pub fn desktop_key(key: &str) -> Result<Vec<DesktopKey>, String> {
    // The same names, and the same refusal, as a terminal macro.
    key_sequence(key, false)?;
    let fixed = match key {
        "Return" | "Enter" => Some(0xff0d),
        "Tab" => Some(0xff09),
        "Backspace" => Some(0xff08),
        "Escape" => Some(0xff1b),
        "Delete" => Some(0xffff),
        "Insert" => Some(0xff63),
        "Home" => Some(0xff50),
        "End" => Some(0xff57),
        "PageUp" => Some(0xff55),
        "PageDown" => Some(0xff56),
        "Up" => Some(0xff52),
        "Down" => Some(0xff54),
        "Right" => Some(0xff53),
        "Left" => Some(0xff51),
        _ => None,
    };
    if let Some(keysym) = fixed {
        return Ok(tap(keysym).to_vec());
    }
    if key == "Backtab" {
        return Ok(held(SHIFT, tap(0xff09).to_vec()));
    }
    if let Some(n) = key
        .strip_prefix('F')
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| (1..=12).contains(n))
    {
        return Ok(tap(0xffbe + n - 1).to_vec());
    }
    if let Some(letter) = key.strip_prefix("Ctrl+") {
        // A to Z, sent as the lowercase letter with Control held, as a keyboard does.
        let lower = letter.to_ascii_lowercase();
        return Ok(held(CONTROL, tap(u32::from(lower.as_bytes()[0])).to_vec()));
    }
    if let Some(rest) = key.strip_prefix("Alt+") {
        let mut characters = rest.chars();
        let inner = match (characters.next(), characters.next()) {
            (Some(character), None) => desktop_char(character),
            _ => desktop_key(rest)?,
        };
        return Ok(held(ALT, inner));
    }
    Err("That key cannot be sent to a desktop.".into())
}

/// Plays a macro on a remote desktop as key presses. Text is typed character by character, Paste is
/// typed as well (a desktop has no terminal paste), and Sleep keeps its time. A desktop shows no text
/// to wait for, so a macro with a Wait step is refused before it starts.
pub struct DesktopPlayback {
    steps: Vec<MacroStep>,
    index: usize,
    offset: usize,
    deadline: Option<u64>,
}

impl DesktopPlayback {
    pub fn new(item: &TerminalMacro) -> Result<Self, String> {
        item.validate()?;
        if item
            .steps
            .iter()
            .any(|s| matches!(s, MacroStep::Wait { .. }))
        {
            return Err(
                "This macro waits for text, which a remote desktop does not show. Remove its Wait steps, or use Sleep, to run it on a desktop."
                    .into(),
            );
        }
        for step in &item.steps {
            if let MacroStep::Key { key } = step {
                desktop_key(key)?;
            }
        }
        Ok(Self {
            steps: item.steps.clone(),
            index: 0,
            offset: 0,
            deadline: None,
        })
    }
    fn advance(&mut self) {
        self.index += 1;
        self.offset = 0;
        self.deadline = None;
    }
    pub fn tick(&mut self, now: u64) -> Result<DesktopEvent, String> {
        let Some(step) = self.steps.get(self.index) else {
            return Ok(DesktopEvent::Finished);
        };
        match step {
            MacroStep::Paste { text } | MacroStep::Text { text, delay_ms: 0 } => {
                let keys = text.chars().flat_map(desktop_char).collect();
                self.advance();
                Ok(DesktopEvent::Keys(keys))
            }
            MacroStep::Text { text, delay_ms } => {
                if self.deadline.is_some_and(|d| now < d) {
                    return Ok(DesktopEvent::Pending);
                }
                let Some(character) = text[self.offset..].chars().next() else {
                    self.advance();
                    return Ok(DesktopEvent::Pending);
                };
                self.offset += character.len_utf8();
                self.deadline = Some(now + u64::from(*delay_ms));
                Ok(DesktopEvent::Keys(desktop_char(character)))
            }
            MacroStep::Key { key } => {
                let keys = desktop_key(key)?;
                self.advance();
                Ok(DesktopEvent::Keys(keys))
            }
            MacroStep::Sleep { ms } => {
                let deadline = *self.deadline.get_or_insert(now + u64::from(*ms));
                if now >= deadline {
                    self.advance();
                }
                Ok(DesktopEvent::Pending)
            }
            MacroStep::Wait { .. } => Err("A desktop macro cannot wait for text.".into()),
        }
    }
}

/// What an RDP desktop is sent for one step of a macro: typed text, or keys pressed and released
/// by scan code, with modifiers held around the key.
#[derive(Debug, PartialEq, Eq)]
pub enum RdpEvent {
    Pending,
    Text(String),
    Keys(Vec<u16>),
    Finished,
}

/// Most characters an RDP desktop is sent at once, so that the remote computer keeps up.
/// Characters typed into an RDP desktop at each playback tick (10 ms apart): a busy remote computer
/// drops keys sent in a burst; 64 at a time were seen to be too many.
const RDP_TEXT_CHUNK: usize = 1;

/// The scan codes for a macro key name on an RDP desktop: the same names a terminal macro uses.
pub fn rdp_key(key: &str) -> Result<Vec<u16>, String> {
    key_sequence(key, false)?;
    let chord = match key {
        "Backtab" => "Shift+Tab".to_string(),
        "Enter" => "Return".to_string(),
        other => other.to_string(),
    };
    crate::desktop::key_codes(&chord)
        .map_err(|_| format!("{key} cannot be sent to an RDP desktop by name; type it as text."))
}

/// Plays a macro on an RDP desktop. Text is typed as text, a line break as Return and a tab as Tab;
/// Paste is typed as well, and Sleep keeps its time. A desktop shows no text to wait for, so a macro
/// with a Wait step is refused before it starts, as on a VNC desktop.
pub struct RdpPlayback {
    steps: Vec<MacroStep>,
    index: usize,
    offset: usize,
    deadline: Option<u64>,
}

impl RdpPlayback {
    pub fn new(item: &TerminalMacro) -> Result<Self, String> {
        item.validate()?;
        if item
            .steps
            .iter()
            .any(|s| matches!(s, MacroStep::Wait { .. }))
        {
            return Err(
                "This macro waits for text, which a remote desktop does not show. Remove its Wait steps, or use Sleep, to run it on a desktop."
                    .into(),
            );
        }
        for step in &item.steps {
            if let MacroStep::Key { key } = step {
                rdp_key(key)?;
            }
        }
        Ok(Self {
            steps: item.steps.clone(),
            index: 0,
            offset: 0,
            deadline: None,
        })
    }
    fn advance(&mut self) {
        self.index += 1;
        self.offset = 0;
        self.deadline = None;
    }
    /// The next piece of a text: up to a line break or a tab, which go as keys, or a chunk.
    fn piece(text: &str, offset: usize, most: usize) -> (RdpEvent, usize) {
        let rest = &text[offset..];
        let first = rest.chars().next().unwrap_or('\0');
        match first {
            '\r' => {
                // A Windows line ending is one Return.
                let length = if rest.starts_with("\r\n") { 2 } else { 1 };
                (RdpEvent::Keys(vec![0x1c]), length)
            }
            '\n' => (RdpEvent::Keys(vec![0x1c]), 1),
            '\t' => (RdpEvent::Keys(vec![0xf]), 1),
            _ => {
                let length: usize = rest
                    .chars()
                    .take_while(|c| !matches!(c, '\r' | '\n' | '\t'))
                    .take(most)
                    .map(char::len_utf8)
                    .sum();
                (RdpEvent::Text(rest[..length].to_string()), length)
            }
        }
    }
    pub fn tick(&mut self, now: u64) -> Result<RdpEvent, String> {
        let Some(step) = self.steps.get(self.index) else {
            return Ok(RdpEvent::Finished);
        };
        match step {
            MacroStep::Paste { text } | MacroStep::Text { text, delay_ms: 0 } => {
                if self.offset >= text.len() {
                    self.advance();
                    return Ok(RdpEvent::Pending);
                }
                let (event, length) = Self::piece(text, self.offset, RDP_TEXT_CHUNK);
                self.offset += length;
                Ok(event)
            }
            MacroStep::Text { text, delay_ms } => {
                if self.deadline.is_some_and(|d| now < d) {
                    return Ok(RdpEvent::Pending);
                }
                if self.offset >= text.len() {
                    self.advance();
                    return Ok(RdpEvent::Pending);
                }
                let (event, length) = Self::piece(text, self.offset, 1);
                self.offset += length;
                self.deadline = Some(now + u64::from(*delay_ms));
                Ok(event)
            }
            MacroStep::Key { key } => {
                let codes = rdp_key(key)?;
                self.advance();
                Ok(RdpEvent::Keys(codes))
            }
            MacroStep::Sleep { ms } => {
                let deadline = *self.deadline.get_or_insert(now + u64::from(*ms));
                if now >= deadline {
                    self.advance();
                }
                Ok(RdpEvent::Pending)
            }
            MacroStep::Wait { .. } => Err("A desktop macro cannot wait for text.".into()),
        }
    }
}

/// The caller owns the target terminal and cancellation. Monotonic milliseconds make timing testable.
pub struct Playback {
    pub steps: Vec<MacroStep>,
    pub index: usize,
    offset: usize,
    deadline: Option<u64>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum PlaybackEvent {
    Pending,
    Send(String),
    Paste(String),
    Finished,
}

fn wait_matches(output: &str, pattern: &str, wildcard: bool) -> bool {
    if !wildcard {
        return output.contains(pattern);
    }
    let parts = pattern.split('*').filter(|part| !part.is_empty());
    output.lines().any(|mut rest| {
        parts.clone().all(|part| {
            let Some((_, tail)) = rest.split_once(part) else {
                return false;
            };
            rest = tail;
            true
        })
    })
}

impl Playback {
    pub fn new(item: &TerminalMacro) -> Result<Self, String> {
        item.validate()?;
        Ok(Self {
            steps: item.steps.clone(),
            index: 0,
            offset: 0,
            deadline: None,
        })
    }
    fn advance(&mut self) {
        self.index += 1;
        self.offset = 0;
        self.deadline = None;
    }
    pub fn tick(
        &mut self,
        now: u64,
        output: &str,
        application_cursor: bool,
    ) -> Result<PlaybackEvent, String> {
        let Some(step) = self.steps.get(self.index) else {
            return Ok(PlaybackEvent::Finished);
        };
        match step {
            MacroStep::Paste { text } => {
                let value = text.clone();
                self.advance();
                Ok(PlaybackEvent::Paste(value))
            }
            MacroStep::Text { text, delay_ms } => {
                if self.deadline.is_some_and(|d| now < d) {
                    return Ok(PlaybackEvent::Pending);
                }
                if *delay_ms == 0 {
                    let value = text.clone();
                    self.advance();
                    return Ok(PlaybackEvent::Send(value));
                }
                let tail = &text[self.offset..];
                let Some(c) = tail.chars().next() else {
                    self.advance();
                    return Ok(PlaybackEvent::Pending);
                };
                self.offset += c.len_utf8();
                self.deadline = Some(now + u64::from(*delay_ms));
                Ok(PlaybackEvent::Send(c.to_string()))
            }
            MacroStep::Key { key } => {
                let bytes = key_sequence(key, application_cursor)?;
                self.advance();
                Ok(PlaybackEvent::Send(bytes))
            }
            MacroStep::Sleep { ms } => {
                let deadline = *self.deadline.get_or_insert(now + u64::from(*ms));
                if now >= deadline {
                    self.advance();
                }
                Ok(PlaybackEvent::Pending)
            }
            MacroStep::Wait {
                pattern,
                timeout_ms,
                continue_on_timeout,
                wildcard,
            } => {
                let deadline = *self.deadline.get_or_insert(now + u64::from(*timeout_ms));
                if wait_matches(output, pattern, *wildcard)
                    || (*continue_on_timeout && now >= deadline)
                {
                    self.advance();
                } else if now >= deadline {
                    return Err(format!(
                        "Macro stopped: pattern was not found within {timeout_ms} ms."
                    ));
                }
                Ok(PlaybackEvent::Pending)
            }
        }
    }
}
