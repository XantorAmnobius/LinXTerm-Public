//! Installing LinXTerm for one person, upgrading it, and taking it away again.
//!
//! Each version goes in a folder of its own under `versions`, and small launchers at the top start the
//! one named in `current-version`. An upgrade only adds a folder and changes that name, so apps that
//! have LinXTerm's adapter open are not disturbed, and the previous version stays to go back to. What
//! was added outside the installation, such as shortcuts, is written down in `install.json`, so that
//! removing takes away exactly that and nothing else. A person's sessions and settings live elsewhere
//! and are never touched.
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const RECORD: &str = "install.json";
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn name(base: &str) -> String {
    format!("{base}{EXE}")
}

/// What a package must hold to be installed.
fn required() -> Vec<String> {
    [
        "LinXTerm",
        "LinXTerm-MCP",
        "LinXTerm-Launcher",
        "LinXTerm-MCP-Launcher",
    ]
    .iter()
    .map(|n| name(n))
    .collect()
}

pub fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 80
        && !version.starts_with('.')
        && version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
}

pub fn package_version(package: &Path) -> Result<String, String> {
    let version = std::fs::read_to_string(package.join("VERSION"))
        .map_err(|_| "The package has no VERSION file.".to_string())?
        .trim()
        .to_string();
    if !valid_version(&version) {
        return Err("The package's version is not a valid name.".into());
    }
    Ok(version)
}

/// Where this person's installation goes when nothing else is chosen.
pub fn default_root() -> Result<PathBuf, String> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA")
            .ok_or("The local application data folder is not known.")?;
        Ok(PathBuf::from(local).join("Programs").join("LinXTerm"))
    } else {
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
            .ok_or("The home folder is not known.")?;
        Ok(data.join("LinXTerm"))
    }
}

/// Where an installation for everyone on the computer goes: Program Files on Windows.
pub fn machine_root() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("Installing for everyone is offered on Windows.".into());
    }
    std::env::var_os("ProgramFiles")
        .map(|folder| PathBuf::from(folder).join("LinXTerm"))
        .ok_or_else(|| "The Program Files folder is not known.".to_string())
}

/// Whether this program runs with administrator rights, as installing for everyone needs.
#[cfg(windows)]
pub fn elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the token handle is this function's own and closed before it returns.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        CloseHandle(token);
        read != 0 && elevation.TokenIsElevated != 0
    }
}
#[cfg(not(windows))]
pub fn elevated() -> bool {
    false
}

