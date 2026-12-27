//! LinXTerm as a Windows app package, as the Microsoft Store installs it.
//!
//! Windows then keeps the programs in a folder that carries the version, and removes what the app
//! keeps with the app. Four things differ from the other packages, and all are decided here:
//!
//! - **Its data folder** is the one Windows gives the app. What an app like this makes in the usual
//!   AppData folder is seen by the app alone, and Chrome or OpenSSH, which LinXTerm starts, would
//!   not find a file it names there. A LinXTerm that was there before keeps its folder in use.
//! - **What others are to start**, such as AI apps, OpenSSH and shortcuts, is the name Windows keeps
//!   for the program: the program's own path is another one after each update.
//! - **Starting at sign-in** is Windows' startup entry for the app. It has no arguments of its own,
//!   so a list beside the data names the folders whose reports it polls.
//! - **Updates and removal** are the Store's.
use std::path::{Path, PathBuf};

/// LinXTerm's startup entry, as the package's manifest calls it.
pub const STARTUP_ENTRY: &str = "LinXTermReports";
const FOLDERS: &str = "reports-at-sign-in.json";
const DATA: &str = "LinXTerm";
/// More folders than anyone's workspaces, and an end to a list that is not one.
const MOST_FOLDERS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The package's name and its publisher's: the same through all its versions.
    pub family: String,
    /// The folder Windows gives the app for its files, and deletes with it.
    pub own_data: PathBuf,
    /// Where Windows keeps the names of the app's programs.
    names: PathBuf,
    local: PathBuf,
}

impl Package {
    #[cfg(windows)]
    fn new(family: String, local: PathBuf) -> Self {
        Self {
            own_data: local.join("Packages").join(&family).join("LocalState"),
            names: local.join("Microsoft").join("WindowsApps").join(&family),
            local,
            family,
        }
    }

    /// The folder that holds LinXTerm's data folder: the app's own, unless a LinXTerm from another
    /// package was used before this one and its folder is there. Once the app has its own, it stays.
    fn data_root(&self) -> PathBuf {
        // Qt keeps its cache in a folder of that name for every LinXTerm: that alone is no earlier one.
        let used_before = || {
            std::fs::read_dir(self.local.join(DATA))
                .is_ok_and(|found| found.flatten().any(|entry| entry.file_name() != "cache"))
        };
        if !self.own_data.join(DATA).is_dir() && used_before() {
            self.local.clone()
        } else {
            self.own_data.clone()
        }
    }

    /// The name Windows keeps for one of the package's programs, unless the person turned it off.
    fn name_for(&self, program: &str) -> Option<PathBuf> {
        let name = self.names.join(program);
        // The name is no usual file: what it leads to can only be started.
        std::fs::symlink_metadata(&name).is_ok().then_some(name)
    }
}

/// The package this program runs from: none for every other way of installing LinXTerm.
pub fn package() -> Option<&'static Package> {
    static PACKAGE: std::sync::OnceLock<Option<Package>> = std::sync::OnceLock::new();
    PACKAGE.get_or_init(windows::package).as_ref()
}

/// The folder that holds LinXTerm's data folder, when it runs from the Store's package.
pub fn data_root() -> Option<PathBuf> {
    // Chosen once: a folder that appears while LinXTerm runs does not move it to another.
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| package().map(Package::data_root))
        .clone()
}

/// The name for others to start one of LinXTerm's programs by, such as `LinXTerm.exe`.
pub fn name_for(program: &str) -> Option<PathBuf> {
    package()?.name_for(program)
}

/// LinXTerm's picture for a shortcut, beside the data: the package's own is gone after an update.
pub fn icon() -> Option<std::ffi::OsString> {
    let kept = package()?.own_data.join("linxterm.ico");
    let own = std::env::current_exe().ok()?;
    let copied = std::fs::copy(own.parent()?.join("Assets").join("linxterm.ico"), &kept);
    (copied.is_ok() || kept.is_file()).then(|| kept.into())
}

/// Whether Windows deletes `folder` when the person uninstalls LinXTerm.
pub fn goes_with_app(folder: &Path) -> bool {
    package().is_some_and(|p| folder.starts_with(&p.own_data))
}

fn folders(file: &Path) -> Vec<PathBuf> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .take(MOST_FOLDERS)
        .collect()
}

fn list(file: &Path, folder: &Path, on: bool) -> Result<Vec<PathBuf>, String> {
    let mut listed = folders(file);
    listed.retain(|f| f != folder);
    if on {
        listed.push(folder.to_path_buf());
    }
    let text = serde_json::to_vec_pretty(&listed).map_err(|e| e.to_string())?;
    if let Some(place) = file.parent() {
        std::fs::create_dir_all(place).map_err(|e| e.to_string())?;
    }
    let part = file.with_extension("part");
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, file))
        .map_err(|e| format!("LinXTerm could not write its list for signing in: {e}"))?;
    Ok(listed)
}

