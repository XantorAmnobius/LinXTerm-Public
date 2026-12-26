//! What a Mac app needs that a program started from a terminal does not. Finder starts an app with a
//! short search path, no language and `/` as its folder, and an app keeps its programs in
//! `Contents/MacOS` and its other files in `Contents/Resources`.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// LinXTerm's identifier on a Mac, as in the app's `Info.plist`.
pub const IDENTIFIER: &str = "io.github.xantoramnobius.linxterm";

/// Folders Homebrew, MacPorts and XQuartz put their programs in, after those of the system.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MORE_PROGRAMS: [&str; 6] = [
    "/usr/local/bin",
    "/opt/homebrew/bin",
    "/opt/homebrew/sbin",
    "/opt/local/bin",
    "/opt/local/sbin",
    "/opt/X11/bin",
];

/// The folder of an app's files that are not programs, for a program in `Contents/MacOS`.
pub fn resources(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    let contents = folder.parent()?;
    (folder.file_name()? == "MacOS" && contents.file_name()? == "Contents")
        .then(|| contents.join("Resources"))
}

/// A file that came with this LinXTerm: beside its program, or among a Mac app's resources.
pub fn own_file(name: &str) -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let beside = program.parent()?.join(name);
    Some(beside)
        .filter(|p| p.is_file())
        .or_else(|| Some(resources(&program)?.join(name)).filter(|p| p.is_file()))
}

/// Why nothing that stays may point at this program: macOS runs a downloaded app that was not moved
/// from a folder that is gone afterwards, and a disk image is taken out.
pub fn passing_place(program: &Path) -> Option<&'static str> {
    let place = program.to_string_lossy();
    (cfg!(target_os = "macos")
        && (place.contains("/AppTranslocation/") || place.starts_with("/Volumes/")))
    .then_some("LinXTerm runs from a place that will not last. Move LinXTerm to the Applications folder, open it from there and try again.")
}

/// `current` with those of the other folders that exist and are not in it yet.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn search_path(current: Option<&OsStr>, exists: impl Fn(&Path) -> bool) -> Option<OsString> {
    let current = current
        .filter(|p| !p.is_empty())
        .unwrap_or(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin"));
    let mut folders: Vec<PathBuf> = std::env::split_paths(current).collect();
    for more in MORE_PROGRAMS.map(PathBuf::from) {
        if !folders.contains(&more) && exists(&more) {
            folders.push(more);
        }
    }
    std::env::join_paths(folders).ok()
}

/// The language for programs, such as `en_ZA.UTF-8`, from the system's own name for the person's
/// (`en_ZA`, `zh-Hans_CN` or `de_DE@currency=EUR`). `known` holds the languages this system has.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn language(system: &str, known: &[String]) -> String {
    let name = system.split('@').next().unwrap_or("");
    let mut parts = name.split(['_', '-']);
    let language = parts.next().unwrap_or("").to_ascii_lowercase();
    let region = parts
        .next_back()
        .filter(|r| r.len() == 2)
        .unwrap_or("")
        .to_ascii_uppercase();
    let has = |wanted: &str| known.iter().find(|k| *k == wanted).cloned();
    has(&format!("{language}_{region}.UTF-8"))
        .or_else(|| {
            has(&format!(
                "{language}_{}.UTF-8",
                language.to_ascii_uppercase()
            ))
        })
        .or_else(|| {
            let start = format!("{language}_");
            let mut same: Vec<_> = known
                .iter()
                .filter(|k| language.len() >= 2 && k.starts_with(&start) && k.ends_with(".UTF-8"))
                .collect();
            same.sort();
            same.first().map(|k| k.to_string())
        })
        .unwrap_or_else(|| "en_US.UTF-8".into())
}

/// Makes up for how Finder starts an app. Called first, before any other thread.
pub fn prepare() {
    #[cfg(target_os = "macos")]
    {
        if let Some(path) = search_path(std::env::var_os("PATH").as_deref(), Path::is_dir) {
            std::env::set_var("PATH", path);
        }
        let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        if !["LANG", "LC_ALL", "LC_CTYPE"].into_iter().any(set) {
            let known: Vec<String> = std::fs::read_dir("/usr/share/locale")
                .map(|folder| {
                    folder
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            std::env::set_var("LANG", language(&system_language(), &known));
        }
        if std::env::current_dir().is_ok_and(|p| p == Path::new("/")) {
            if let Some(home) = std::env::var_os("HOME") {
                let _ = std::env::set_current_dir(home);
            }
        }
    }
}

/// The person's language and region, as macOS names them.
#[cfg(target_os = "macos")]
fn system_language() -> String {
    use std::ffi::{c_char, c_void, CStr};
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyCurrent() -> *const c_void;
        fn CFLocaleGetIdentifier(locale: *const c_void) -> *const c_void;
        fn CFStringGetCString(
            text: *const c_void,
            buffer: *mut c_char,
            size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    let mut buffer = [0 as c_char; 128];
    // SAFETY: the locale is let go of once, after its name, which it owns, was copied out; the
    // buffer is this function's own, with its true size, and ends in a zero when the copy succeeds.
    unsafe {
        let locale = CFLocaleCopyCurrent();
        if locale.is_null() {
            return String::new();
        }
        let name = CFLocaleGetIdentifier(locale);
        let copied = !name.is_null()
            && CFStringGetCString(name, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
        CFRelease(locale);
        if copied {
            CStr::from_ptr(buffer.as_ptr())
                .to_string_lossy()
                .into_owned()
        } else {
            String::new()
        }
    }
}