/// Runs `program` with `arguments` after Windows asks the person for administrator rights, and
/// waits for it: its exit code, or why it did not run. Declining Windows' question is said plainly.
#[cfg(windows)]
pub fn run_elevated(program: &Path, arguments: &str) -> Result<u32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    let wide = |text: &str| {
        text.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (verb, file, parameters) = (
        wide("runas"),
        wide(&program.display().to_string()),
        wide(arguments),
    );
    // SAFETY: every string outlives the call, and the process handle is closed here.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED {
                "Windows' question for administrator rights was declined, so nothing was installed."
                    .into()
            } else {
                "The installer could not be started with administrator rights.".into()
            });
        }
        if info.hProcess.is_null() {
            return Err("The installer with administrator rights could not be followed.".into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// The arguments for one Windows command line, each quoted as Windows' own programs read them.
pub fn command_line(arguments: &[String]) -> String {
    arguments
        .iter()
        .map(|argument| {
            if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
                return argument.clone();
            }
            let mut quoted = String::from("\"");
            let mut slashes = 0;
            for c in argument.chars() {
                match c {
                    '\\' => slashes += 1,
                    '"' => {
                        quoted.push_str(&"\\".repeat(slashes * 2 + 1));
                        quoted.push('"');
                        slashes = 0;
                    }
                    _ => {
                        quoted.push_str(&"\\".repeat(slashes));
                        quoted.push(c);
                        slashes = 0;
                    }
                }
            }
            quoted.push_str(&"\\".repeat(slashes * 2));
            quoted.push('"');
            quoted
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What is installed now, if anything.
pub fn current(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("current-version"))
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| valid_version(v))
}

/// The installation a running program belongs to, if it is one of its versions, and which.
fn version_of(program: &Path) -> Option<(PathBuf, String)> {
    let version = program.parent()?;
    let versions = version.parent()?;
    if versions.file_name()? != "versions" {
        return None;
    }
    let name = version.file_name()?.to_string_lossy().into_owned();
    Some((versions.parent()?.to_path_buf(), name))
}

/// What to start, or to write down for later, in place of LinXTerm's own `program`: the launcher of
/// the installation it is in, which goes on working after updates; or the program itself.
pub fn launcher_for(program: &Path) -> PathBuf {
    if let Some(kept) = crate::store_app::name_for(&name("LinXTerm")) {
        return kept;
    }
    version_of(program)
        .map(|(root, _)| root.join(name("LinXTerm")))
        .filter(|launcher| launcher.is_file())
        .unwrap_or_else(|| program.to_path_buf())
}

/// Whether an update has put another version in the place of the one `program` is.
pub fn superseded(program: &Path) -> bool {
    version_of(program)
        .and_then(|(root, own)| current(&root).map(|now| now != own))
        .unwrap_or(false)
}

/// What installing added outside the installation, to be taken away with it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    #[serde(default)]
    pub shortcuts: Vec<PathBuf>,
    #[serde(default)]
    pub registry: Option<String>,
    /// Installed for everyone on the computer: the entry in Settings, Apps is the machine's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub machine: bool,
}

impl Record {
    pub fn load(root: &Path) -> Record {
        std::fs::read_to_string(root.join(RECORD))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    fn save(&self, root: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_replacing(&root.join(RECORD), text.as_bytes())
    }
}

fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let staged = path.with_file_name(format!(
        ".{}.new-{}",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&staged, bytes)
        .map_err(|e| format!("{} could not be written: {e}.", path.display()))?;
    std::fs::rename(&staged, path).map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        format!("{} could not be written: {e}.", path.display())
    })
}

fn copy_tree(from: &Path, to: &Path) -> Result<u64, String> {
    let mut total = 0;
    std::fs::create_dir_all(to).map_err(|e| format!("{} could not be made: {e}.", to.display()))?;
    for entry in std::fs::read_dir(from)
        .map_err(|e| format!("{} could not be read: {e}.", from.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            total += copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            total += std::fs::copy(entry.path(), &target)
                .map_err(|e| format!("{} could not be copied: {e}.", entry.path().display()))?;
        }
    }
    Ok(total)
}

