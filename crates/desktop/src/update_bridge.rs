//! Checking for, downloading and opening updates. Nothing connects until the person
//! asks, or turned on checking at start; nothing is downloaded or installed without their yes in the
//! window. Agents have none of these actions.
use super::*;
use linxterm_core::updates::{self, Offer};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Default, Serialize)]
pub struct UpdateJob {
    /// idle, checking, checked, downloading, downloaded or failed.
    pub phase: String,
    pub offer: Option<Offer>,
    pub received: u64,
    pub total: u64,
    pub path: String,
    pub error: String,
    #[serde(skip)]
    pub cancel: bool,
}

pub fn new_job() -> Arc<Mutex<UpdateJob>> {
    Arc::new(Mutex::new(UpdateJob {
        phase: "idle".into(),
        ..UpdateJob::default()
    }))
}

impl qobject::SessionManager {
    /// Starts a check on its own thread; the window reads how it went.
    pub(super) fn start_update_check(&self) -> Result<(), String> {
        if linxterm_core::store_app::package().is_some() {
            return Err("The Microsoft Store keeps this LinXTerm up to date.".into());
        }
        let settings = self.rust().workspace.preferences.updates.clone();
        settings.validate()?;
        if !settings.ready() {
            return Err(
                "Set the update manifest's address and its public key in Configuration first."
                    .into(),
            );
        }
        let job = self.rust().update_job.clone();
        {
            let mut state = job.lock().map_err(|_| "The update's state was lost.")?;
            if matches!(state.phase.as_str(), "checking" | "downloading") {
                return Err("An update check or download is under way.".into());
            }
            *state = UpdateJob {
                phase: "checking".into(),
                ..UpdateJob::default()
            };
        }
        std::thread::spawn(move || {
            let current = linxterm_core::package_version();
            let result = updates::check(&settings, current.as_deref());
            if let Ok(mut state) = job.lock() {
                match result {
                    Ok(offer) => {
                        state.phase = "checked".into();
                        state.offer = Some(offer);
                    }
                    Err(error) => {
                        state.phase = "failed".into();
                        state.error = error;
                    }
                }
            }
        });
        Ok(())
    }

    pub(super) fn update_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let agreed = payload.get("agreed").and_then(Value::as_bool) == Some(true);
        let job = self.rust().update_job.clone();
        match action {
            "update_status" => {
                let state = job.lock().map_err(|_| "The update's state was lost.")?;
                Ok(json!({
                    "job": *state,
                    "ready": self.rust().workspace.preferences.updates.ready(),
                    "built_in": updates::built_in(),
                    "current": linxterm_core::package_version().unwrap_or_else(|| "development build".into()),
                    "platform": updates::platform(),
                    // The .deb: whether Ubuntu's own updates bring LinXTerm's.
                    "ubuntu": updates::from_ubuntu(),
                    // The Store's package: its updates come from there, and its data goes with it.
                    "store": linxterm_core::store_app::package().is_some(),
                    "data_goes": self.rust().path.as_deref().is_some_and(linxterm_core::store_app::goes_with_app),
                }))
            }
            "update_check" => {
                self.start_update_check()?;
                Ok(Value::Null)
            }
            "update_download" => {
                if !agreed {
                    return Err("An update is downloaded only when you choose to.".into());
                }
                let package = {
                    let mut state = job.lock().map_err(|_| "The update's state was lost.")?;
                    let offer = state
                        .offer
                        .clone()
                        .filter(|o| o.newer && state.phase == "checked")
                        .ok_or("Check for updates first: there is no newer version to download.")?;
                    let package = offer
                        .package
                        .ok_or("The update has no package for this kind of computer.")?;
                    state.phase = "downloading".into();
                    state.received = 0;
                    state.total = package.bytes;
                    state.cancel = false;
                    package
                };
                std::thread::spawn(move || {
                    let result = updates::download(&package, &mut |received, total| {
                        let mut state = job.lock().map_err(|_| "lost".to_string())?;
                        state.received = received;
                        state.total = total;
                        if state.cancel {
                            return Err("The download was stopped.".into());
                        }
                        Ok(())
                    });
                    if let Ok(mut state) = job.lock() {
                        match result {
                            Ok(path) => {
                                state.phase = "downloaded".into();
                                state.path = path.to_string_lossy().into_owned();
                            }
                            Err(error) => {
                                state.phase = "failed".into();
                                state.error = error;
                            }
                        }
                    }
                });
                Ok(Value::Null)
            }
            "update_cancel" => {
                if let Ok(mut state) = job.lock() {
                    state.cancel = true;
                }
                Ok(Value::Null)
            }
            // Opens the downloaded package with this computer's own installer, on the person's yes.
            "update_install" => {
                if !agreed {
                    return Err("An update is installed only when you choose to.".into());
                }
                let (path, package) = {
                    let state = job.lock().map_err(|_| "The update's state was lost.")?;
                    if state.phase != "downloaded" {
                        return Err("Download the update first.".into());
                    }
                    (
                        std::path::PathBuf::from(&state.path),
                        state.offer.as_ref().and_then(|o| o.package.clone()),
                    )
                };
                updates::still_whole(&path, &package.ok_or("Download the update first.")?)?;
                let (program, arguments) = updates::installer(&path)?;
                std::process::Command::new(&program)
                    .args(&arguments)
                    .spawn()
                    .map_err(|e| format!("The installer could not be opened: {e}"))?;
                self.as_mut().set_notice(QString::from(
                    if updates::platform() == "linux-x86_64-appimage" {
                        "The new AppImage is in the folder that opened. Put it where the present one is, then start it."
                    } else {
                        "The installer is open. Close LinXTerm when it asks, to finish updating."
                    },
                ));
                Ok(Value::Null)
            }
            _ => Err(format!("Unknown update action {action}.")),
        }
    }
}
