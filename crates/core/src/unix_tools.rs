//! Unix tools and packages. LinXTerm uses the Unix environments already on this
//! computer: Git for Windows, MSYS2, Cygwin and WSL distributions on Windows, and the system itself
//! on Linux. Each opens a shell in a tab, and one with a package manager LinXTerm knows (apt, dnf,
//! zypper, pacman) searches, installs, removes and updates packages in a tab, where the person sees
//! the command and types any password themself.
//!
//! On Windows, LinXTerm can also download BusyBox for Windows (busybox-w32), a single program with
//! the common Unix commands and a shell. LinXTerm does not include it: only when a person asks does
//! LinXTerm download the one release named here from its author's site, check its SHA-256 against the
//! one the site publishes, and keep it in LinXTerm's data folder. It is GPL-2.0, as BusyBox is; its
//! source is linked beside it. Nothing else is fetched.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// One release of BusyBox for Windows, as its author's site lists it.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Package {
    pub version: &'static str,
    pub url: &'static str,
    /// As published in https://frippery.org/files/busybox/SHA256SUM.
    pub sha256: &'static str,
    pub source: &'static str,
    pub licence: &'static str,
}

#[cfg(all(windows, target_arch = "x86_64"))]
const BUSYBOX: Option<Package> = Some(Package {
    version: "FRP-6354-g5f09fb446 (27 October 2026)",
    url: "https://frippery.org/files/busybox/busybox-w64-FRP-6354-g5f09fb446.exe",
    sha256: "95343c871869cc0ab57ecec26b2f9af0370eb9c954f7e5ddd017163e4e0d09a0",
    source: "https://frippery.org/files/busybox/busybox-w32-FRP-6354-g5f09fb446.tgz",
    licence: "GPL-2.0",
});
#[cfg(not(all(windows, target_arch = "x86_64")))]
const BUSYBOX: Option<Package> = None;

/// The download is about 700 KB; anything much larger is not it.
const MOST_BYTES: usize = 8 << 20;
const MARK: &str = "busybox.linxterm.txt";

/// The BusyBox release this build downloads, where there is one (64-bit Windows).
pub fn busybox_package() -> Option<Package> {
    BUSYBOX
}

fn tools_root() -> Result<PathBuf, String> {
    let store = crate::default_store_path()?;
    Ok(store
        .parent()
        .ok_or("LinXTerm's data folder cannot be found.")?
        .join("tools"))
}

fn installed_in(root: &Path, package: &Package) -> Option<PathBuf> {
    let program = root.join("busybox.exe");
    let mark = std::fs::read_to_string(root.join(MARK)).ok()?;
    (mark
        .lines()
        .any(|l| l == format!("sha256 {}", package.sha256))
        && program.is_file())
    .then_some(program)
}

/// BusyBox as LinXTerm downloaded it, if it has.
pub fn installed_busybox() -> Option<PathBuf> {
    installed_in(&tools_root().ok()?, &busybox_package()?)
}

/// What the person is asked before the download.
pub fn busybox_question() -> Result<String, String> {
    let package = busybox_package().ok_or(
        "BusyBox for Windows is offered on 64-bit Windows only; Linux has its own Unix tools.",
    )?;
    Ok(format!(
        "BusyBox for Windows gives a shell and the common Unix commands (ls, grep, sed, awk, vi, tar, wget and more) in one program, which LinXTerm does not include. Download busybox-w32 {} (about 0.7 MB) from frippery.org now? It is free software under the {} licence; its source is at {}. LinXTerm checks it against the SHA-256 its author publishes and keeps it in LinXTerm's data folder.",
        package.version, package.licence, package.source
    ))
}