/// A full path in its ordinary form. Windows' canonical form starts with `\\?\`, which shortcuts,
/// Settings and some programs do not take.
fn plain(path: &Path) -> Result<PathBuf, String> {
    let full = path
        .canonicalize()
        .map_err(|_| format!("{} could not be found.", path.display()))?;
    let text = full.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return Ok(PathBuf::from(format!(r"\\{rest}")));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(full)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Puts the package's own `source` at `target`, over an earlier version's, so that a fix in a
/// launcher, the uninstaller or the C++ runtime reaches an installation that is already there. One
/// that is running goes on undisturbed: Windows lets its file be renamed, and the next update or
/// removal takes the renamed one away.
fn refresh(source: &Path, target: &Path) -> Result<(), String> {
    if target.exists() && same_file(source, target) {
        return Ok(());
    }
    let failed = |e: std::io::Error| format!("{} could not be installed: {e}.", target.display());
    let mut nonce = [0_u8; 6];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let mark: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let file = target.file_name().unwrap_or_default().to_string_lossy();
    let staged = target.with_file_name(format!(".{file}.new-{mark}"));
    let aside = target.with_file_name(format!(".{file}{REPLACED}{mark}"));
    if let Err(e) = std::fs::copy(source, &staged) {
        let _ = std::fs::remove_file(&staged);
        return Err(failed(e));
    }
    let had = target.exists();
    if had {
        if let Err(e) = std::fs::rename(target, &aside) {
            let _ = std::fs::remove_file(&staged);
            return Err(failed(e));
        }
    }
    if let Err(e) = std::fs::rename(&staged, target) {
        if had {
            let _ = std::fs::rename(&aside, target);
        }
        let _ = std::fs::remove_file(&staged);
        return Err(failed(e));
    }
    let _ = std::fs::remove_file(&aside);
    Ok(())
}

/// In the name of a file that an update put aside because it was running.
const REPLACED: &str = ".replaced-";

/// Takes away what earlier updates put aside, where nothing runs it any more.
fn clear_replaced(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && name.contains(REPLACED) && entry.path().is_file() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    pub root: PathBuf,
    pub version: String,
    pub previous: Option<String>,
    /// Whether this version was already there, so nothing needed copying.
    pub already: bool,
    pub bytes: u64,
}

/// Installs the package into `root`, or upgrades what is there. Installed versions are kept.
pub fn install_runtime(package: &Path, root: &Path, version: &str) -> Result<Installed, String> {
    if !valid_version(version) {
        return Err("That is not a valid version name.".into());
    }
    let package = plain(package).map_err(|_| "The package could not be found.".to_string())?;
    std::fs::create_dir_all(root)
        .map_err(|e| format!("{} could not be made: {e}.", root.display()))?;
    let root = plain(root)?;
    if root == package || root.starts_with(&package) {
        return Err("Choose an installation folder outside the package.".into());
    }
    for file in required() {
        if !package.join(&file).is_file() {
            return Err(format!("The package is missing {file}."));
        }
    }
    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
    let destination = versions.join(version);
    let previous = current(&root);
    let mut bytes = 0;
    let already = destination.exists();
    if already {
        for file in [name("LinXTerm"), name("LinXTerm-MCP")] {
            if !same_file(&package.join(&file), &destination.join(&file)) {
                return Err("This version is already installed with different programs. Installed versions are kept, so choose a new version name.".into());
            }
        }
    } else {
        let mut nonce = [0_u8; 6];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let staged = versions.join(format!(
            ".install-{}",
            nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        let copied = copy_tree(&package, &staged);
        match copied {
            Ok(total) => bytes = total,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&staged);
                return Err(error);
            }
        }
        std::fs::rename(&staged, &destination).map_err(|e| {
            let _ = std::fs::remove_dir_all(&staged);
            format!("The new version could not be put in place: {e}.")
        })?;
    }
    clear_replaced(&root);
    for (from, to) in [
        ("LinXTerm-MCP-Launcher", "LinXTerm-MCP"),
        ("LinXTerm-Launcher", "LinXTerm"),
    ] {
        refresh(&package.join(name(from)), &root.join(name(to)))?;
    }
    let mut extras = vec![name("Uninstall-LinXTerm")];
    if cfg!(windows) {
        extras.extend(["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"].map(String::from));
    } else {
        extras.push("linxterm.svg".into());
    }
    for file in extras {
        let source = package.join(&file);
        if source.is_file() {
            refresh(&source, &root.join(&file))?;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for file in ["LinXTerm", "LinXTerm-MCP", "Uninstall-LinXTerm"] {
            let path = root.join(file);
            if path.is_file() {
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
    let selected = root.join("current-version");
    if selected.is_file() {
        std::fs::copy(&selected, root.join("current-version.previous"))
            .map_err(|e| e.to_string())?;
    }
    write_replacing(&selected, format!("{version}\n").as_bytes())?;
    Ok(Installed {
        root,
        version: version.to_string(),
        previous,
        already,
        bytes,
    })
}

/// Removes an installation: what installing put in `root`, then what it recorded outside it. Anything
/// else found in `root` is left, and with it the folder. A person's own data is never touched.
pub fn remove(root: &Path) -> Result<Vec<String>, String> {
    let root = plain(root).map_err(|_| "There is no installation there.".to_string())?;
    if !root.join("current-version").is_file() || !root.join("versions").is_dir() {
        return Err("That folder does not hold a LinXTerm installation.".into());
    }
    let record = Record::load(&root);
    // Moving the versions aside first finds anything still running, before anything is gone.
    let aside = root.join(format!("versions.removing-{}", std::process::id()));
    std::fs::rename(root.join("versions"), &aside).map_err(|_| {
        "LinXTerm, or an app using its adapter, is still running. Close them and try again."
            .to_string()
    })?;
    let mut removed = Vec::new();
    std::fs::remove_dir_all(&aside)
        .map_err(|e| format!("The versions could not all be removed: {e}."))?;
    removed.push(root.join("versions").display().to_string());
    // The optional browser engine, kept beside the versions.
    let components = root.join("components");
    if components.is_dir() && std::fs::remove_dir_all(&components).is_ok() {
        removed.push(components.display().to_string());
    }
    let mut files = vec![
        name("LinXTerm"),
        name("LinXTerm-MCP"),
        "current-version".into(),
        "current-version.previous".into(),
        "codex-linxterm.toml".into(),
        RECORD.into(),
        "linxterm.svg".into(),
    ];
    if cfg!(windows) {
        files.extend(["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"].map(String::from));
    } else {
        files.push(name("Uninstall-LinXTerm"));
    }
    for file in files {
        let path = root.join(&file);
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed.push(path.display().to_string());
        }
    }
    clear_replaced(&root);
    for shortcut in &record.shortcuts {
        if shortcut.is_file() && std::fs::remove_file(shortcut).is_ok() {
            removed.push(shortcut.display().to_string());
        }
    }
    if let Some(key) = &record.registry {
        if integration::unregister(key, record.machine).is_ok() {
            removed.push(format!("the entry in Settings, Apps ({key})"));
        }
    }
    // On Windows the uninstaller may be the program running now, and goes last, from elsewhere.
    let _ = std::fs::remove_dir(&root);
    Ok(removed)
}

/// What the person chose to have added beyond the installation folder.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Options {
    #[serde(default)]
    pub menu: bool,
    #[serde(default)]
    pub desktop: bool,
    /// The name of the entry in Settings, Apps on Windows, if it is to have one.
    #[serde(default)]
    pub registry: Option<String>,
    /// For everyone on the computer: the shared Start menu and desktop, and the machine's entry.
    #[serde(default)]
    pub machine: bool,
}

/// Adds shortcuts and the uninstall entry, and writes down what was added.
pub fn integrate(root: &Path, version: &str, options: &Options) -> Result<Record, String> {
    let root = plain(root)?;
    let mut record = Record::load(&root);
    record.machine = options.machine;
    let add = |path: PathBuf, record: &mut Record| {
        if !record.shortcuts.contains(&path) {
            record.shortcuts.push(path);
        }
    };
    if options.menu {
        add(
            integration::menu_entry(&root, options.machine)?,
            &mut record,
        );
    }
    if options.desktop {
        add(
            integration::desktop_entry(&root, options.machine)?,
            &mut record,
        );
    }
    if let Some(key) = &options.registry {
        integration::register(
            key,
            &root,
            version,
            size_of(&root.join("versions").join(version)),
            options.machine,
        )?;
        record.registry = Some(key.clone());
    }
    record.save(&root)?;
    Ok(record)
}

fn size_of(folder: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => total += size_of(&entry.path()),
                Ok(_) => total += entry.metadata().map(|m| m.len()).unwrap_or(0),
                Err(_) => {}
            }
        }
    }
    total
}

