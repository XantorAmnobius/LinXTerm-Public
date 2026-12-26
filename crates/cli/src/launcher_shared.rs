//! This stable launcher starts the version that current-version names. An update puts its own in place.
use std::{
    path::PathBuf,
    process::{Command, ExitCode, Stdio},
};
fn target(gui: bool) -> Result<PathBuf, String> {
    let executable =
        std::env::current_exe().map_err(|_| "Cannot locate the LinXTerm installation.")?;
    let root = executable
        .parent()
        .ok_or("Cannot locate the installation directory.")?;
    let version = std::fs::read_to_string(root.join("current-version"))
        .map_err(|_| "Run the LinXTerm per-user installer to select a runtime version.")?;
    let version = version.trim();
    if version.is_empty()
        || version.len() > 80
        || version.starts_with('.')
        || !version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return Err("Invalid installed LinXTerm version.".into());
    }
    let name = match (gui, cfg!(windows)) {
        (true, true) => "LinXTerm.exe",
        (false, true) => "LinXTerm-MCP.exe",
        (true, false) => "LinXTerm",
        (false, false) => "LinXTerm-MCP",
    };
    let target = root
        .join("versions")
        .join(version)
        .join(name)
        .canonicalize()
        .map_err(|_| "The selected LinXTerm runtime is missing; rerun its installer.")?;
    let versions = root
        .join("versions")
        .canonicalize()
        .map_err(|_| "LinXTerm runtime directory is unavailable.")?;
    if !target.starts_with(versions) {
        return Err("Installed runtime resolves outside the LinXTerm versions directory.".into());
    }
    Ok(target)
}
pub fn run(gui: bool) -> ExitCode {
    let result = (|| -> Result<ExitCode, String> {
        let mut command = Command::new(target(gui)?);
        command.args(std::env::args_os().skip(1));
        if gui {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            command.spawn().map_err(|_| "Cannot launch LinXTerm.")?;
            return Ok(ExitCode::SUCCESS);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            Err(format!(
                "Cannot launch the LinXTerm MCP adapter: {}",
                command.exec()
            ))
        }
        #[cfg(not(unix))]
        {
            let status = command
                .status()
                .map_err(|_| "Cannot launch the LinXTerm MCP adapter.")?;
            Ok(ExitCode::from(
                status.code().unwrap_or(1).clamp(0, 255) as u8
            ))
        }
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
