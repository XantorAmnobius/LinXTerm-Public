//! Folders on this computer, listed for LinXTerm's own file picker, which the window draws in its
//! own style instead of the system's dialog. Reading only: nothing here changes a file.
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    /// Files only.
    pub size: Option<u64>,
    /// Seconds since 1970.
    pub modified: Option<u64>,
    /// A dot file, or a file Windows marks hidden.
    pub hidden: bool,
}

#[derive(Serialize, Debug, Clone)]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<Entry>,
    pub truncated: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: String,
}

pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }))
}

/// A path as people write it: Windows's long-path prefix taken off what canonicalizing adds.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

fn hidden(name: &str, metadata: Option<&std::fs::Metadata>) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.is_some_and(|m| m.file_attributes() & 0x2 != 0) {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = metadata;
    name.starts_with('.')
}

/// The folder's items, folders first, each group by name regardless of case. An empty path is the
/// home folder.
pub fn list(path: &Path) -> Result<Listing, String> {
    let wanted = if path.as_os_str().is_empty() {
        home()
    } else {
        path.to_path_buf()
    };
    let shown = std::fs::canonicalize(&wanted).map(plain).unwrap_or(wanted);
    let read = std::fs::read_dir(&shown)
        .map_err(|error| format!("{} cannot be opened: {error}", shown.display()))?;
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in read.flatten() {
        if entries.len() >= crate::listing::most() {
            truncated = true;
            break;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        // A link to a folder opens as that folder.
        let metadata = std::fs::metadata(item.path())
            .ok()
            .or_else(|| item.metadata().ok());
        let folder = metadata.as_ref().is_some_and(|m| m.is_dir());
        entries.push(Entry {
            hidden: hidden(&name, metadata.as_ref()),
            size: metadata.as_ref().filter(|m| m.is_file()).map(|m| m.len()),
            modified: metadata
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|age| age.as_secs()),
            folder,
            name,
        });
    }
    entries.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(Listing {
        parent: shown.parent().map(|p| p.to_string_lossy().into_owned()),
        path: shown.to_string_lossy().into_owned(),
        entries,
        truncated,
    })
}

/// Where a picker starts from: the home folder and its usual folders, then the drives on Windows
/// or the root of the file system elsewhere.
pub fn places() -> Vec<Place> {
    let home = home();
    let mut places = vec![Place {
        name: "Home".into(),
        path: home.to_string_lossy().into_owned(),
    }];
    for name in ["Desktop", "Documents", "Downloads"] {
        let path = home.join(name);
        if path.is_dir() {
            places.push(Place {
                name: name.into(),
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
    #[cfg(windows)]
    {
        let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        for index in 0..26u8 {
            if mask & (1 << index) != 0 {
                let letter = (b'A' + index) as char;
                places.push(Place {
                    name: format!("{letter}:"),
                    path: format!("{letter}:\\"),
                });
            }
        }
    }
    #[cfg(not(windows))]
    places.push(Place {
        name: "Computer".into(),
        path: "/".into(),
    });
    places
}