/// A session's name as a file name: characters no system allows become `_`, and it is kept short.
pub fn shortcut_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').to_string();
    if cleaned.is_empty() {
        "LinXTerm session".into()
    } else {
        cleaned
    }
}

#[cfg(windows)]
pub mod integration {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const NO_WINDOW: u32 = 0x0800_0000;

    fn known(name: &str) -> Result<PathBuf, String> {
        std::env::var_os(name)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{name} is not known."))
    }

    /// Writes a shortcut through Windows' own shortcut object. The paths go in by the environment,
    /// never into the script's text, so no path can change what the script does.
    fn shortcut(file: &Path, target: &Path, arguments: &str) -> Result<(), String> {
        let script = "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:LINXTERM_LINK);$s.TargetPath=$env:LINXTERM_TARGET;$s.Arguments=$env:LINXTERM_ARGUMENTS;$s.WorkingDirectory=$env:LINXTERM_FOLDER;$s.IconLocation=$env:LINXTERM_ICON;$s.Description='LinXTerm';$s.Save()";
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        // The name Windows keeps for a program from the Store has no picture in it.
        let icon = crate::store_app::icon().unwrap_or_else(|| {
            let mut own = target.as_os_str().to_os_string();
            own.push(",0");
            own
        });
        let status = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .env("LINXTERM_LINK", file)
            .env("LINXTERM_TARGET", target)
            .env("LINXTERM_ARGUMENTS", arguments)
            .env("LINXTERM_ICON", icon)
            .env("LINXTERM_FOLDER", target.parent().unwrap_or(target))
            .creation_flags(NO_WINDOW)
            .status()
            .map_err(|e| format!("The shortcut could not be made: {e}."))?;
        if !status.success() || !file.is_file() {
            return Err(format!(
                "The shortcut {} could not be made.",
                file.display()
            ));
        }
        Ok(())
    }

