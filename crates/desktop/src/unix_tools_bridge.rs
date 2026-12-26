//! The Packages window's actions: the Unix environments on this computer, a shell
//! or a package manager's job in a tab, and BusyBox for Windows downloaded only on the person's yes.
//! Agents have none of these: a download or an install is the person's to start.
use super::*;
use linxterm_core::unix_tools::{self, Job};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// A BusyBox download under way, or how the last one ended.
#[derive(Default)]
pub struct BusyboxJob {
    pub received: u64,
    pub running: bool,
    pub cancel: bool,
    pub error: String,
}

impl qobject::SessionManager {
    fn unix_environment(&self, id: &str) -> Result<unix_tools::Environment, String> {
        unix_tools::environments()
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "That Unix environment is not on this computer.".to_string())
    }

    pub(super) fn unix_tools_action(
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
        match action {
            "unixtools_list" => {
                let job = self.rust().busybox_job.clone();
                let job = job.lock().map_err(|_| "The download's state was lost.")?;
                Ok(json!({
                    "environments": unix_tools::environments(),
                    "busybox": {
                        "offered": unix_tools::busybox_package(),
                        "installed": unix_tools::installed_busybox().map(|p| p.to_string_lossy().into_owned()),
                        "question": unix_tools::busybox_question().unwrap_or_default(),
                        "downloading": job.running,
                        "received": job.received,
                        "error": job.error,
                    },
                }))
            }
            // Only on the person's yes, in the window, to the question it showed.
            "unixtools_busybox_install" => {
                if payload.get("agreed").and_then(Value::as_bool) != Some(true) {
                    return Err("BusyBox is downloaded only when you agree to the question.".into());
                }
                unix_tools::busybox_question()?;
                let job = self.rust().busybox_job.clone();
                {
                    let mut state = job.lock().map_err(|_| "The download's state was lost.")?;
                    if state.running {
                        return Err("BusyBox is being downloaded already.".into());
                    }
                    *state = BusyboxJob {
                        running: true,
                        ..BusyboxJob::default()
                    };
                }
                std::thread::spawn(move || {
                    let result = unix_tools::install_busybox(&mut |received| {
                        let mut state = job.lock().map_err(|_| "lost".to_string())?;
                        state.received = received;
                        if state.cancel {
                            return Err("The download was stopped.".into());
                        }
                        Ok(())
                    });
                    if let Ok(mut state) = job.lock() {
                        state.running = false;
                        state.error = result.err().unwrap_or_default();
                    }
                });
                Ok(Value::Null)
            }
            "unixtools_busybox_cancel" => {
                if let Ok(mut state) = self.rust().busybox_job.lock() {
                    state.cancel = true;
                }
                Ok(Value::Null)
            }
            "unixtools_busybox_remove" => {
                unix_tools::remove_busybox()?;
                self.as_mut().set_notice(QString::from(
                    "BusyBox was removed from LinXTerm's data folder.",
                ));
                Ok(Value::Null)
            }
            "unixtools_shell" => {
                let environment = self.unix_environment(&text("id"))?;
                let arguments: Vec<&str> =
                    environment.arguments.iter().map(String::as_str).collect();
                let terminal = Terminal::command(&environment.program, &arguments, 30, 100)?;
                Ok(json!(self.as_mut().insert_terminal(
                    environment.name.clone(),
                    "local".into(),
                    terminal,
                    None
                )))
            }
            "unixtools_package" => {
                let environment = self.unix_environment(&text("id"))?;
                let job = Job::parse(&text("job"))?;
                let (program, arguments) =
                    unix_tools::package_command(&environment, job, text("package").trim())?;
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                let terminal = Terminal::command(&program, &arguments, 30, 100)?;
                let title = match job {
                    Job::Update => format!("Updating {}", environment.name),
                    _ => format!(
                        "{} {}: {}",
                        text("job"),
                        environment.name,
                        text("package").trim()
                    ),
                };
                Ok(json!(self.as_mut().insert_terminal(
                    title,
                    "local".into(),
                    terminal,
                    None
                )))
            }
            _ => Err(format!("Unknown Unix tools action {action}.")),
        }
    }
}

pub fn new_job() -> Arc<Mutex<BusyboxJob>> {
    Arc::new(Mutex::new(BusyboxJob::default()))
}
