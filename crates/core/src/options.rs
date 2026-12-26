use serde::{Deserialize, Serialize};

/// Seconds between the messages that keep an SSH connection alive when none is chosen. After three
/// unanswered ones the connection counts as lost, so about a minute after it went quiet.
pub const STANDARD_KEEPALIVE: u16 = 15;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SshOptions {
    pub compression: bool,
    /// 0 is the standard interval; see `keepalive`.
    pub server_alive_interval: u16,
    /// The terminal sends no keepalive of LinXTerm's; saved only when chosen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keepalive_off: bool,
    pub connect_timeout: u16,
    pub jump_host: String,
    pub forward_x11: bool,
    pub forward_agent: bool,
    pub command: String,
    /// Reaches the host through a SOCKS or HTTP proxy; saved only when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<crate::proxy::Proxy>,
    /// The saved identity this session's login and key follow; saved only when set.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub identity: String,
}
impl SshOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    /// The terminal's keepalive interval, or none when it is off.
    pub fn keepalive(&self) -> Option<u16> {
        match (self.keepalive_off, self.server_alive_interval) {
            (true, _) => None,
            (false, 0) => Some(STANDARD_KEEPALIVE),
            (false, seconds) => Some(seconds),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if !self.jump_host.is_empty() {
            let endpoint = if let Some((user, host)) = self.jump_host.split_once('@') {
                if user.is_empty()
                    || !user
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                {
                    return Err("Jump-host username contains unsupported characters.".into());
                }
                host
            } else {
                &self.jump_host
            };
            if endpoint.is_empty()
                || endpoint.len() > 300
                || endpoint.starts_with('-')
                || !endpoint
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-:[]".contains(&c))
            {
                return Err(
                    "Use a jump host such as user@gateway.example:22 or user@[::1]:22.".into(),
                );
            }
        }
        if let Some(proxy) = &self.proxy {
            proxy.validate()?;
            if !self.jump_host.is_empty() {
                return Err("Use a proxy or a jump host, not both.".into());
            }
        }
        if self.identity.len() > 80 || self.identity.chars().any(char::is_control) {
            return Err("Choose a saved identity.".into());
        }
        if self.command.len() > 8192 || self.command.chars().any(char::is_control) {
            return Err("Remote command is limited to one line and 8192 bytes.".into());
        }
        if self.server_alive_interval > 3600 {
            return Err("Keepalive interval must be between 0 and 3600 seconds.".into());
        }
        if self.connect_timeout > 600 {
            return Err("Connection timeout must be between 0 and 600 seconds.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalOptions {
    pub font_size: u8,
    /// Older sessions keep their saved size (14 if omitted). New GUI sessions can follow Configuration.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inherit_font_size: bool,
    /// This session's colours instead of the global scheme; saved only when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<String>,
    /// A saved macro run once this session's terminal is connected and signed in; saved only when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_macro: Option<String>,
    /// The highlighting sets on in this session's terminal, by id, instead of those Settings
    /// switches on; none follows Settings. Saved only when chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight_sets: Option<Vec<String>>,
}
impl Default for TerminalOptions {
    fn default() -> Self {
        Self {
            font_size: 14,
            inherit_font_size: false,
            color_scheme: None,
            startup_macro: None,
            highlight_sets: None,
        }
    }
}
impl TerminalOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn font_size_override(&self) -> Option<u8> {
        (!self.inherit_font_size).then_some(self.font_size)
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(9..=28).contains(&self.font_size) {
            return Err("Terminal font size must be between 9 and 28 pixels.".into());
        }
        if self
            .color_scheme
            .as_deref()
            .is_some_and(|s| crate::terminal_colors::scheme(s).is_none())
        {
            return Err("Choose a supported colour scheme for this session.".into());
        }
        if self.startup_macro.as_deref().is_some_and(|id| {
            id.is_empty()
                || id.len() > 80
                || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        }) {
            return Err("Choose a saved macro to run when this session starts.".into());
        }
        if self.highlight_sets.as_ref().is_some_and(|sets| {
            sets.len() > crate::highlight::MOST_SETS
                || sets.iter().any(|id| !crate::highlight::set_id(id))
                || (1..sets.len()).any(|i| sets[..i].contains(&sets[i]))
        }) {
            return Err("Choose this session's highlighting sets from those in Settings.".into());
        }
        Ok(())
    }
}