    pub fn menu_entry(root: &Path, machine: bool) -> Result<PathBuf, String> {
        let file = known(if machine { "ProgramData" } else { "APPDATA" })?
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("LinXTerm.lnk");
        shortcut(&file, &root.join("LinXTerm.exe"), "")?;
        Ok(file)
    }

    fn desktop_folder() -> Result<PathBuf, String> {
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Environment]::GetFolderPath('Desktop')",
            ])
            .creation_flags(NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        let folder = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if folder.is_empty() {
            return Err("The desktop folder is not known.".into());
        }
        Ok(PathBuf::from(folder))
    }

    pub fn desktop_entry(root: &Path, machine: bool) -> Result<PathBuf, String> {
        let folder = if machine {
            known("PUBLIC")?.join("Desktop")
        } else {
            desktop_folder()?
        };
        let file = folder.join("LinXTerm.lnk");
        shortcut(&file, &root.join("LinXTerm.exe"), "")?;
        Ok(file)
    }

    /// A desktop shortcut that opens one saved session with `program`.
    pub fn session_entry(program: &Path, name: &str, id: &str) -> Result<PathBuf, String> {
        let file = desktop_folder()?.join(format!("{}.lnk", super::shortcut_name(name)));
        shortcut(&file, program, &format!("--open-session={id}"))?;
        Ok(file)
    }

    fn key(name: &str, machine: bool) -> String {
        format!(
            "{}\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{name}",
            if machine { "HKLM" } else { "HKCU" }
        )
    }

    fn reg(arguments: &[&str]) -> Result<(), String> {
        let status = Command::new("reg.exe")
            .args(arguments)
            .creation_flags(NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("The entry in Settings, Apps could not be written.".into())
        }
    }

    pub fn register(
        name: &str,
        root: &Path,
        version: &str,
        bytes: u64,
        machine: bool,
    ) -> Result<(), String> {
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("That is not a valid entry name.".into());
        }
        let key = key(name, machine);
        let uninstaller = format!("\"{}\"", root.join("Uninstall-LinXTerm.exe").display());
        let icon = root.join("LinXTerm.exe").display().to_string();
        let location = root.display().to_string();
        let size = (bytes / 1024).to_string();
        for (value, kind, data) in [
            ("DisplayName", "REG_SZ", "LinXTerm"),
            ("DisplayVersion", "REG_SZ", version),
            ("Publisher", "REG_SZ", "LinXTerm Project"),
            ("InstallLocation", "REG_SZ", location.as_str()),
            ("DisplayIcon", "REG_SZ", icon.as_str()),
            ("UninstallString", "REG_SZ", uninstaller.as_str()),
            ("NoModify", "REG_DWORD", "1"),
            ("NoRepair", "REG_DWORD", "1"),
            ("EstimatedSize", "REG_DWORD", size.as_str()),
        ] {
            reg(&["add", &key, "/v", value, "/t", kind, "/d", data, "/f"])?;
        }
        Ok(())
    }

    pub fn registered(name: &str) -> bool {
        Command::new("reg.exe")
            .args(["query", &key(name, false), "/v", "DisplayName"])
            .creation_flags(NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    pub fn unregister(name: &str, machine: bool) -> Result<(), String> {
        reg(&["delete", &key(name, machine), "/f"])
    }
}

#[cfg(not(windows))]
pub mod integration {
    use super::*;

    fn data_home() -> Result<PathBuf, String> {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
            .ok_or_else(|| "The home folder is not known.".to_string())
    }

    /// A desktop entry's Exec field, quoted by its own rules.
    fn quoted(path: &Path) -> String {
        let mut text = String::from("\"");
        for c in path.display().to_string().chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                text.push('\\');
            }
            text.push(c);
        }
        text.push('"');
        text.replace('%', "%%")
    }

    pub fn entry_text(root: &Path) -> String {
        let program = quoted(&root.join("LinXTerm"));
        format!(
            "[Desktop Entry]\nType=Application\nName=LinXTerm\nGenericName=Terminal and remote desktop\nComment=Terminals, SSH, RDP, VNC and files\nExec={program}\nIcon=linxterm\nTerminal=false\nCategories=Network;RemoteAccess;System;TerminalEmulator;\nActions=SetUpAiApps;DefaultTheme;\n\n[Desktop Action SetUpAiApps]\nName=Set up AI apps\nExec={program} --agent-setup\n\n[Desktop Action DefaultTheme]\nName=LinXTerm (default theme)\nExec={program} --default-theme\n"
        )
    }

    fn write_entry(file: &Path, root: &Path) -> Result<(), String> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(file, entry_text(root))
            .map_err(|e| format!("{} could not be written: {e}.", file.display()))?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755));
        Ok(())
    }

    pub fn menu_entry(root: &Path, _machine: bool) -> Result<PathBuf, String> {
        let home = data_home()?;
        let icon = root.join("linxterm.svg");
        if icon.is_file() {
            let target = home
                .join("icons")
                .join("hicolor")
                .join("scalable")
                .join("apps");
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            std::fs::copy(&icon, target.join("linxterm.svg")).map_err(|e| e.to_string())?;
        }
        let file = home.join("applications").join("linxterm.desktop");
        write_entry(&file, root)?;
        Ok(file)
    }

    fn desktop_folder() -> Result<PathBuf, String> {
        std::env::var_os("XDG_DESKTOP_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Desktop")))
            .ok_or_else(|| "The desktop folder is not known.".to_string())
    }

    pub fn desktop_entry(root: &Path, _machine: bool) -> Result<PathBuf, String> {
        let file = desktop_folder()?.join("linxterm.desktop");
        write_entry(&file, root)?;
        Ok(file)
    }

    /// A desktop entry that opens one saved session with `program`.
    pub fn session_entry(program: &Path, name: &str, id: &str) -> Result<PathBuf, String> {
        let shown: String = name.chars().filter(|c| !c.is_control()).collect();
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={shown}\nComment=Open this LinXTerm session\nExec={} --open-session={id}\nIcon=linxterm\nTerminal=false\n",
            quoted(program)
        );
        let file =
            desktop_folder()?.join(format!("linxterm-{}.desktop", super::shortcut_name(name)));
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(&file, text)
            .map_err(|e| format!("{} could not be written: {e}.", file.display()))?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755));
        Ok(file)
    }

    pub fn register(_: &str, _: &Path, _: &str, _: u64, _: bool) -> Result<(), String> {
        Err("Settings, Apps is a Windows place.".into())
    }

    pub fn registered(_: &str) -> bool {
        false
    }

    pub fn unregister(_: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
}

