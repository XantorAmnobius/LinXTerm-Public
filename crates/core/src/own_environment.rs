//! What LinXTerm sets in its own environment for Qt, the browser engine and Oracle's library, and
//! takes back out for the programs a person starts from it. Every program gets a copy of the
//! environment of the one that starts it: a Qt program started in one of LinXTerm's terminals looked
//! for its browser engine in LinXTerm's folder, found one of another version, and could not run.
use std::ffi::OsString;
use std::sync::OnceLock;

/// How LinXTerm started again to find Oracle's library: what the search path was before.
pub const LIBRARY_PATH_BEFORE: &str = "LINXTERM_LIBRARY_PATH_BEFORE";
const LIBRARY_PATH: &str = "LD_LIBRARY_PATH";
/// Every name LinXTerm sets for itself. The folder of its data and its workspace are not among them:
/// LinXTerm's own programs, started in a terminal, belong to the workspace of that terminal.
const NAMES: [&str; 8] = [
    "QML_IMPORT_PATH",
    "QTWEBENGINEPROCESS_PATH",
    "QTWEBENGINE_CHROMIUM_FLAGS",
    "QTWEBENGINE_LOCALES_PATH",
    "QTWEBENGINE_RESOURCES_PATH",
    "QT_D3DCREATE_MULTITHREADED",
    "QT_D3D_NO_VBLANK_THREAD",
    "QT_QUICK_CONTROLS_STYLE",
];

type Value = (&'static str, Option<OsString>);
static BEFORE: OnceLock<Vec<Value>> = OnceLock::new();

/// Notes what the person's own environment has, first of all in `main`.
pub fn remember() {
    let _ = BEFORE.set(read(|name| std::env::var_os(name)));
}

fn read(get: impl Fn(&str) -> Option<OsString>) -> Vec<Value> {
    let mut all: Vec<Value> = NAMES.iter().map(|name| (*name, get(name))).collect();
    // Empty when there was none.
    if let Some(before) = get(LIBRARY_PATH_BEFORE) {
        all.push((LIBRARY_PATH, Some(before).filter(|b| !b.is_empty())));
        all.push((LIBRARY_PATH_BEFORE, None));
    }
    all
}

/// Each name with what another program should have for it; `None` is nothing at all. Empty in a
/// program that never called [`remember`], as it set nothing.
pub fn for_others() -> &'static [Value] {
    BEFORE.get().map(Vec::as_slice).unwrap_or_default()
}

/// Gives a program the person starts from LinXTerm their own environment.
pub fn give_back(command: &mut std::process::Command) {
    for (name, value) in for_others() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}
