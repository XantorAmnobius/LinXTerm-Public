//! Monotonic reconnect scheduling, independent of Qt and protocol adapters.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RetryAction {
    Stop,
    Resume,
}

impl RetryAction {
    pub fn command(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Resume => "resume",
        }
    }

    /// An agent can stop an outstanding retry or resume a stopped, previously connected tab.
    pub fn check(
        self,
        state: &ReconnectState,
        enabled: bool,
        connected: bool,
    ) -> Result<(), String> {
        if connected || !enabled {
            return Err("Choose a disconnected tab with automatic reconnect enabled.".into());
        }
        match self {
            Self::Stop if state.due_ms.is_some() || state.attempting => Ok(()),
            Self::Stop => Err("This tab has no automatic retry to stop.".into()),
            Self::Resume if state.stopped && state.armed => Ok(()),
            Self::Resume => Err("This tab has no stopped automatic retry to resume.".into()),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReconnectOptions {
    pub enabled: bool,
    pub delay_seconds: u16,
    pub max_attempts: u16,
}
impl Default for ReconnectOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            delay_seconds: 5,
            max_attempts: 0,
        }
    }
}
impl ReconnectOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(2..=300).contains(&self.delay_seconds) || self.max_attempts > 100 {
            return Err("Reconnect delay must be 2–300 seconds and attempt limit 0–100 (0 means until stopped).".into());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct ReconnectState {
    pub armed: bool,
    pub stopped: bool,
    pub attempts: u16,
    pub due_ms: Option<u64>,
    pub attempting: bool,
    connected: bool,
}
#[derive(Default)]
pub struct ReconnectRuntime {
    pub rdp_vault: crate::credentials::RdpVault,
    pub save_rdp_password: bool,
    pub state: ReconnectState,
    pub username: String,
    pub password: zeroize::Zeroizing<String>,
    pub follow_folder: bool,
    pub monitoring: bool,
    /// The tab's first connection chose monitoring from the system's last choice or the default.
    pub monitoring_decided: bool,
}
impl ReconnectRuntime {
    pub fn forget_password(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
        self.rdp_vault.clear_memory();
    }
    pub fn remember_password(&mut self, password: String) {
        self.password = zeroize::Zeroizing::new(password);
    }
}
impl ReconnectState {
    pub fn resume(&mut self, now: u64) {
        *self = Self::default();
        self.armed = true;
        self.due_ms = Some(now);
    }
    /// The person replaced the connection now, without waiting for it to end.
    pub fn restart(&mut self) {
        *self = Self::default();
        self.armed = true;
        self.attempting = true;
    }
    pub fn stop(&mut self) {
        self.stopped = true;
        self.due_ms = None;
        self.attempting = false;
    }
    pub fn observe(
        &mut self,
        options: &ReconnectOptions,
        now: u64,
        connected: bool,
        ended: bool,
    ) -> bool {
        if connected {
            if !self.connected {
                self.attempts = 0;
            }
            self.armed = true;
            self.due_ms = None;
            self.attempting = false;
        }
        self.connected = connected;
        if !options.enabled {
            self.due_ms = None;
            self.attempting = false;
            return false;
        }
        if connected || !ended || !self.armed || self.stopped {
            return false;
        }
        if options.max_attempts > 0 && self.attempts >= options.max_attempts {
            self.stop();
            return false;
        }
        let multiplier = 1u64 << self.attempts.min(6);
        let base = u64::from(options.delay_seconds);
        let delay = base.saturating_mul(multiplier).min(base.max(60)) * 1000;
        let deadline = *self.due_ms.get_or_insert_with(|| now.saturating_add(delay));
        self.attempting = false;
        if now < deadline {
            return false;
        }
        self.attempts = self.attempts.saturating_add(1);
        self.due_ms = None;
        self.attempting = true;
        true
    }
}