/// The marker at the end of a setup program that carries a package.
pub const SETUP_MARK: &[u8; 8] = b"LXTSETUP";
const MOST_PACKED: u64 = 4 * 1024 * 1024 * 1024;

fn safe_relative(path: &str) -> Option<PathBuf> {
    let candidate = Path::new(path);
    if path.is_empty() || path.contains('\\') || path.contains(':') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in candidate.components() {
        match part {
            Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    Some(out)
}

/// Packs a folder, for a setup program to carry.
pub fn pack(folder: &Path) -> Result<Vec<u8>, String> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    fn walk(base: &Path, folder: &Path, out: &mut impl Write) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(folder)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path.strip_prefix(base).map_err(|e| e.to_string())?;
            let text: Vec<String> = relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect();
            let text = text.join("/");
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let bytes = if kind.is_file() {
                std::fs::read(&path).map_err(|e| e.to_string())?
            } else {
                Vec::new()
            };
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            out.write_all(&(text.len() as u32).to_le_bytes())
                .map_err(|e| e.to_string())?;
            out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            out.write_all(&[u8::from(kind.is_dir())])
                .map_err(|e| e.to_string())?;
            out.write_all(&(bytes.len() as u64).to_le_bytes())
                .map_err(|e| e.to_string())?;
            out.write_all(&bytes).map_err(|e| e.to_string())?;
            if kind.is_dir() {
                walk(base, &path, out)?;
            }
        }
        Ok(())
    }
    walk(folder, folder, &mut encoder)?;
    encoder
        .write_all(&0_u32.to_le_bytes())
        .map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

