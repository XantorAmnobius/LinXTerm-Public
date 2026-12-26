//! LinXTerm's setup program, and its uninstaller.
//!
//! With a package attached it unpacks that to a folder of its own and opens LinXTerm's install
//! window from there, then removes the folder. Without one it is the uninstaller, which Windows'
//! Settings, Apps runs: it asks first, and takes away only what installing added.
#![cfg_attr(windows, windows_subsystem = "windows")]
use linxterm_core::install;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

#[cfg(windows)]
mod ui {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn tell(text: &str, problem: bool) {
        let (text, caption) = (wide(text), wide("LinXTerm"));
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                if problem { 0x10 } else { 0x40 },
            )
        };
    }
    pub fn ask(text: &str) -> bool {
        let (text, caption) = (wide(text), wide("LinXTerm"));
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                0x4 | 0x20 | 0x100,
            ) == 6
        }
    }
}

#[cfg(not(windows))]
mod ui {
    pub fn tell(text: &str, _: bool) {
        eprintln!("{text}");
    }
    pub fn ask(text: &str) -> bool {
        eprint!("{text} [y/N] ");
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).is_ok() && answer.trim().eq_ignore_ascii_case("y")
    }
}

fn value(args: &[String], flag: &str) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

fn temporary() -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    // create_dir refuses a folder that exists, so a name taken by anything else is never used.
    for attempt in 0..20_u32 {
        let folder = std::env::temp_dir().join(format!(
            "LinXTerm-Setup-{}-{stamp:x}-{attempt}",
            std::process::id()
        ));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("A working folder could not be made: {error}.")),
        }
    }
    Err("A working folder could not be made.".into())
}

fn set_up(packed: &[u8], args: &[String]) -> Result<ExitCode, String> {
    if let Some(destination) = value(args, "--unpack") {
        std::fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
        install::unpack(packed, &destination)?;
        return Ok(ExitCode::SUCCESS);
    }
    let folder = temporary()?;
    let result = (|| {
        install::unpack(packed, &folder)?;
        let program = folder.join(if cfg!(windows) {
            "LinXTerm.exe"
        } else {
            "LinXTerm"
        });
        let mut command = Command::new(&program);
        command
            .arg("--install-wizard")
            .arg("--package")
            .arg(&folder);
        // Anything else given is passed on, such as a test's own flags.
        command
            .args(args.iter().filter(|a| {
                a.starts_with("--install-wizard-") || a.starts_with("--agent-status=")
            }));
        let status = command
            .status()
            .map_err(|e| format!("The install window could not be opened: {e}."))?;
        Ok(ExitCode::from(
            status.code().unwrap_or(1).clamp(0, 255) as u8
        ))
    })();
    // The install window has closed, so nothing here is still in use.
    for _ in 0..20 {
        if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    result
}

/// Installing for everyone on the computer, run by the install window through Windows' question for
/// administrator rights: no window of its own, and what happened goes to the file it was given.
fn install_machine(args: &[String]) -> Result<ExitCode, String> {
    let result = value(args, "--result").ok_or("No result file was given.")?;
    let outcome = (|| -> Result<serde_json::Value, String> {
        if !install::elevated() {
            return Err("Installing for everyone needs administrator rights.".into());
        }
        let package = value(args, "--package").ok_or("No package was given.")?;
        let root = value(args, "--root").ok_or("No folder was given.")?;
        let version = install::package_version(&package)?;
        let options = install::Options {
            menu: args.iter().any(|a| a == "--menu"),
            desktop: args.iter().any(|a| a == "--desktop"),
            registry: args
                .iter()
                .any(|a| a == "--register")
                .then(|| "LinXTerm".to_string()),
            machine: true,
        };
        let done = install::install_runtime(&package, &root, &version)?;
        let record = install::integrate(&done.root, &version, &options)?;
        Ok(serde_json::json!({"installed":done,"record":record}))
    })();
    let text = match outcome {
        Ok(value) => serde_json::json!({"ok":true,"value":value}),
        Err(error) => serde_json::json!({"ok":false,"error":error}),
    };
    // This runs with administrator rights and the folder is the person's own: a file already there, or
    // a link to another, is never written to.
    std::fs::File::create_new(&result)
        .and_then(|mut file| std::io::Write::write_all(&mut file, text.to_string().as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn uninstall(args: &[String]) -> Result<ExitCode, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = match value(args, "--root") {
        Some(root) => root,
        None => current
            .parent()
            .ok_or("The installation is not known.")?
            .to_path_buf(),
    };
    let yes = args.iter().any(|a| a == "--yes");
    let quiet = args.iter().any(|a| a == "--quiet");
    if !root.join("current-version").is_file() {
        return Err(format!(
            "There is no LinXTerm installation at {}.",
            root.display()
        ));
    }
    if !yes
        && !ui::ask(&format!(
            "Remove LinXTerm from {}?\n\nYour sessions, settings and agent action logs are kept.",
            root.display()
        ))
    {
        return Ok(ExitCode::SUCCESS);
    }
    // Installed for everyone, it is removed with administrator rights: Windows asks for them, and the
    // removing goes on there.
    #[cfg(windows)]
    if install::Record::load(&root).machine && !install::elevated() {
        let current = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut again: Vec<String> = args.iter().filter(|a| *a != "--yes").cloned().collect();
        again.push("--yes".into());
        install::run_elevated(&current, &install::command_line(&again))?;
        return Ok(ExitCode::SUCCESS);
    }
    // Windows cannot remove a program while it runs, so the removing is done by a copy elsewhere.
    if cfg!(windows) && current.starts_with(&root) && !args.iter().any(|a| a == "--from-copy") {
        let folder = temporary()?;
        let copy = folder.join("Uninstall-LinXTerm.exe");
        std::fs::copy(&current, &copy).map_err(|e| e.to_string())?;
        let mut command = Command::new(&copy);
        command
            .arg("--yes")
            .arg("--from-copy")
            .arg("--root")
            .arg(&root);
        if quiet {
            command.arg("--quiet");
        }
        command
            .spawn()
            .map_err(|e| format!("The uninstaller could not start: {e}."))?;
        return Ok(ExitCode::SUCCESS);
    }
    std::thread::sleep(std::time::Duration::from_millis(
        if args.iter().any(|a| a == "--from-copy") {
            700
        } else {
            0
        },
    ));
    let removed = install::remove(&root)?;
    let own = root.join(if cfg!(windows) {
        "Uninstall-LinXTerm.exe"
    } else {
        "Uninstall-LinXTerm"
    });
    if own.is_file() && own != current {
        let _ = std::fs::remove_file(&own);
    }
    let _ = std::fs::remove_dir(&root);
    if quiet {
        println!("{}", serde_json::json!({"removed":removed}));
    } else {
        ui::tell(
            "LinXTerm was removed. Your sessions and settings are kept.",
            false,
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = (|| {
        if args.iter().any(|a| a == "--install-machine") {
            return install_machine(&args);
        }
        let current = std::env::current_exe().map_err(|e| e.to_string())?;
        let whole = std::fs::read(&current)
            .map_err(|e| format!("The setup program could not read itself: {e}."))?;
        match install::attached(&whole) {
            Some(packed) => set_up(packed, &args),
            None => uninstall(&args),
        }
    })();
    match result {
        Ok(code) => code,
        Err(error) => {
            if args.iter().any(|a| a == "--quiet") {
                eprintln!("{error}");
            } else {
                ui::tell(&error, true);
            }
            ExitCode::FAILURE
        }
    }
}
