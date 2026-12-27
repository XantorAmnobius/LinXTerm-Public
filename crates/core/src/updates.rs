//! Updating LinXTerm. Where updates are
//! published and the keys that sign them are built in ([`ADDRESS`] and [`KEYS`]), and Configuration ›
//! Updates can name others, for a copy that someone else publishes. While neither gives both an address
//! and a key, LinXTerm has nothing to check.
//!
//! - **Nothing connects until asked.** Checking happens on Help › Check for updates, or at start
//!   only if the person turns that on.
//! - **The manifest is signed.** It is JSON at the address, with a detached Ed25519 signature at
//!   the same address with `.sig` added (base64). LinXTerm checks the signature against the key in
//!   its settings before reading anything in it.
//! - **Each package is checked.** The manifest names each platform's package with its size and
//!   SHA-256; a download is kept only when both match.
//! - **Installing is the person's.** A downloaded package is opened with this computer's own
//!   installer, and only when the person chooses Install. LinXTerm's side-by-side versions keep the
//!   current one until the new one is installed.
//!
//! The built-in tools that LinXTerm downloads on request (Oracle's client, BusyBox) are pinned per
//! release, so they update with LinXTerm.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const MOST_MANIFEST: usize = 1 << 20;
const MOST_SIGNATURE: usize = 4096;
const MOST_PACKAGE: u64 = 2 << 30;
pub const FORMAT: u32 = 1;

/// Where the LinXTerm project publishes its update manifest. Empty until its first public release.
pub const ADDRESS: &str = "";
/// The public halves of the keys that may sign it, in base64. More than one, so that a new key can be
/// built in some releases before the old one stops being used.
pub const KEYS: &[&str] = &[];
/// What a downloaded package, or part of one, ends in; anything else in the updates folder is left alone.
const PACKAGES: [&str; 6] = [".exe", ".msi", ".dmg", ".deb", ".appimage", ".part"];

/// The settings Configuration › Updates keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// The manifest's https address; empty for the project's own.
    pub address: String,
    /// The Ed25519 public key that signs it: 32 bytes in base64 or hex; empty for the project's own.
    pub key: String,
    /// Check when LinXTerm starts; otherwise only when asked.
    pub check_at_start: bool,
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        let address = self.address.trim();
        if !address.is_empty()
            && (crate::web_fetch::fetchable(address).is_err()
                || address.len() > 2048
                || address.chars().any(|c| c.is_control() || c == ' '))
        {
            return Err("Give the update manifest's https address.".into());
        }
        if !self.key.trim().is_empty() {
            public_key(&self.key)?;
        }
        if self.check_at_start && !self.ready() {
            return Err(
                "Checking at start needs the manifest's address and its public key.".into(),
            );
        }
        Ok(())
    }
    pub fn ready(&self) -> bool {
        self.source().is_some()
    }
    /// The manifest's address and the keys that may sign it: this person's, or else the built-in ones.
    pub fn source(&self) -> Option<(String, Vec<String>)> {
        self.source_or(ADDRESS, KEYS)
    }
    fn source_or(&self, address: &str, keys: &[&str]) -> Option<(String, Vec<String>)> {
        let (own, key) = (self.address.trim(), self.key.trim());
        let address = if own.is_empty() { address } else { own };
        let keys: Vec<String> = if key.is_empty() {
            keys.iter().map(|k| k.to_string()).collect()
        } else {
            vec![key.to_string()]
        };
        (!address.is_empty() && !keys.is_empty()).then(|| (address.to_string(), keys))
    }
}

/// Whether this build knows where the project publishes its updates.
pub fn built_in() -> bool {
    !ADDRESS.is_empty() && !KEYS.is_empty()
}

/// The 32 bytes of an Ed25519 public key written in base64 or hex.
pub fn public_key(text: &str) -> Result<[u8; 32], String> {
    let text = text.trim();
    let bytes = if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        (0..32)
            .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string()))
            .collect::<Result<Vec<u8>, String>>()?
    } else {
        crate::vpn::globalprotect::decode_base64(text)
            .ok_or_else(|| "The update key is not base64 or hex.".to_string())?
    };
    bytes
        .try_into()
        .map_err(|_| "The update key is not an Ed25519 public key (32 bytes).".to_string())
}

