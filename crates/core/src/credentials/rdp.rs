//! RDP vault work stays off the GUI thread; secrets never cross a QML binding.
use super::{forget, read_saved, save_saved};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use zeroize::Zeroizing;
#[derive(Default)]
pub struct RdpVault {
    key: String,
    lookup: Option<Receiver<Result<Option<Zeroizing<String>>, String>>>,
    writer: Option<Receiver<Result<(), String>>>,
    pub saved: Option<Zeroizing<String>>,
    pub policy: String,
    pub phase: String,
    pub notice: String,
    pub committed: bool,
}
impl RdpVault {
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn forget_saved(&mut self) {
        self.clear_memory();
        let key = self.key.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.writer = Some(rx);
        self.phase = "forgetting".into();
        std::thread::spawn(move || {
            let _ = tx.send(forget(&key));
        });
    }
    pub fn clear_memory(&mut self) {
        self.lookup = None;
        self.saved = None;
    }
    pub fn prepare(&mut self, key: String, policy: &str) {
        if self.key == key
            && self.policy == policy
            && (self.lookup.is_some()
                || self.saved.is_some()
                || self.phase == "rejected"
                || self.phase == "disabled")
        {
            return;
        }
        *self = Self {
            key: key.clone(),
            policy: policy.into(),
            ..Default::default()
        };
        if policy == "never" {
            self.phase = "disabled".into();
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.lookup = Some(rx);
        self.phase = "checking".into();
        std::thread::spawn(move || {
            let _ = tx.send(read_saved(&key));
        });
    }
    pub fn poll(&mut self) {
        let value = self.lookup.as_ref().map(|rx| rx.try_recv());
        match value {
            Some(Ok(result)) => {
                self.lookup = None;
                self.phase = "ready".into();
                match result {
                    Ok(value) => self.saved = value,
                    Err(error) => {
                        self.notice = format!("System vault unavailable: {error}");
                        self.phase = "unavailable".into()
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.lookup = None;
                self.phase = "unavailable".into();
                self.notice =
                    "System vault lookup ended. Enter the password for this connection.".into();
            }
            _ => (),
        }
        let value = self.writer.as_ref().map(|rx| rx.try_recv());
        if let Some(Ok(result)) = value {
            self.writer = None;
            let forgetting = self.phase == "forgetting";
            if forgetting && result.is_ok() {
                self.phase = "forgotten".into();
            }
            self.notice = match result {
                Ok(()) if forgetting => "Saved RDP password forgotten.".into(),
                Ok(()) => "RDP password saved in the system vault.".into(),
                Err(error) => {
                    self.phase = "unavailable".into();
                    format!(
                        "Could not {} RDP password: {error}",
                        if forgetting { "forget" } else { "save" }
                    )
                }
            };
        } else if matches!(value, Some(Err(TryRecvError::Disconnected))) {
            self.writer = None;
            self.phase = "unavailable".into();
            self.notice = "System vault operation ended before completion.".into();
        }
    }
    pub fn manual_password(&mut self) {
        self.lookup = None;
        self.saved = None;
        self.committed = false;
    }
    pub fn rejected(&mut self) {
        self.lookup = None;
        self.saved = None;
        self.phase = "rejected".into();
        self.notice =
            "RDP sign-in was rejected. Enter the password again or forget the saved entry.".into();
    }
    pub fn commit(&mut self, password: Zeroizing<String>) {
        if self.committed || self.policy == "never" || self.key.is_empty() {
            return;
        }
        self.committed = true;
        let key = self.key.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.writer = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(save_saved(&key, password.as_str()));
        });
    }
}
