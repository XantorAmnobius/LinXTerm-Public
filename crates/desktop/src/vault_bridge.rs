//! The window's side of the master password. Nothing here is reachable from the agent bridge: these
//! actions are called by the window's own controls only. Vault and key work runs on its own thread,
//! because the system vault may wait for the user and the key takes a moment to derive.
use super::*;
use linxterm_core::credentials::vault::{self, Imported, SecretStore, SystemStore};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

const UNLOCKED_FOR: Duration = Duration::from_secs(300);
const FREE_ATTEMPTS: u32 = 5;

type Outcome = Result<Value, String>;

#[derive(Default)]
pub(super) struct VaultState {
    unlocked_until: Option<Instant>,
    failures: u32,
    blocked_until: Option<Instant>,
    job: Option<mpsc::Receiver<Outcome>>,
    staged: Arc<Mutex<Vec<Imported>>>,
}

fn store() -> Arc<dyn SecretStore> {
    Arc::new(SystemStore)
}

fn field(payload: &Value, name: &str) -> Result<String, String> {
    payload[name]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Missing {name}."))
}

impl qobject::SessionManager {
    pub(super) fn vault_unlocked(&self) -> bool {
        self.rust()
            .vault
            .unlocked_until
            .is_some_and(|until| Instant::now() < until)
    }

    fn vault_require_unlocked(mut self: Pin<&mut Self>) -> Result<(), String> {
        if !self.vault_unlocked() {
            self.as_mut().rust_mut().vault.unlocked_until = None;
            return Err("Enter the master password first.".into());
        }
        self.as_mut().rust_mut().vault.unlocked_until = Some(Instant::now() + UNLOCKED_FOR);
        Ok(())
    }