fn install_bytes(root: &Path, package: &Package, bytes: &[u8]) -> Result<PathBuf, String> {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if hex != package.sha256 {
        return Err(
            "The download's SHA-256 is not the one BusyBox's author publishes, so it was not used."
                .into(),
        );
    }
    std::fs::create_dir_all(root).map_err(|e| format!("The tools folder: {e}"))?;
    let program = root.join("busybox.exe");
    let staging = root.join(format!(".busybox-{}.exe", std::process::id()));
    std::fs::write(&staging, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&staging, &program) {
        let _ = std::fs::remove_file(&staging);
        return Err(format!("BusyBox could not be put in place: {e}"));
    }
    std::fs::write(
        root.join(MARK),
        format!(
            "busybox-w32\nversion {}\nfrom {}\nsha256 {}\nlicence {}\nsource {}\n",
            package.version, package.url, package.sha256, package.licence, package.source
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok(program)
}

/// Downloads BusyBox. `progress` is told the bytes received, and stops the download with an error.
pub fn install_busybox(
    progress: &mut dyn FnMut(u64) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let package =
        busybox_package().ok_or("BusyBox for Windows is offered on 64-bit Windows only.")?;
    let mut bytes = Vec::new();
    crate::web_fetch::get_into(package.url, MOST_BYTES, &mut |part, _| {
        bytes.extend_from_slice(part);
        progress(bytes.len() as u64)
    })?;
    install_bytes(&tools_root()?, &package, &bytes)
}

/// Removes the BusyBox LinXTerm downloaded.
pub fn remove_busybox() -> Result<(), String> {
    let root = tools_root()?;
    for name in ["busybox.exe", MARK] {
        match std::fs::remove_file(root.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{name} could not be removed: {e}")),
        }
    }
    Ok(())
}

/// A package manager LinXTerm can run in a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Manager {
    Apt,
    Dnf,
    Zypper,
    Pacman,
}

/// A Unix environment on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Environment {
    pub id: String,
    pub name: String,
    /// The program and arguments that open its shell.
    pub program: String,
    pub arguments: Vec<String>,
    pub manager: Option<Manager>,
    /// WSL's distribution, which its commands go through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distribution: Option<String>,
}

fn found(
    id: &str,
    name: &str,
    program: &Path,
    arguments: &[&str],
    manager: Option<Manager>,
) -> Option<Environment> {
    program.is_file().then(|| Environment {
        id: id.into(),
        name: name.into(),
        program: program.to_string_lossy().into_owned(),
        arguments: arguments.iter().map(|a| a.to_string()).collect(),
        manager,
        distribution: None,
    })
}

/// The package manager a Linux system has, from the programs it holds.
fn linux_manager(root: &Path) -> Option<Manager> {
    [
        ("usr/bin/apt-get", Manager::Apt),
        ("usr/bin/dnf", Manager::Dnf),
        ("usr/bin/zypper", Manager::Zypper),
        ("usr/bin/pacman", Manager::Pacman),
    ]
    .into_iter()
    .find(|(program, _)| root.join(program).is_file())
    .map(|(_, manager)| manager)
}

/// The Unix environments this computer has, LinXTerm's own BusyBox among them once downloaded.
pub fn environments() -> Vec<Environment> {
    let mut list = Vec::new();
    if cfg!(windows) {
        if let Some(busybox) = installed_busybox() {
            list.extend(found(
                "busybox",
                "BusyBox (downloaded by LinXTerm)",
                &busybox,
                &["sh", "-l"],
                None,
            ));
        }
        let program_files = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        list.extend(found(
            "git",
            "Git for Windows",
            &program_files.join(r"Git\bin\bash.exe"),
            &["--login", "-i"],
            None,
        ));
        list.extend(found(
            "msys2",
            "MSYS2",
            Path::new(r"C:\msys64\usr\bin\bash.exe"),
            &["--login", "-i"],
            Some(Manager::Pacman),
        ));
        for (id, folder) in [("cygwin", r"C:\cygwin64"), ("cygwin32", r"C:\cygwin")] {
            list.extend(found(
                id,
                "Cygwin",
                &Path::new(folder).join(r"bin\bash.exe"),
                &["--login", "-i"],
                None,
            ));
        }
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let wsl = system.join(r"System32\wsl.exe");
        for distribution in crate::wsl_distributions() {
            // Each distribution's own manager is not known from here; most are Debian or Ubuntu.
            let lower = distribution.to_lowercase();
            let manager =
                if lower.contains("ubuntu") || lower.contains("debian") || lower.contains("kali") {
                    Some(Manager::Apt)
                } else if lower.contains("fedora")
                    || lower.contains("alma")
                    || lower.contains("rocky")
                    || lower.contains("oracle")
                {
                    Some(Manager::Dnf)
                } else if lower.contains("suse") {
                    Some(Manager::Zypper)
                } else if lower.contains("arch") {
                    Some(Manager::Pacman)
                } else {
                    None
                };
            list.push(Environment {
                id: format!("wsl:{distribution}"),
                name: format!("WSL: {distribution}"),
                program: wsl.to_string_lossy().into_owned(),
                arguments: vec!["-d".into(), distribution.clone()],
                manager,
                distribution: Some(distribution),
            });
        }
    } else {
        let shell = ["/bin/bash", "/bin/sh"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file());
        if let Some(shell) = shell {
            list.extend(found(
                "system",
                "This computer",
                shell,
                &["-l"],
                linux_manager(Path::new("/")),
            ));
        }
        list.extend(found(
            "busybox",
            "BusyBox",
            Path::new("/usr/bin/busybox"),
            &["sh", "-l"],
            None,
        ));
    }
    list
}