/// Unpacks what `pack` made into an empty folder, refusing any path that would reach outside it.
pub fn unpack(packed: &[u8], destination: &Path) -> Result<u64, String> {
    let mut decoder = flate2::read::ZlibDecoder::new(packed).take(MOST_PACKED);
    let mut total = 0_u64;
    loop {
        let mut length = [0_u8; 4];
        decoder
            .read_exact(&mut length)
            .map_err(|_| "The setup program is damaged.".to_string())?;
        let length = u32::from_le_bytes(length) as usize;
        if length == 0 {
            return Ok(total);
        }
        if length > 4096 {
            return Err("The setup program is damaged.".into());
        }
        let mut text = vec![0_u8; length];
        decoder
            .read_exact(&mut text)
            .map_err(|_| "The setup program is damaged.".to_string())?;
        let text =
            String::from_utf8(text).map_err(|_| "The setup program is damaged.".to_string())?;
        let relative = safe_relative(&text).ok_or("The setup program holds a path it must not.")?;
        let mut header = [0_u8; 9];
        decoder
            .read_exact(&mut header)
            .map_err(|_| "The setup program is damaged.".to_string())?;
        let directory = header[0] == 1;
        let size = u64::from_le_bytes(header[1..9].try_into().unwrap_or_default());
        let target = destination.join(relative);
        if directory {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| format!("{} could not be written: {e}.", target.display()))?;
        let copied =
            std::io::copy(&mut (&mut decoder).take(size), &mut file).map_err(|e| e.to_string())?;
        if copied != size {
            return Err("The setup program is damaged.".into());
        }
        total += size;
    }
}

/// A setup program: the plain program, then the package, then its length and the marker.
pub fn attach(program: &[u8], packed: &[u8]) -> Vec<u8> {
    let mut out = program.to_vec();
    out.extend_from_slice(packed);
    out.extend_from_slice(&(packed.len() as u64).to_le_bytes());
    out.extend_from_slice(SETUP_MARK);
    out
}

/// The package a setup program carries, if it carries one.
pub fn attached(whole: &[u8]) -> Option<&[u8]> {
    let end = whole.len().checked_sub(16)?;
    if &whole[end + 8..] != SETUP_MARK {
        return None;
    }
    let length = u64::from_le_bytes(whole[end..end + 8].try_into().ok()?) as usize;
    let start = end.checked_sub(length)?;
    Some(&whole[start..end])
}
