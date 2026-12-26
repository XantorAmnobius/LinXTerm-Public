//! Comparing two folders: each side's tree is listed by its own connection, then the two lists
//! are matched by relative path. Listing reads only; synchronising is the panes' copying, with
//! its questions, and never deletes.
use super::folder::{read_folder, remote_attributes};
use super::*;
use std::collections::BTreeMap;

/// Items one tree listing holds, and how deep it goes, so that a listing stays small enough to
/// hold and to show.
pub const MOST_TREE_ITEMS: usize = 20_000;
pub const MOST_TREE_DEPTH: usize = 32;
/// Trees kept until fetched, by job.
const MOST_KEPT_TREES: usize = 4;
/// Modified times within this many seconds count as the same: FAT keeps two-second times, and
/// an FTP listing may give no seconds at all.
const SAME_TIME_SECONDS: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeEntry {
    /// From the listed folder, joined with `/`, without a leading `/`.
    pub path: String,
    /// "file", "directory", "link" or "other". A link is listed, never followed.
    pub kind: String,
    pub size: Option<u64>,
    pub modified: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tree {
    pub job_id: u64,
    pub root: String,
    pub entries: Vec<TreeEntry>,
}

/// How an item differs between the left folder and the right one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Difference {
    pub path: String,
    /// "left_only", "right_only", "left_newer", "right_newer", "size_differs" or "kind_differs".
    pub state: &'static str,
    pub left: Option<TreeEntry>,
    pub right: Option<TreeEntry>,
}

fn too_large() -> String {
    format!(
        "This folder holds more than {MOST_TREE_ITEMS} items or {MOST_TREE_DEPTH} levels of folders. Compare a smaller folder."
    )
}

fn kind_of(mode: Option<u32>) -> &'static str {
    match mode.map(|m| m & 0xf000) {
        Some(0x4000) => "directory",
        Some(0x8000) => "file",
        Some(0xa000) => "link",
        _ => "other",
    }
}

/// Keeps a finished listing for the window to fetch, beside a few others.
fn keep(shared: &Shared, root: String, entries: Vec<TreeEntry>) {
    let mut inner = shared.inner.lock().unwrap();
    let job_id = inner.snapshot.job.id;
    if inner.trees.len() >= MOST_KEPT_TREES {
        inner.trees.remove(0);
    }
    inner.snapshot.job.item_count = entries.len() as u64;
    inner.snapshot.job.message = format!("Listed {} items.", entries.len());
    inner.trees.push(Arc::new(Tree {
        job_id,
        root,
        entries,
    }));
}

/// Lists everything below an SFTP folder, links as links.
pub(super) async fn tree(raw: &RawSftpSession, shared: &Shared, path: String) -> Result<()> {
    shared.update(|s| s.job.message = "Listing the folder and those inside it…".into());
    let attrs = remote_attributes(raw, shared, &path)
        .await?
        .map_err(|e| format!("Cannot read {path}: {e}."))?;
    if kind_of(attrs.permissions) != "directory" {
        return Err(format!("{path} is not a folder."));
    }
    let mut entries = Vec::new();
    let mut stack = vec![(path.clone(), String::new(), 1usize)];
    while let Some((folder, relative, depth)) = stack.pop() {
        shared.update(|s| {
            s.job.item_name = folder.clone();
            s.job.item_count = entries.len() as u64;
        });
        let files = match read_folder(raw, shared, &folder).await {
            Ok(Some(files)) => files,
            Ok(None) => return Err("Listing cancelled.".into()),
            Err(error) => return Err(format!("Cannot read {folder}: {error}.")),
        };
        for file in files {
            if file.filename == "." || file.filename == ".." || file.filename.contains('/') {
                continue;
            }
            if entries.len() >= MOST_TREE_ITEMS {
                return Err(too_large());
            }
            let below = if relative.is_empty() {
                file.filename.clone()
            } else {
                format!("{relative}/{}", file.filename)
            };
            let kind = kind_of(file.attrs.permissions);
            if kind == "directory" {
                if depth >= MOST_TREE_DEPTH {
                    return Err(too_large());
                }
                stack.push((
                    remote_join(&folder, &file.filename)?,
                    below.clone(),
                    depth + 1,
                ));
            }
            entries.push(TreeEntry {
                path: below,
                kind: kind.into(),
                size: (kind == "file").then_some(file.attrs.size).flatten(),
                modified: file.attrs.mtime,
            });
        }
    }
    keep(shared, path, entries);
    Ok(())
}

