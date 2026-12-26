//! Oracle's own client library, which LinXTerm's Oracle sessions need: Oracle Instant Client,
//! Basic Light. LinXTerm does not ship it. The first time a person connects to Oracle, the tab
//! asks; only on their yes does LinXTerm download the one version named here from Oracle's site,
//! check its length and SHA-256 against the values Oracle publishes, and unpack it into a folder of
//! LinXTerm's data. Oracle's licence for it comes inside the download. Nothing else is fetched.
use super::Result;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One download of Oracle Instant Client, as Oracle's download page lists it.
#[derive(Debug, Clone, Copy)]
pub struct Package {
    pub version: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[cfg(all(windows, target_arch = "x86_64"))]
const PACKAGE: Option<Package> = Some(Package {
    version: "23.26.4.0.0",
    url: "https://download.oracle.com/otn_software/nt/instantclient/2326400/instantclient-basiclite-windows.x64-23.26.4.0.0.zip",
    bytes: 60_406_433,
    sha256: "7586c02a2926f619a0b16a9ae32e85bb3605798aa177155b065fffb48a1ee0b8",
});
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PACKAGE: Option<Package> = Some(Package {
    version: "23.26.4.0.0",
    url: "https://download.oracle.com/otn_software/linux/instantclient/2326400/instantclient-basiclite-linux.x64-23.26.4.0.0.zip",
    bytes: 76_612_271,
    sha256: "d049e593bba0041feb15c14ea894e2f1a437377462b99d9bdb6b7ab30b2dd660",
});
#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64")
)))]
const PACKAGE: Option<Package> = None;

const MOST_FILES: usize = 200;
const MOST_UNPACKED: u64 = 768 << 20;
/// The file left beside a finished unpacking, naming what was unpacked.
const MARK: &str = "linxterm-driver.txt";

/// The download this build of LinXTerm uses, if Oracle offers one for this computer.
pub fn package() -> Option<Package> {
    PACKAGE
}

fn drivers_root() -> Result<PathBuf> {
    let store = crate::default_store_path()?;
    Ok(store
        .parent()
        .ok_or("LinXTerm's data folder cannot be found.")?
        .join("drivers"))
}

/// The one folder that holds Oracle's libraries once they are unpacked. Its name does not change
/// with the version, so that Linux can be told where it is before LinXTerm starts.
fn folder_in(root: &Path) -> PathBuf {
    root.join("oracle-instantclient")
}

/// The folder in an unpacked Instant Client that holds its libraries.
fn library_folder(unpacked: &Path) -> Option<PathBuf> {
    let library = if cfg!(windows) {
        "oci.dll"
    } else {
        "libclntsh.so"
    };
    if unpacked.join(library).exists() {
        return Some(unpacked.to_path_buf());
    }
    std::fs::read_dir(unpacked)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.join(library).exists())
}

/// The libraries of the Instant Client unpacked under `root`, when it is the package's and complete.
fn installed_in(root: &Path, package: &Package) -> Option<PathBuf> {
    let folder = folder_in(root);
    let mark = std::fs::read_to_string(folder.join(MARK)).ok()?;
    if !mark
        .lines()
        .any(|l| l == format!("sha256 {}", package.sha256))
    {
        return None;
    }
    library_folder(&folder).filter(|f| *f == folder)
}

/// The libraries of the Instant Client LinXTerm downloaded, if it has.
pub fn installed() -> Option<PathBuf> {
    let package = package()?;
    installed_in(&drivers_root().ok()?, &package)
}

/// What the person is asked before the download.
pub fn question() -> Result<String> {
    let package = package()
        .ok_or("Oracle offers no Instant Client that LinXTerm can use on this kind of computer.")?;
    let host = package
        .url
        .split('/')
        .nth(2)
        .unwrap_or("download.oracle.com");
    Ok(format!(
        "Oracle sessions need Oracle's own client library, which LinXTerm does not include. Download Oracle Instant Client Basic Light {} ({} MB) from {host} now? Oracle's licence for it comes with the download and applies to it; it is kept in LinXTerm's data folder for every Oracle session.",
        package.version,
        package.bytes.div_ceil(1_000_000)
    ))
}

/// Linux: the system's libaio, which Oracle's library needs under the name libaio.so.1. Ubuntu 24.04
/// and later name it libaio.so.1t64; then the second value is true, and LinXTerm puts a link named
/// libaio.so.1 to it in Oracle's own folder, changing nothing of the system's.
#[cfg(target_os = "linux")]
pub fn system_libaio() -> Option<(PathBuf, bool)> {
    let folders = [
        "/usr/lib/x86_64-linux-gnu",
        "/lib/x86_64-linux-gnu",
        "/usr/lib64",
        "/lib64",
        "/usr/lib",
    ];
    for (name, renamed) in [("libaio.so.1", false), ("libaio.so.1t64", true)] {
        for folder in folders {
            let path = Path::new(folder).join(name);
            if path.exists() {
                return Some((path, renamed));
            }
        }
    }
    None
}