/// One platform's package in a manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    /// One of [`PLATFORMS`].
    pub platform: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub product: String,
    /// Such as `1.0.0`, or `1.1.0-candidate2` for one made to be tried.
    pub version: String,
    #[serde(default)]
    pub released: String,
    #[serde(default)]
    pub notes: String,
    pub packages: Vec<Package>,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Offer {
    pub current: String,
    pub version: String,
    pub newer: bool,
    pub released: String,
    pub notes: String,
    /// This computer's package, if the manifest has one.
    pub package: Option<Package>,
}

pub const PLATFORMS: [&str; 5] = [
    "windows-x86_64",
    "macos-aarch64",
    "linux-x86_64-deb",
    // The .deb that carries its own Qt, for Ubuntu 24.04: it takes the place of the other one.
    "linux-x86_64-deb-own-qt",
    "linux-x86_64-appimage",
];

/// The platform this build installs.
pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        "macos-aarch64"
    } else if std::env::var_os("APPIMAGE").is_some() {
        "linux-x86_64-appimage"
    } else if std::env::current_exe().is_ok_and(|exe| exe.with_file_name("QT-VERSION").is_file()) {
        "linux-x86_64-deb-own-qt"
    } else {
        "linux-x86_64-deb"
    }
}

/// LinXTerm's update source for Ubuntu.
const UBUNTU_SOURCE: &str =
    "https://github.com/XantorAmnobius/LinXTerm-Public/releases/download/ubuntu";

/// Whether Ubuntu's own updates bring LinXTerm's: `on`, `off` when the source is there but switched off,
/// as upgrading Ubuntu does to every source but its own, and `none`. Only for the installed .deb.
pub fn from_ubuntu() -> Option<&'static str> {
    let installed = cfg!(target_os = "linux")
        && std::env::var_os("APPIMAGE").is_none()
        && std::env::current_exe().is_ok_and(|exe| exe.starts_with("/opt/linxterm"));
    installed.then(|| ubuntu_source(Path::new("/etc/apt/sources.list.d")))
}

fn ubuntu_source(folder: &Path) -> &'static str {
    let mut found = "none";
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(kind, "sources" | "list") || entry.metadata().is_ok_and(|m| m.len() > 1 << 20)
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // A .list has one source on each line. A .sources file has a paragraph for each, with a
        // switch of its own; Ubuntu's upgrade puts a # before the line in the one and
        // `Enabled: no` in the other.
        let on = if kind == "list" {
            text.lines()
                .filter(|line| line.contains(UBUNTU_SOURCE))
                .map(|line| line.trim_start().starts_with("deb"))
                .reduce(|a, b| a || b)
        } else {
            let mut each = Vec::new();
            let (mut named, mut switched_off) = (false, false);
            for line in text.lines().chain([""]) {
                let line = line.to_ascii_lowercase();
                if line.trim().is_empty() {
                    if named {
                        each.push(!switched_off);
                    }
                    (named, switched_off) = (false, false);
                } else if !line.starts_with('#') {
                    named |= line.contains(&UBUNTU_SOURCE.to_ascii_lowercase());
                    switched_off |= line
                        .strip_prefix("enabled:")
                        .is_some_and(|v| matches!(v.trim(), "no" | "false" | "off" | "0"));
                }
            }
            each.into_iter().reduce(|a, b| a || b)
        };
        match on {
            Some(true) => return "on",
            Some(false) => found = "off",
            None => {}
        }
    }
    found
}

/// `1.1.0-candidate2` as numbers to compare: (1, 1, 0, 2). A plain release, such as `1.0.0`, comes
/// after every version made to be tried before it.
pub fn version_order(version: &str) -> Option<(u64, u64, u64, u64)> {
    let version = version.trim();
    let (release, candidate) = match version.split_once("-candidate") {
        Some((release, candidate)) => (release, candidate.parse().ok()?),
        None => (version, u64::MAX),
    };
    let mut parts = release.split('.').map(|p| p.parse::<u64>().ok());
    let numbers = (parts.next()??, parts.next()??, parts.next()??, candidate);
    parts.next().is_none().then_some(numbers)
}

