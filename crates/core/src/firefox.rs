//! The installed Firefox in a LinXTerm tab: its profile and how it is started. What it has
//! in common with Chrome in a tab, its windows, downloads and life, is in `chrome`.
//!
//! Firefox has no line like Chrome's: it is worked from outside only over a network port that any program on
//! this computer could use, so LinXTerm does not open one, and agents cannot work a Firefox tab.
use crate::outside_browser::{Here, Kind};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Where the profiles are kept, and where their downloads arrive. The snap that Ubuntu installs may write
/// only in its own folder, where each LinXTerm data folder gets a place of its own.
pub fn roots(data_dir: &Path, here: &Here) -> (PathBuf, PathBuf) {
    let own = crate::outside_browser::own_profile(Kind::Firefox, data_dir, here);
    if own.starts_with(data_dir) {
        return (data_dir.join("firefox"), data_dir.join("firefox-work"));
    }
    let mark = data_dir
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |mark, byte| {
            (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let root = own.with_file_name(format!("linxterm-tabs-{mark:016x}"));
    (root.join("firefox"), root.join("firefox-work"))
}

/// What LinXTerm sets in its own profile each time Firefox starts. Everything else is the person's choice,
/// also what Firefox asks about its terms and what it may send to Mozilla.
fn preferences(held: &Path, scale: Option<f64>) -> String {
    let mut set: Vec<(&str, Value)> = vec![
        ("browser.shell.checkDefaultBrowser", json!(false)),
        ("browser.aboutwelcome.enabled", json!(false)),
        // Closing its tab in LinXTerm has asked already.
        ("browser.tabs.warnOnClose", json!(false)),
        ("browser.sessionstore.resume_from_crash", json!(false)),
        ("browser.download.folderList", json!(2)),
        ("browser.download.dir", json!(held.to_string_lossy())),
        ("browser.download.useDownloadDir", json!(true)),
        ("browser.download.alwaysOpenPanel", json!(false)),
        (
            "browser.download.always_ask_before_handling_new_types",
            json!(false),
        ),
    ];
    if let Some(scale) = scale {
        // Firefox reads this one as words.
        set.push(("layout.css.devPixelsPerPx", json!(format!("{scale}"))));
        // On Linux, its own window for files, on the screen it is on. The desktop's would open outside its tab.
        set.push(("widget.use-xdg-desktop-portal.file-picker", json!(0)));
    }
    set.iter()
        .map(|(name, value)| format!("user_pref(\"{name}\", {value});\n"))
        .collect()
}

/// What a person answered Firefox about its terms and what it may send to Mozilla. Firefox asks this in each new
/// profile, so a tab that keeps nothing would ask every time. Its own profiles share these answers in the same way.
const ANSWERS: [&str; 8] = [
    "termsofuse.acceptedVersion",
    "termsofuse.acceptedDate",
    "termsofuse.firstAcceptedDate",
    "datareporting.policy.dataSubmissionPolicyAcceptedVersion",
    "datareporting.policy.dataSubmissionPolicyNotifiedTime",
    "datareporting.healthreport.uploadEnabled",
    "datareporting.usage.uploadEnabled",
    "app.shield.optoutstudies.enabled",
];
const ANSWERS_FILE: &str = "answers.js";

/// The answers a file of settings holds, or nothing unless the terms were accepted in it.
fn answered(file: &Path) -> Option<String> {
    let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() < 4 << 20);
    let text = std::fs::read_to_string(file).ok().filter(|_| small)?;
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            line.strip_prefix("user_pref(\"")
                .and_then(|rest| rest.split_once("\", "))
                .is_some_and(|(name, value)| {
                    let value = value.strip_suffix(");").unwrap_or("");
                    ANSWERS.contains(&name) && serde_json::from_str::<Value>(value).is_ok()
                })
        })
        .collect();
    kept.iter()
        .any(|line| line.contains(ANSWERS[0]))
        .then(|| kept.join("\n") + "\n")
}

/// Keeps the answers given in a profile that is about to go, beside the profiles.
pub fn keep_answers(profile: &Path) {
    if let (Some(root), Some(answers)) = (profile.parent(), answered(&profile.join("prefs.js"))) {
        let _ = std::fs::write(root.join(ANSWERS_FILE), answers);
    }
}

/// The answers for a new profile beside those there are: the newest a person gave in any of them.
pub fn answers(profile: &Path) -> String {
    let Some(root) = profile.parent() else {
        return String::new();
    };
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .map(|path| match path.is_dir() {
            true => path.join("prefs.js"),
            false => path,
        })
        .filter(|path| path.ends_with("prefs.js") || path.ends_with(ANSWERS_FILE))
        .filter_map(|path| {
            let when = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
            Some((when, answered(&path)?))
        })
        .max_by_key(|(when, _)| *when)
        .map(|(_, answers)| answers)
        .unwrap_or_default()
}

/// Makes the profile ready: downloads go to `held`, where LinXTerm waits for them. `proxy` are the settings
/// of `outside_browser::proxy_setup`. `scale` is for a screen that knows nothing of the desktop's. `first` are
/// settings for a profile that Firefox has not used yet; from then on they are the person's to change.
pub fn prepare_profile(
    profile: &Path,
    held: &Path,
    proxy: Option<&str>,
    scale: Option<f64>,
    first: &str,
) -> Result<(), String> {
    for folder in [profile, held] {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("Cannot make Firefox's profile for LinXTerm: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
        }
    }
    let mut text = preferences(held, scale);
    if !profile.join("prefs.js").exists() {
        text += first;
    }
    match proxy {
        Some(proxy) => text += proxy,
        // One it had before would stay in the profile otherwise. 5: as the computer has it.
        None => text += "user_pref(\"network.proxy.type\", 5);\n",
    }
    let file = profile.join("user.js");
    let staged = profile.join("user.js.linxterm");
    std::fs::write(&staged, text)
        .and_then(|()| std::fs::rename(&staged, &file))
        .map_err(|e| format!("Cannot set Firefox's download folder: {e}"))
}

/// What Firefox is started with. A Firefox already running on the profile opens the window itself.
pub fn arguments(profile: &Path, address: &str) -> Result<Vec<String>, String> {
    let checked = crate::browser::parse_address(address)?;
    let mut made = Vec::new();
    if cfg!(windows) {
        // On Windows a first program starts Firefox itself. It then stays as long as Firefox does, and Firefox
        // ends when it is ended.
        made.push("--wait-for-browser".into());
    }
    made.extend([
        "-profile".into(),
        profile.to_string_lossy().into_owned(),
        "-new-window".into(),
        // Starts with http or https, so it is never read as an option.
        checked.url,
    ]);
    Ok(made)
}

/// The Firefox that the program LinXTerm started has started in turn, once it has.
#[cfg(windows)]
pub fn started_by(launcher: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    // SAFETY: the snapshot is closed again, and the entry says its own size as Windows asks.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more && found.is_none() {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if entry.th32ParentProcessID == launcher && name.eq_ignore_ascii_case("firefox.exe") {
                found = Some(entry.th32ProcessID);
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}