/// The data folders whose reports LinXTerm polls from sign-in on.
pub fn folders_at_sign_in() -> Vec<PathBuf> {
    package()
        .map(|p| folders(&p.own_data.join(FOLDERS)))
        .unwrap_or_default()
}

/// Starts the reports of `folder` at each sign-in, or no longer.
pub fn set_at_sign_in(package: &Package, folder: &Path, on: bool) -> Result<(), String> {
    let listed = list(&package.own_data.join(FOLDERS), folder, on)?;
    windows::startup_entry(!listed.is_empty())
}

/// Whether the reports of `folder` start at sign-in.
pub fn at_sign_in(package: &Package, folder: &Path) -> bool {
    folders(&package.own_data.join(FOLDERS))
        .iter()
        .any(|f| f == folder)
        && windows::startup_on()
}

#[cfg(not(windows))]
mod windows {
    pub fn package() -> Option<super::Package> {
        None
    }
    pub fn startup_entry(_: bool) -> Result<(), String> {
        Err("Startup entries are Windows'.".into())
    }
    pub fn startup_on() -> bool {
        false
    }
}

#[cfg(windows)]
mod windows {
    use super::Package;
    use ::windows::core::HSTRING;
    use ::windows::ApplicationModel::{StartupTask, StartupTaskState};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Storage::Packaging::Appx::{
        GetCurrentPackageFamilyName, GetCurrentPackagePath,
    };
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};

    fn told(call: unsafe extern "system" fn(*mut u32, *mut u16) -> u32) -> Option<String> {
        let mut text = [0u16; 1024];
        let mut length = text.len() as u32;
        // SAFETY: the length is the buffer's own, and the call writes no further.
        let code = unsafe { call(&mut length, text.as_mut_ptr()) };
        let text = text.get(..(length as usize).checked_sub(1)?)?;
        (code == 0).then(|| String::from_utf16_lossy(text))
    }

    pub fn package() -> Option<Package> {
        let family = told(GetCurrentPackageFamilyName)?;
        // A program started by another packaged app can carry that app's name.
        let place = std::fs::canonicalize(told(GetCurrentPackagePath)?).ok()?;
        let own = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
        own.starts_with(place).then_some(())?;
        Some(Package::new(family, local_app_data()?))
    }

    /// Asked of Windows, not of the environment: the names and the app's folder are where Windows
    /// put them, whatever the program that starts LinXTerm says.
    fn local_app_data() -> Option<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        let mut text = std::ptr::null_mut();
        // SAFETY: Windows gives a text that ends with a zero, which is read and then given back.
        unsafe {
            let code =
                SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, std::ptr::null_mut(), &mut text);
            let folder = (code == 0 && !text.is_null()).then(|| {
                let length = (0..).take_while(|&i| *text.add(i) != 0).count();
                std::ffi::OsString::from_wide(std::slice::from_raw_parts(text, length)).into()
            });
            CoTaskMemFree(text.cast());
            folder
        }
    }

    /// Asks Windows on a thread of its own: the window's thread may not wait for such an answer.
    fn ask<T: Send + 'static>(
        what: impl FnOnce(StartupTask) -> ::windows::core::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let answer = StartupTask::GetAsync(&HSTRING::from(super::STARTUP_ENTRY))
                .and_then(|task| task.join())
                .and_then(what);
            let _ = sender.send(answer);
        });
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "Windows did not answer about starting at sign-in.".to_string())?
            .map_err(|e| format!("Windows refused LinXTerm's start at sign-in: {e}"))
    }

    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    fn on(state: StartupTaskState) -> bool {
        state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
    }

    pub fn startup_entry(wanted: bool) -> Result<(), String> {
        if let Ok(mut last) = LAST.lock() {
            *last = None;
        }
        if !wanted {
            return ask(|task| task.Disable());
        }
        let state = ask(|task| task.RequestEnableAsync()?.join())?;
        if on(state) {
            return Ok(());
        }
        Err(if state == StartupTaskState::DisabledByUser {
            "Windows has LinXTerm's start at sign-in turned off. Turn it on in Windows' Settings, Apps, Startup."
        } else {
            "This computer's rules do not let LinXTerm start at sign-in."
        }
        .into())
    }

    /// The window asks again and again while its list is open: Windows' answer serves for a while.
    pub fn startup_on() -> bool {
        let Ok(mut last) = LAST.lock() else {
            return false;
        };
        if let Some((_, answer)) = last.filter(|(at, _)| at.elapsed() < Duration::from_secs(5)) {
            return answer;
        }
        let answer = ask(|task| task.State()).is_ok_and(on);
        *last = Some((Instant::now(), answer));
        answer
    }
}
