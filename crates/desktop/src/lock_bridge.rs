//! Signing in to LinXTerm itself and locking it: the settings in
//! Configuration, Security, the sign-in window, and agents kept out while LinXTerm is locked.
use super::qobject;
use cxx_qt::CxxQtType;
use linxterm_core::app_lock::{self, AppLock};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::pin::Pin;
use zeroize::Zeroizing;

#[derive(Default)]
pub struct LockState {
    /// Nothing is shown and no agent is answered until a person signs in.
    pub locked: bool,
    /// An authenticator being set up: its secret, until a code from it is given.
    pending_secret: Option<Zeroizing<String>>,
}

/// The name an authenticator app lists this LinXTerm under: the account and the computer.
fn account() -> String {
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    let host = std::env::var(if cfg!(windows) {
        "COMPUTERNAME"
    } else {
        "HOSTNAME"
    })
    .ok()
    .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
    .unwrap_or_default();
    format!("{}@{}", user.trim(), host.trim())
}

impl qobject::SessionManager {
    pub fn idle_seconds(&self) -> f64 {
        qobject::app_idle_seconds()
    }
    fn lock_directory(&self) -> Result<PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "Application data is unavailable.".to_string())
    }
    pub(super) fn app_locked(&self) -> bool {
        self.rust().lock.locked
    }
    /// How many file connections may be open at once: the person's choice.
    pub(super) fn file_limit(&self) -> usize {
        usize::from(self.rust().workspace.preferences.file_connections)
    }
    pub(super) fn lock_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| {
            payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let directory = self.lock_directory()?;
        let now = app_lock::now();
        let loaded = AppLock::load(&directory);
        if action == "lock_start" {
            // A damaged settings file keeps LinXTerm shut rather than open, and says what to do.
            return Ok(match loaded {
                Ok(lock) => {
                    let required = lock.required_at_start();
                    self.as_mut().rust_mut().lock.locked = required;
                    json!({"required":required,"state":lock.state(now)})
                }
                Err(problem) => {
                    self.as_mut().rust_mut().lock.locked = true;
                    json!({"required":true,"problem":format!("{problem} Removing {} from LinXTerm's data folder, {}, turns signing in off.",app_lock::FILE,directory.display())})
                }
            });
        }
        let mut lock = loaded?;
        // Changing what is asked needs what is asked now, so that someone at an unlocked
        // LinXTerm cannot quietly turn it off. Wrong answers count towards the wait.
        let guarded = !matches!(
            action,
            "lock_state"
                | "lock_unlock"
                | "lock_now"
                | "lock_authenticator_begin"
                | "lock_test_code"
        );
        if guarded && lock.configured() {
            let checked = lock.check_current(&text("current_password"), &text("current_code"), now);
            lock.save(&directory)?;
            checked.map_err(|e| {
                format!("To change how LinXTerm is signed in to, first give what it asks now. {e}")
            })?;
        }
        let mut codes = None;
        match action {
            "lock_state" => {}
            "lock_password_set" => {
                lock.set_password(&text("password"))?;
                if lock.state(now).recovery_left == 0 {
                    codes = Some(lock.new_recovery_codes()?);
                }
            }
            "lock_password_remove" => lock.remove_password(),
            "lock_authenticator_begin" => {
                let setup = AppLock::begin_authenticator(&account())?;
                self.as_mut().rust_mut().lock.pending_secret =
                    Some(Zeroizing::new(setup.secret.clone()));
                return Ok(json!(setup));
            }
            "lock_authenticator_confirm" => {
                let secret = self
                    .rust()
                    .lock
                    .pending_secret
                    .clone()
                    .ok_or("Start setting up the authenticator again.")?;
                lock.confirm_authenticator(&secret, &text("code"), now)?;
                self.as_mut().rust_mut().lock.pending_secret = None;
                if lock.state(now).recovery_left == 0 {
                    codes = Some(lock.new_recovery_codes()?);
                }
            }
            "lock_authenticator_remove" => lock.remove_authenticator(),
            "lock_recovery_new" => {
                if !lock.configured() {
                    return Err("Set up a login password or an authenticator first.".into());
                }
                codes = Some(lock.new_recovery_codes()?);
            }
            "lock_options" => {
                if let Some(on) = payload.get("at_start").and_then(Value::as_bool) {
                    lock.set_at_start(on)?;
                }
                if let Some(minutes) = payload.get("idle_minutes") {
                    lock.set_idle(minutes.as_u64().map(|m| m.min(u64::from(u32::MAX)) as u32))?;
                }
            }
            "lock_unlock" => {
                let result = lock.unlock(&text("password"), &text("code"), &text("recovery"), now);
                lock.save(&directory)?;
                result?;
                self.as_mut().rust_mut().lock.locked = false;
                return Ok(json!({"state":lock.state(now)}));
            }
            "lock_now" => {
                if !lock.configured() {
                    return Err("Set up a login password or an authenticator in Configuration, Security first.".into());
                }
                self.as_mut().rust_mut().lock.locked = true;
                return Ok(json!({"state":lock.state(now)}));
            }
            _ => return Err("This is not a sign-in setting.".into()),
        }
        lock.save(&directory)?;
        Ok(json!({"state":lock.state(now),"recovery_codes":codes}))
    }
}