/// What a package manager is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Search,
    Install,
    Remove,
    Update,
}

impl Job {
    pub fn parse(text: &str) -> Result<Self, String> {
        Ok(match text {
            "search" => Self::Search,
            "install" => Self::Install,
            "remove" => Self::Remove,
            "update" => Self::Update,
            _ => {
                return Err(format!(
                    "{text} is not something LinXTerm asks a package manager."
                ))
            }
        })
    }
}

/// A package's name as the managers write them; nothing that a manager or shell could take as more.
pub fn valid_package(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && name.len() <= 128
        && chars.all(|c| c.is_ascii_alphanumeric() || "+._-:@".contains(c))
}

/// The program and arguments that run `job` for `package` in `environment`, for a terminal tab.
/// No shell reads them. Installing, removing and updating go through sudo where the manager needs
/// it, which asks the person in the tab.
pub fn package_command(
    environment: &Environment,
    job: Job,
    package: &str,
) -> Result<(String, Vec<String>), String> {
    let manager = environment.manager.ok_or_else(|| {
        format!(
            "{} has no package manager LinXTerm can run.",
            environment.name
        )
    })?;
    if job != Job::Update && !valid_package(package) {
        return Err(
            "Give a package's name: letters and digits, with + . _ - : @ inside it.".into(),
        );
    }
    let package = package.to_string();
    let mut command: Vec<String> = match (manager, job) {
        (Manager::Apt, Job::Search) => {
            vec!["apt-cache".into(), "search".into(), "--".into(), package]
        }
        (Manager::Apt, Job::Install) => vec![
            "sudo".into(),
            "apt-get".into(),
            "install".into(),
            "--".into(),
            package,
        ],
        (Manager::Apt, Job::Remove) => vec![
            "sudo".into(),
            "apt-get".into(),
            "remove".into(),
            "--".into(),
            package,
        ],
        (Manager::Apt, Job::Update) => vec!["sudo".into(), "apt-get".into(), "update".into()],
        (Manager::Dnf, Job::Search) => vec!["dnf".into(), "search".into(), "--".into(), package],
        (Manager::Dnf, Job::Install) => vec![
            "sudo".into(),
            "dnf".into(),
            "install".into(),
            "--".into(),
            package,
        ],
        (Manager::Dnf, Job::Remove) => vec![
            "sudo".into(),
            "dnf".into(),
            "remove".into(),
            "--".into(),
            package,
        ],
        (Manager::Dnf, Job::Update) => vec!["sudo".into(), "dnf".into(), "upgrade".into()],
        (Manager::Zypper, Job::Search) => {
            vec!["zypper".into(), "search".into(), "--".into(), package]
        }
        (Manager::Zypper, Job::Install) => vec![
            "sudo".into(),
            "zypper".into(),
            "install".into(),
            "--".into(),
            package,
        ],
        (Manager::Zypper, Job::Remove) => vec![
            "sudo".into(),
            "zypper".into(),
            "remove".into(),
            "--".into(),
            package,
        ],
        (Manager::Zypper, Job::Update) => vec!["sudo".into(), "zypper".into(), "update".into()],
        (Manager::Pacman, Job::Search) => vec!["pacman".into(), "-Ss".into(), "--".into(), package],
        (Manager::Pacman, Job::Install) => vec!["pacman".into(), "-S".into(), "--".into(), package],
        (Manager::Pacman, Job::Remove) => vec!["pacman".into(), "-R".into(), "--".into(), package],
        (Manager::Pacman, Job::Update) => vec!["pacman".into(), "-Syu".into()],
    };
    // MSYS2's pacman needs no sudo; a Linux system's pacman does.
    if manager == Manager::Pacman && job != Job::Search && environment.id != "msys2" {
        command.insert(0, "sudo".into());
    }
    if let Some(distribution) = &environment.distribution {
        let mut arguments = vec!["-d".to_string(), distribution.clone(), "--".to_string()];
        arguments.extend(command);
        return Ok((environment.program.clone(), arguments));
    }
    if environment.id == "msys2" {
        let pacman = Path::new(&environment.program).with_file_name("pacman.exe");
        return Ok((pacman.to_string_lossy().into_owned(), command[1..].to_vec()));
    }
    let program = command.remove(0);
    Ok((program, command))
}
