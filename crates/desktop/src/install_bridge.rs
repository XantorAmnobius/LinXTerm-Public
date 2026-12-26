//! The install window: what a setup program opens. It installs from the package it was started from.
use super::*;
use linxterm_core::install;
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct InstallerState {
    running: Option<std::sync::mpsc::Receiver<Result<Value, String>>>,
    result: Option<Value>,
    root: Option<std::path::PathBuf>,
}

fn package() -> Result<std::path::PathBuf, String> {
    let args: Vec<String> = std::env::args().collect();
    match args
        .iter()
        .position(|a| a == "--package")
        .and_then(|i| args.get(i + 1))
    {
        Some(path) => Ok(std::path::PathBuf::from(path)),
        None => std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
            .ok_or_else(|| "The package is not known.".to_string()),
    }
}

/// The name of the entry in Settings, Apps.
fn registry_name(a: &Value) -> Option<String> {
    if !a["register"].as_bool().unwrap_or(false) || !cfg!(windows) {
        return None;
    }
    Some("LinXTerm".to_string())
}

/// Installs for everyone on the computer through the package's setup program, run with the
/// administrator rights Windows asks the person for. This window stays the person's own, so that
/// LinXTerm is not opened as administrator afterwards.
#[cfg(windows)]
fn elevated_install(
    package: &std::path::Path,
    root: &std::path::Path,
    options: &install::Options,
) -> Result<Value, String> {
    let setup = package.join("Uninstall-LinXTerm.exe");
    if !setup.is_file() {
        return Err("The package has no setup program to install for everyone.".into());
    }
    let result = std::env::temp_dir().join(format!(
        "linxterm-machine-install-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let mut arguments = vec![
        "--install-machine".to_string(),
        "--package".into(),
        package.display().to_string(),
        "--root".into(),
        root.display().to_string(),
        "--result".into(),
        result.display().to_string(),
    ];
    for (on, flag) in [
        (options.menu, "--menu"),
        (options.desktop, "--desktop"),
        (options.registry.is_some(), "--register"),
    ] {
        if on {
            arguments.push(flag.into());
        }
    }
    install::run_elevated(&setup, &install::command_line(&arguments))?;
    let text = std::fs::read_to_string(&result).map_err(|_| {
        "The installer with administrator rights did not say what it did.".to_string()
    })?;
    let _ = std::fs::remove_file(&result);
    let told: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if told["ok"] == true {
        Ok(told["value"].clone())
    } else {
        Err(told["error"]
            .as_str()
            .unwrap_or("Installing for everyone failed.")
            .to_string())
    }
}
#[cfg(not(windows))]
fn elevated_install(
    _: &std::path::Path,
    _: &std::path::Path,
    _: &install::Options,
) -> Result<Value, String> {
    Err("Installing for everyone is offered on Windows.".into())
}

impl qobject::SessionManager {
    pub(super) fn installer(
        mut self: Pin<&mut Self>,
        action: &str,
        a: &Value,
    ) -> Result<Value, String> {
        if !std::env::args().any(|a| a == "--install-wizard") {
            return Err("This is only for installing.".into());
        }
        match action {
            "installer_plan" => {
                let package = package()?;
                let version = install::package_version(&package)?;
                let root = install::default_root()?;
                let machine = install::machine_root().ok();
                Ok(json!({
                    "version":version,
                    "root":root,
                    "installed":install::current(&root),
                    "windows":cfg!(windows),
                    "machine_root":machine,
                    "machine_installed":machine.as_deref().and_then(install::current),
                    "elevated":install::elevated(),
                }))
            }
            "installer_start" => {
                if self.rust().installer.running.is_some() {
                    return Err("Installing has already started.".into());
                }
                let package = package()?;
                let version = install::package_version(&package)?;
                let root = std::path::PathBuf::from(
                    a["root"]
                        .as_str()
                        .filter(|r| !r.trim().is_empty())
                        .ok_or("Choose where to install.")?,
                );
                if !root.is_absolute() {
                    return Err("Choose a full folder path.".into());
                }
                let machine = a["machine"].as_bool().unwrap_or(false) && cfg!(windows);
                let options = install::Options {
                    menu: a["menu"].as_bool().unwrap_or(false),
                    desktop: a["desktop"].as_bool().unwrap_or(false),
                    registry: registry_name(a),
                    machine,
                };
                let (sender, receiver) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let result = if machine && !install::elevated() {
                        elevated_install(&package, &root, &options)
                    } else {
                        install::install_runtime(&package, &root, &version).and_then(|done| {
                            let record = install::integrate(&done.root, &version, &options)?;
                            Ok(json!({"installed":done,"record":record}))
                        })
                    };
                    let _ = sender.send(result);
                });
                let state = &mut self.as_mut().rust_mut().installer;
                state.running = Some(receiver);
                state.result = None;
                Ok(json!({"started":true}))
            }
            "installer_poll" => {
                let finished = self
                    .rust()
                    .installer
                    .running
                    .as_ref()
                    .and_then(|r| r.try_recv().ok());
                if let Some(result) = finished {
                    let state = &mut self.as_mut().rust_mut().installer;
                    state.running = None;
                    state.result = Some(match result {
                        Ok(value) => {
                            state.root = value["installed"]["root"]
                                .as_str()
                                .map(std::path::PathBuf::from);
                            json!({"ok":true,"value":value})
                        }
                        Err(error) => json!({"ok":false,"error":error}),
                    });
                }
                let state = &self.rust().installer;
                Ok(json!({"running":state.running.is_some(),"result":state.result}))
            }
            "installer_launch" => {
                let root = self
                    .rust()
                    .installer
                    .root
                    .clone()
                    .ok_or("Nothing has been installed yet.")?;
                let program = root.join(if cfg!(windows) {
                    "LinXTerm.exe"
                } else {
                    "LinXTerm"
                });
                let mut command = std::process::Command::new(&program);
                if a["agent_setup"].as_bool().unwrap_or(false) {
                    command.arg("--agent-setup");
                }
                command
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|e| format!("LinXTerm could not be started: {e}."))?;
                Ok(json!({"started":program}))
            }
            _ => Err("Unknown installer action.".into()),
        }
    }
}