/// Checks a downloaded archive against the package and unpacks it under `root`. Returns the
/// folder of its libraries.
fn install_bytes(root: &Path, package: &Package, bytes: &[u8]) -> Result<PathBuf> {
    if bytes.len() as u64 != package.bytes {
        return Err(format!(
            "The download has {} bytes, not the {} Oracle lists, so it was not used.",
            bytes.len(),
            package.bytes
        ));
    }
    let digest = Sha256::digest(bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if hex != package.sha256 {
        return Err(
            "The download's SHA-256 is not the one Oracle lists, so it was not used.".into(),
        );
    }
    std::fs::create_dir_all(root).map_err(|e| format!("The drivers folder: {e}"))?;
    let folder = folder_in(root);
    let staging = root.join(format!(".unpacking-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    crate::crx::unpack_zip(bytes, &staging, "Instant Client", MOST_FILES, MOST_UNPACKED)?;
    let done = (|| {
        // The libraries' own folder becomes the one folder, whatever Oracle names it.
        let libraries =
            library_folder(&staging).ok_or("The download holds no Oracle client library.")?;
        std::fs::write(
            libraries.join(MARK),
            format!(
                "Oracle Instant Client Basic Light\nversion {}\nfrom {}\nsha256 {}\n",
                package.version, package.url, package.sha256
            ),
        )
        .map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        if let Some((libaio, true)) = system_libaio() {
            std::os::unix::fs::symlink(libaio, libraries.join("libaio.so.1"))
                .map_err(|e| e.to_string())?;
        }
        if folder.exists() {
            std::fs::remove_dir_all(&folder)
                .map_err(|e| format!("The old copy could not be replaced: {e}"))?;
        }
        std::fs::rename(&libraries, &folder).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&staging);
        Ok(folder.clone())
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    done
}

/// Downloads the package and unpacks it. `progress` is told the bytes received and expected, and stops
/// the download with an error.
pub fn install(progress: &mut dyn FnMut(u64, u64) -> Result<()>) -> Result<PathBuf> {
    let package = package()
        .ok_or("Oracle offers no Instant Client that LinXTerm can use on this kind of computer.")?;
    let root = drivers_root()?;
    install_from(&root, &package, progress)
}

fn install_from(
    root: &Path,
    package: &Package,
    progress: &mut dyn FnMut(u64, u64) -> Result<()>,
) -> Result<PathBuf> {
    let mut bytes = Vec::with_capacity(package.bytes as usize);
    let most = package.bytes as usize + 1;
    crate::web_fetch::get_into(package.url, most, &mut |part, _| {
        bytes.extend_from_slice(part);
        progress(bytes.len() as u64, package.bytes)
    })?;
    install_bytes(root, package, &bytes)
}

/// Whether this program can find Oracle's libraries in `folder`. Linux finds a library's own
/// dependencies only through the search path set when a program starts; Windows looks beside it.
pub fn reachable(folder: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    std::env::var_os("LD_LIBRARY_PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d == folder))
}

/// Linux: when Oracle's libraries have been downloaded and this program was started without them in
/// its library search path, starts it again in their place with them added. Called first thing in
/// main, before any window or thread. Does nothing elsewhere, or when nothing was downloaded.
pub fn start_with_library_path() {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        const AGAIN: &str = "LINXTERM_ORACLE_LIBRARY_PATH";
        let Some(folder) = installed() else {
            return;
        };
        if reachable(&folder) || std::env::var_os(AGAIN).is_some() {
            return;
        }
        let mut paths = vec![folder];
        let old = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
        if !old.is_empty() {
            paths.extend(std::env::split_paths(&old));
        }
        let Ok(joined) = std::env::join_paths(paths) else {
            return;
        };
        let mut args = std::env::args_os();
        let first = args.next().unwrap_or_default();
        // Only returns if starting again failed; then LinXTerm goes on without Oracle.
        let _ = std::process::Command::new("/proc/self/exe")
            .arg0(first)
            .args(args)
            .env("LD_LIBRARY_PATH", joined)
            .env(AGAIN, "1")
            .env(crate::own_environment::LIBRARY_PATH_BEFORE, old)
            .exec();
    }
}

static STARTED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Loads the client library from `libraries`. The library is loaded once for the whole program.
pub(crate) fn load(libraries: &Path) -> Result<()> {
    let mut started = STARTED.lock().unwrap();
    if started.is_some() {
        return Ok(());
    }
    if !reachable(libraries) {
        return Err("Oracle Instant Client is ready. On Linux, LinXTerm finds Oracle's library only as it starts: close LinXTerm, start it again, and connect.".into());
    }
    oracle::InitParams::new()
        .oracle_client_lib_dir(libraries.as_os_str())
        .and_then(|p| p.default_driver_name(format!("LinXTerm : {}", env!("CARGO_PKG_VERSION"))))
        .and_then(|p| p.init())
        .map_err(|e| {
            let text = e.to_string();
            if cfg!(windows) && text.contains("DPI-1047") {
                format!("Oracle's client library could not be loaded. It needs Microsoft's Visual C++ runtime; LinXTerm's own copy is beside it, so this may be a damaged download: {text}")
            } else if text.contains("libaio") {
                format!("Oracle's client library needs the system's libaio package (libaio1t64 or libaio1): {text}")
            } else {
                format!("Oracle's client library could not be loaded: {text}")
            }
        })?;
    *started = Some(libraries.to_path_buf());
    Ok(())
}