/// Checks a manifest signed with any one of the keys.
pub fn verify_any(
    manifest: &[u8],
    signature_text: &[u8],
    keys: &[String],
) -> Result<Manifest, String> {
    let mut refused = Err("There is no key to check updates with.".to_string());
    for key in keys {
        refused = verify(manifest, signature_text, key);
        if refused.is_ok() {
            break;
        }
    }
    refused
}

/// Checks a manifest's bytes against its signature and the key, then reads it.
pub fn verify(manifest: &[u8], signature_text: &[u8], key: &str) -> Result<Manifest, String> {
    let key = public_key(key)?;
    let signature =
        crate::vpn::globalprotect::decode_base64(String::from_utf8_lossy(signature_text).trim())
            .ok_or_else(|| "The manifest's signature is not base64.".to_string())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(manifest, &signature)
        .map_err(|_| "The update manifest's signature is not from the key LinXTerm expects, so it was not used.".to_string())?;
    let manifest: Manifest = serde_json::from_slice(manifest)
        .map_err(|e| format!("The update manifest cannot be read: {e}"))?;
    if manifest.format != FORMAT || manifest.product != "linxterm" {
        return Err("The update manifest is not one this LinXTerm reads.".into());
    }
    version_order(&manifest.version)
        .ok_or("The update manifest names no version LinXTerm reads.")?;
    for package in &manifest.packages {
        if crate::web_fetch::fetchable(&package.url).is_err()
            || package.sha256.len() != 64
            || !package.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || package.bytes == 0
            || package.bytes > MOST_PACKAGE
        {
            return Err(format!(
                "The update manifest's {} package is not described as LinXTerm needs.",
                package.platform
            ));
        }
    }
    Ok(manifest)
}

/// What the manifest offers this computer, compared with `current` (none for a development build,
/// which is offered any version).
pub fn offer(manifest: &Manifest, current: Option<&str>) -> Offer {
    let newer = match current {
        Some(here) => match (version_order(here), version_order(&manifest.version)) {
            (Some(here), Some(there)) => there > here,
            // A version this cannot read is offered nothing: it might be an older one.
            _ => false,
        },
        None => true,
    };
    Offer {
        current: current.unwrap_or("development build").to_string(),
        version: manifest.version.clone(),
        newer,
        released: manifest.released.clone(),
        notes: manifest.notes.chars().take(4000).collect(),
        package: manifest
            .packages
            .iter()
            .find(|p| p.platform == platform())
            .cloned(),
    }
}

/// Fetches and checks the manifest; connects only when called.
pub fn check(settings: &Settings, current: Option<&str>) -> Result<Offer, String> {
    settings.validate()?;
    let (address, keys) = settings.source().ok_or(
        "Set the update manifest's address and its public key in Configuration › Updates first.",
    )?;
    let manifest = crate::web_fetch::get(&address, MOST_MANIFEST)?;
    let signature = crate::web_fetch::get(&format!("{address}.sig"), MOST_SIGNATURE)?;
    Ok(offer(&verify_any(&manifest, &signature, &keys)?, current))
}

fn updates_folder() -> Result<PathBuf, String> {
    let store = crate::default_store_path()?;
    Ok(store
        .parent()
        .ok_or("LinXTerm's data folder cannot be found.")?
        .join("updates"))
}