    fn vault_begin(
        mut self: Pin<&mut Self>,
        work: impl FnOnce() -> Outcome + Send + 'static,
    ) -> Result<Value, String> {
        if self.rust().vault.job.is_some() {
            return Err("Wait for the last request to finish.".into());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = sender.send(work());
        });
        self.as_mut().rust_mut().vault.job = Some(receiver);
        Ok(json!({"busy":true}))
    }

    fn vault_accounts(&self) -> BTreeMap<String, String> {
        self.password_entries()
    }

    /// Delays guessing, within what a local program could bypass anyway by reading the record.
    fn vault_attempts_open(&self) -> Result<(), String> {
        match self.rust().vault.blocked_until {
            Some(until) if Instant::now() < until => Err(format!(
                "Too many wrong attempts. Try again in {} seconds.",
                (until - Instant::now()).as_secs() + 1
            )),
            _ => Ok(()),
        }
    }

    fn vault_finish(mut self: Pin<&mut Self>, outcome: Outcome) -> Outcome {
        let value = outcome?;
        let mut owner = self.as_mut().rust_mut();
        match value["verified"].as_bool() {
            Some(true) => {
                owner.vault.failures = 0;
                owner.vault.blocked_until = None;
                owner.vault.unlocked_until = Some(Instant::now() + UNLOCKED_FOR);
            }
            Some(false) => {
                owner.vault.failures += 1;
                if owner.vault.failures >= FREE_ATTEMPTS {
                    owner.vault.blocked_until = Some(Instant::now() + Duration::from_secs(30));
                    owner.vault.failures = 0;
                }
                return Err("That master password is not correct.".into());
            }
            None => {}
        }
        if value["lock"] == true {
            owner.vault.unlocked_until = None;
        }
        let mut value = value;
        if let Some(object) = value.as_object_mut() {
            object.remove("verified");
            object.remove("lock");
        }
        Ok(value)
    }

    pub(super) fn vault_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let directory = self.agent_directory()?;
        match action {
            "vault_status" => Ok(json!({
                "master_set":vault::master_exists(&directory),
                "unlocked":self.vault_unlocked(),
                "busy":self.rust().vault.job.is_some(),
                "minimum_master":vault::MIN_MASTER_LENGTH,
                "minimum_file":vault::MIN_FILE_PASSWORD_LENGTH,
            })),
            "vault_poll" => {
                let Some(job) = &self.rust().vault.job else {
                    return Ok(json!({"busy":false}));
                };
                match job.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => Ok(json!({"busy":true})),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.as_mut().rust_mut().vault.job = None;
                        Err("The request ended unexpectedly.".into())
                    }
                    Ok(outcome) => {
                        self.as_mut().rust_mut().vault.job = None;
                        let value = self.as_mut().vault_finish(outcome)?;
                        Ok(json!({"busy":false,"result":value}))
                    }
                }
            }
            "vault_set" => {
                if vault::master_exists(&directory) {
                    return Err("A master password is already set. Change it instead.".into());
                }
                let password = zeroize::Zeroizing::new(field(payload, "password")?);
                self.as_mut().vault_begin(move || {
                    vault::set_master(&directory, &password)?;
                    Ok(json!({"verified":true}))
                })
            }
            "vault_unlock" => {
                self.vault_attempts_open()?;
                let password = zeroize::Zeroizing::new(field(payload, "password")?);
                self.as_mut().vault_begin(move || {
                    Ok(json!({"verified":vault::verify_master(&directory, &password)?}))
                })
            }
            "vault_change" => {
                self.vault_attempts_open()?;
                let current = zeroize::Zeroizing::new(field(payload, "current")?);
                let password = zeroize::Zeroizing::new(field(payload, "password")?);
                self.as_mut().vault_begin(move || {
                    if !vault::verify_master(&directory, &current)? {
                        return Ok(json!({"verified":false}));
                    }
                    vault::set_master(&directory, &password)?;
                    Ok(json!({"verified":true,"changed":true}))
                })
            }
            "vault_remove" => {
                self.vault_attempts_open()?;
                let password = zeroize::Zeroizing::new(field(payload, "password")?);
                self.as_mut().vault_begin(move || {
                    if !vault::verify_master(&directory, &password)? {
                        return Ok(json!({"verified":false}));
                    }
                    vault::remove_master(&directory)?;
                    Ok(json!({"verified":true,"lock":true,"removed":true}))
                })
            }
            "vault_lock" => {
                let mut owner = self.as_mut().rust_mut();
                owner.vault.unlocked_until = None;
                owner.vault.staged.lock().unwrap().clear();
                Ok(json!({"locked":true}))
            }
            // Forgetting the master password costs the saved passwords: only that way is the
            // protection not simply skipped by claiming to have forgotten it.
            "vault_reset" => {
                if payload["confirm"] != json!(true) {
                    return Err("Confirm removing every listed saved password.".into());
                }
                let accounts = self.vault_accounts();
                let secrets = store();
                self.as_mut().vault_begin(move || {
                    let mut failed = 0;
                    for key in accounts.keys() {
                        if secrets.remove(key).is_err() {
                            failed += 1;
                        }
                    }
                    if failed > 0 {
                        return Err(format!(
                            "{failed} saved passwords could not be removed, so the master password was kept."
                        ));
                    }
                    vault::remove_master(&directory)?;
                    Ok(json!({"lock":true,"reset":true}))
                })
            }
            "vault_list" => {
                self.as_mut().vault_require_unlocked()?;
                let accounts = self.vault_accounts();
                let secrets = store();
                self.as_mut().vault_begin(move || {
                    let mut entries = Vec::new();
                    for (key, name) in accounts {
                        let saved = secrets.get(&key)?.is_some();
                        entries.push(json!({"key":key,"name":name,"saved":saved}));
                    }
                    Ok(json!({ "entries": entries }))
                })
            }
            "vault_reveal" => {
                self.as_mut().vault_require_unlocked()?;
                let key = field(payload, "key")?;
                if !self.vault_accounts().contains_key(&key) {
                    return Err("Choose an account listed here.".into());
                }
                let secrets = store();
                self.as_mut().vault_begin(move || {
                    let secret = secrets
                        .get(&key)?
                        .ok_or("No password is saved for this account.")?;
                    Ok(json!({"key":key,"secret":secret.as_str()}))
                })
            }
            "vault_export" => {
                self.as_mut().vault_require_unlocked()?;
                let path = PathBuf::from(field(payload, "path")?);
                let file_password = zeroize::Zeroizing::new(field(payload, "file_password")?);
                let accounts = self.vault_accounts();
                let secrets = store();
                self.as_mut().vault_begin(move || {
                    if !path.is_absolute() {
                        return Err("Choose a full path for the file.".into());
                    }
                    let (text, count) = vault::export(secrets.as_ref(), &accounts, &file_password)?;
                    vault::write_export(Path::new(&path), &text)?;
                    Ok(json!({ "exported": count }))
                })
            }
            "vault_import_preview" => {
                self.as_mut().vault_require_unlocked()?;
                let path = PathBuf::from(field(payload, "path")?);
                let file_password = zeroize::Zeroizing::new(field(payload, "file_password")?);
                let secrets = store();
                let staged = self.rust().vault.staged.clone();
                self.as_mut().vault_begin(move || {
                    let entries = vault::read_export(&path, &file_password)?;
                    let mut listed = Vec::new();
                    for entry in &entries {
                        listed.push(json!({
                            "key":entry.key,"name":entry.name,
                            "exists":secrets.get(&entry.key)?.is_some(),
                        }));
                    }
                    *staged.lock().unwrap() = entries;
                    Ok(json!({ "preview": listed }))
                })
            }
            "vault_import_commit" => {
                self.as_mut().vault_require_unlocked()?;
                let replace = payload["replace"].as_bool().unwrap_or(false);
                let chosen: Vec<String> = payload["keys"]
                    .as_array()
                    .ok_or("Choose what to import.")?
                    .iter()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect();
                let secrets = store();
                let staged = self.rust().vault.staged.clone();
                self.as_mut().vault_begin(move || {
                    let entries = std::mem::take(&mut *staged.lock().unwrap());
                    if entries.is_empty() {
                        return Err("Read the file again first.".into());
                    }
                    let (mut saved, mut kept) = (0, 0);
                    for entry in entries.iter().filter(|e| chosen.contains(&e.key)) {
                        if !replace && secrets.get(&entry.key)?.is_some() {
                            kept += 1;
                            continue;
                        }
                        secrets.set(&entry.key, &entry.secret)?;
                        saved += 1;
                    }
                    Ok(json!({"imported":saved,"kept":kept}))
                })
            }
            _ => Err("Unknown password action.".into()),
        }
    }
}
