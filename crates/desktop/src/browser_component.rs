//! Finds the optional browser engine on Windows and tells Qt where it is, before Qt starts. It stays
//! out of the main package because of its size, so nothing here is linked against it: the window
//! loads it at run time and says so when it is missing. Ubuntu uses its system packages instead.
use std::path::{Path, PathBuf};

fn usable(folder: PathBuf) -> Option<PathBuf> {
    folder
        .join("QtWebEngineProcess.exe")
        .is_file()
        .then_some(folder)
}

fn find(program: &Path, qt: &str) -> Option<PathBuf> {
    // The Store wants a browser's engine no more than two versions old, which Qt's is not.
    if linxterm_core::store_app::package().is_some() {
        return None;
    }
    if let Some(chosen) = std::env::var_os("LINXTERM_BROWSER_COMPONENT") {
        return usable(PathBuf::from(chosen));
    }
    let beside = program.parent()?;
    usable(beside.join("browser")).or_else(|| {
        // An installed copy is at <root>/versions/<version>/, and the engine outlives a version.
        usable(
            beside
                .parent()?
                .parent()?
                .join("components")
                .join(format!("browser-{qt}")),
        )
    })
}

/// The engine's folder, if there is one. Must run before anything starts Qt or another thread.
/// Only the search path is set here: Qt reads the C runtime's copy of the environment, which this
/// does not change, so its own settings are made in `enable_browser_engine`.
pub fn prepare(qt: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    let folder = find(&program, qt)?;
    // The engine's helper process needs both this folder's libraries and the main package's.
    let mut path = vec![folder.clone()];
    path.extend(program.parent().map(Path::to_path_buf));
    path.extend(
        std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths),
    );
    if let Ok(joined) = std::env::join_paths(path) {
        std::env::set_var("PATH", joined);
    }
    Some(folder)
}