/// The name a package is kept under: the last part of its address, without anything a path could use.
fn file_name(url: &str) -> String {
    let name: String = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c))
        .collect();
    if name.is_empty() || name.starts_with('.') {
        "linxterm-update".to_string()
    } else {
        name
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn expect(package: &Package, bytes: u64, sha256: &str) -> Result<(), String> {
    if bytes != package.bytes {
        return Err(format!(
            "The download has {bytes} bytes, not the {} the manifest names, so it was not kept.",
            package.bytes
        ));
    }
    if !sha256.eq_ignore_ascii_case(&package.sha256) {
        return Err(
            "The download's SHA-256 is not the one the signed manifest names, so it was not kept."
                .into(),
        );
    }
    Ok(())
}

/// Downloads an offered package into LinXTerm's updates folder, kept only when its size and
/// SHA-256 are the manifest's. `progress` is told the bytes received, and stops it with an error.
/// The packages of earlier updates there are removed.
pub fn download(
    package: &Package,
    progress: &mut dyn FnMut(u64, u64) -> Result<(), String>,
) -> Result<PathBuf, String> {
    download_to(&updates_folder()?, package, progress)
}

fn download_to(
    folder: &Path,
    package: &Package,
    progress: &mut dyn FnMut(u64, u64) -> Result<(), String>,
) -> Result<PathBuf, String> {
    use std::io::Write;
    std::fs::create_dir_all(folder).map_err(|e| format!("The updates folder: {e}"))?;
    let name = file_name(&package.url);
    let (path, staging) = (folder.join(&name), folder.join(format!(".{name}.part")));
    // Written as it arrives: a package is some hundred megabytes, which need not be held in memory.
    let whole = (|| {
        let mut file = std::fs::File::create(&staging).map_err(|e| e.to_string())?;
        let (mut hash, mut received) = (Sha256::new(), 0u64);
        crate::web_fetch::get_into(&package.url, package.bytes as usize + 1, &mut |part, _| {
            file.write_all(part)
                .map_err(|e| format!("The updates folder: {e}"))?;
            hash.update(part);
            received += part.len() as u64;
            progress(received, package.bytes)
        })?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        expect(package, received, &hex(&hash.finalize()))?;
        // An AppImage is a program in itself, so it must be allowed to run.
        #[cfg(unix)]
        if name.to_ascii_lowercase().ends_with(".appimage") {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staging, &path).map_err(|e| e.to_string())
    })();
    if let Err(error) = whole {
        let _ = std::fs::remove_file(&staging);
        return Err(error);
    }
    for old in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let other = old.file_name().to_string_lossy().to_ascii_lowercase();
        if old.path() != path && PACKAGES.iter().any(|kind| other.ends_with(kind)) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(path)
}

/// A file's size and SHA-256.
pub fn measure(path: &Path) -> Result<(u64, String), String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let (mut hash, mut bytes, mut buffer) = (Sha256::new(), 0, vec![0; 1 << 16]);
    loop {
        match file.read(&mut buffer).map_err(|e| e.to_string())? {
            0 => return Ok((bytes, hex(&hash.finalize()))),
            read => {
                hash.update(&buffer[..read]);
                bytes += read as u64;
            }
        }
    }
}

/// Checks a kept package once more, right before it is opened: it may have lain there for a while.
pub fn still_whole(path: &Path, package: &Package) -> Result<(), String> {
    let (bytes, sha256) =
        measure(path).map_err(|e| format!("The downloaded update cannot be read: {e}"))?;
    expect(package, bytes, &sha256).map_err(|_| {
        "The downloaded update has changed since it was checked. Download it again.".into()
    })
}

/// The program and arguments that open a downloaded package with this computer's own installer.
pub fn installer(path: &Path) -> Result<(String, Vec<String>), String> {
    let shown = path.to_string_lossy().into_owned();
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match (cfg!(windows), extension.as_str()) {
        (true, "msi") => Ok(("msiexec.exe".into(), vec!["/i".into(), shown])),
        (true, "exe") => Ok((shown, Vec::new())),
        (false, "dmg") if cfg!(target_os = "macos") => Ok(("open".into(), vec![shown])),
        (false, "deb") if !cfg!(target_os = "macos") => Ok(("xdg-open".into(), vec![shown])),
        // Nothing installs an AppImage: its folder opens, and the person puts it where the old one is.
        (false, "appimage") if !cfg!(target_os = "macos") => Ok((
            "xdg-open".into(),
            vec![path.parent().unwrap_or(path).to_string_lossy().into_owned()],
        )),
        _ => Err(format!(
            "{} is not a package this computer installs.",
            path.display()
        )),
    }
}