/// Lists everything below a folder for connections whose listings arrive as entries (FTP): the
/// connection asks for the next folder, lists it, and hands the listing back.
pub(super) struct TreeWalk {
    root: String,
    entries: Vec<TreeEntry>,
    stack: Vec<(String, String, usize)>,
    current: (String, usize),
}
impl TreeWalk {
    pub(super) fn new(shared: &Shared, root: String) -> Self {
        shared.update(|s| s.job.message = "Listing the folder and those inside it…".into());
        Self {
            stack: vec![(root.clone(), String::new(), 1)],
            root,
            entries: Vec::new(),
            current: (String::new(), 1),
        }
    }
    /// The next folder to list, or none when every one is listed.
    pub(super) fn next(&mut self, shared: &Shared) -> Result<Option<String>> {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Listing cancelled.".into());
        }
        let Some((folder, relative, depth)) = self.stack.pop() else {
            return Ok(None);
        };
        let count = self.entries.len() as u64;
        shared.update(|s| {
            s.job.item_name = folder.clone();
            s.job.item_count = count;
        });
        self.current = (relative, depth);
        Ok(Some(folder))
    }
    pub(super) fn add(&mut self, folder: &str, listed: Vec<Entry>) -> Result<()> {
        let (relative, depth) = self.current.clone();
        for entry in listed {
            if entry.name == "." || entry.name == ".." || entry.name.contains('/') {
                continue;
            }
            if self.entries.len() >= MOST_TREE_ITEMS {
                return Err(too_large());
            }
            let below = if relative.is_empty() {
                entry.name.clone()
            } else {
                format!("{relative}/{}", entry.name)
            };
            let kind = match entry.kind.as_str() {
                "directory" | "file" | "link" => entry.kind.clone(),
                _ => "other".into(),
            };
            if kind == "directory" {
                if depth >= MOST_TREE_DEPTH {
                    return Err(too_large());
                }
                self.stack
                    .push((remote_join(folder, &entry.name)?, below.clone(), depth + 1));
            }
            self.entries.push(TreeEntry {
                path: below,
                size: if kind == "file" { entry.size } else { None },
                kind,
                modified: entry.modified,
            });
        }
        Ok(())
    }
    pub(super) fn finish(self, shared: &Shared) {
        keep(shared, self.root, self.entries);
    }
}

impl SftpConnection {
    /// The tree a finished `tree` job listed, while it is kept.
    pub fn remote_tree(&self, job: u64) -> Option<Arc<Tree>> {
        let inner = self.shared.inner.lock().unwrap();
        inner.trees.iter().find(|tree| tree.job_id == job).cloned()
    }
    pub fn release_tree(&self, job: u64) {
        self.shared
            .inner
            .lock()
            .unwrap()
            .trees
            .retain(|tree| tree.job_id != job);
    }
}

fn key(path: &str, fold: bool) -> String {
    if fold {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

/// Matches two trees by path. `fold_case` is for a side whose names ignore case, as Windows'
/// do. An item on one side only is reported once, with what is inside it left out, since
/// copying it copies all of that. Equal items are left out.
pub fn compare(left: &[TreeEntry], right: &[TreeEntry], fold_case: bool) -> Vec<Difference> {
    let right_by: BTreeMap<String, &TreeEntry> =
        right.iter().map(|e| (key(&e.path, fold_case), e)).collect();
    let left_by: BTreeMap<String, &TreeEntry> =
        left.iter().map(|e| (key(&e.path, fold_case), e)).collect();
    let mut differences = Vec::new();
    // A folder on one side only stands for what is inside it.
    let mut only = std::collections::HashSet::<&str>::new();
    let inside = |only: &std::collections::HashSet<&str>, path: &str| {
        path.match_indices('/')
            .any(|(at, _)| only.contains(&path[..at]))
    };
    let mut paths: Vec<&String> = left_by.keys().chain(right_by.keys()).collect();
    paths.sort();
    paths.dedup();
    for path in paths {
        if inside(&only, path) {
            continue;
        }
        let (l, r) = (left_by.get(path).copied(), right_by.get(path).copied());
        let state = match (l, r) {
            (Some(_), None) => "left_only",
            (None, Some(_)) => "right_only",
            (Some(a), Some(b)) if a.kind != b.kind => "kind_differs",
            (Some(a), Some(b)) if a.kind == "file" => {
                let (ta, tb) = (a.modified.unwrap_or(0), b.modified.unwrap_or(0));
                if ta.abs_diff(tb) > SAME_TIME_SECONDS
                    && a.modified.is_some()
                    && b.modified.is_some()
                {
                    if ta > tb {
                        "left_newer"
                    } else {
                        "right_newer"
                    }
                } else if a.size != b.size {
                    "size_differs"
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        if matches!(state, "left_only" | "right_only" | "kind_differs") {
            only.insert(path);
        }
        differences.push(Difference {
            path: l.or(r).map(|e| e.path.clone()).unwrap_or_default(),
            state,
            left: l.cloned(),
            right: r.cloned(),
        });
    }
    differences
}
