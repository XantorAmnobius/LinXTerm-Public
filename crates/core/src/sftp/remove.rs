//! Scan-first recursive deletion of selected remote items on the existing SFTP owner.
//!
//! A preview lists the whole selection and issues a `confirm` value bound to exactly those
//! paths and types. Deleting scans again and refuses before removing anything if the value no
//! longer matches. Links are removed as links.
use super::folder::{denied, missing, read_folder, remote_attributes, valid_remote_name};
use super::*;
use std::{
    collections::BTreeSet,
    hash::{Hash, Hasher},
};

const MAX_ITEMS: usize = 10000;
const MAX_DEPTH: usize = 64;
const MAX_NAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_LISTED_ROOTS: usize = 20;

#[derive(Clone, Serialize, Default)]
pub struct RemovalSummary {
    pub items: u64,
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    pub other: u64,
    pub bytes: u64,
    pub bytes_text: String,
    /// Not a secret: it binds a deletion to the listing that was shown, within this process.
    pub confirm: String,
    pub roots: Vec<String>,
}
pub(super) struct Node {
    pub(super) path: String,
    /// The selected item this node belongs to, for checking the folders between them.
    pub(super) root: usize,
    pub(super) folder: bool,
}
struct Removal {
    /// Parents first; deletion walks it backwards.
    nodes: Vec<Node>,
    roots: Vec<String>,
    summary: RemovalSummary,
}
/// The remote home and everything containing it are never deleted through this path.
pub(super) fn protected(path: &str, home: &str) -> bool {
    path == "/"
        || path == home
        || home
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}
/// A selection normally arrives as siblings; a child of another selected folder is implied.
pub(super) fn outermost(mut paths: Vec<String>) -> Vec<String> {
    paths.sort();
    paths.dedup();
    let mut roots: Vec<String> = Vec::new();
    for path in paths {
        let covered = roots.iter().any(|root| {
            path.strip_prefix(root.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        });
        if !covered {
            roots.push(path);
        }
    }
    roots
}
pub(super) fn confirm_value(nodes: &[Node], summary: &RemovalSummary) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    nodes.len().hash(&mut hasher);
    for node in nodes {
        node.path.hash(&mut hasher);
        node.folder.hash(&mut hasher);
    }
    (summary.files, summary.links, summary.other).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
fn check_name(name: &str, folder: &str) -> Result<()> {
    if !valid_remote_name(name) || name.len() > 8192 {
        return Err(format!(
            "The server returned an invalid filename in {folder}; nothing was deleted."
        ));
    }
    if name.contains('\u{fffd}') {
        return Err(format!(
            "{folder} contains a name that is not valid UTF-8 and cannot be requested back; nothing was deleted."
        ));
    }
    Ok(())
}
pub(super) fn count(summary: &mut RemovalSummary, kind: u32, size: Option<u64>) {
    summary.items += 1;
    match kind {
        0x4000 => summary.folders += 1,
        0x8000 => {
            summary.files += 1;
            summary.bytes = summary.bytes.saturating_add(size.unwrap_or(0));
        }
        0xa000 => summary.links += 1,
        _ => summary.other += 1,
    }
}
fn too_large() -> String {
    "This selection exceeds 10,000 items or 64 folder levels; nothing was deleted.".into()
}
/// Every scan failure deletes nothing, so a cancel during it says exactly that.
async fn scan(raw: &RawSftpSession, shared: &Shared, paths: Vec<String>) -> Result<Removal> {
    scan_selection(raw, shared, paths).await.map_err(|error| {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            "Delete cancelled while scanning; nothing was deleted.".to_string()
        } else {
            error
        }
    })
}
async fn scan_selection(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
) -> Result<Removal> {
    let home = shared.inner.lock().unwrap().snapshot.home.clone();
    let mut named = Vec::with_capacity(paths.len());
    for path in paths {
        let trimmed = path.trim_end_matches('/');
        let (parent, name) = trimmed
            .rsplit_once('/')
            .ok_or("Choose named remote items.")?;
        if !valid_remote_name(name) {
            return Err(format!("Cannot delete {path}: choose a named item."));
        }
        // Only the parent is resolved, so a selected link stays a link.
        let parent = canonical(raw, shared, if parent.is_empty() { "/" } else { parent }).await?;
        let full = remote_join(&parent, name)?;
        if protected(&full, &home) {
            return Err(format!(
                "Refusing to delete {full}: it is the remote home folder or contains it."
            ));
        }
        named.push(full);
    }
    let roots = outermost(named);
    let mut nodes: Vec<Node> = Vec::new();
    let mut summary = RemovalSummary::default();
    let mut name_bytes = 0;
    // Each root keeps parents before children, so the reversed list empties folders first.
    for (root, path) in roots.iter().enumerate() {
        let attrs = match remote_attributes(raw, shared, path).await? {
            Ok(attrs) => attrs,
            Err(error) => return Err(format!("Cannot read {path}: {error}. Nothing was deleted.")),
        };
        let kind = attrs
            .permissions
            .map(|m| m & 0xf000)
            .ok_or_else(|| format!("{path} has no reported type; nothing was deleted."))?;
        count(&mut summary, kind, attrs.size);
        name_bytes += path.len();
        if nodes.len() >= MAX_ITEMS {
            return Err(too_large());
        }
        nodes.push(Node {
            path: path.clone(),
            root,
            folder: kind == 0x4000,
        });
        if kind != 0x4000 {
            continue;
        }
        let mut stack = vec![(path.clone(), 1usize)];
        while let Some((folder, depth)) = stack.pop() {
            shared.update(|s| {
                s.job.item_name = folder.clone();
                s.job.item_count = nodes.len() as u64;
            });
            let files = match read_folder(raw, shared, &folder).await {
                Ok(Some(files)) => files,
                Ok(None) => {
                    return Err("Delete cancelled while scanning; nothing was deleted.".into())
                }
                Err(error) => {
                    return Err(format!(
                        "Cannot read {folder}: {error}. Nothing was deleted."
                    ))
                }
            };
            let mut seen = BTreeSet::new();
            for file in files {
                if file.filename == "." || file.filename == ".." {
                    continue;
                }
                check_name(&file.filename, &folder)?;
                if !seen.insert(file.filename.clone()) {
                    continue;
                }
                let child = remote_join(&folder, &file.filename)?;
                name_bytes += child.len();
                if nodes.len() >= MAX_ITEMS || name_bytes > MAX_NAME_BYTES || depth > MAX_DEPTH {
                    return Err(too_large());
                }
                let (kind, size) = match file.attrs.permissions {
                    Some(mode) => (mode & 0xf000, file.attrs.size),
                    // Never guess: a type-less entry might be a link.
                    None => match remote_attributes(raw, shared, &child).await? {
                        Ok(attrs) if attrs.permissions.is_some() => {
                            (attrs.permissions.unwrap_or(0) & 0xf000, attrs.size)
                        }
                        _ => {
                            return Err(format!(
                                "{child} has no reported type; nothing was deleted."
                            ))
                        }
                    },
                };
                count(&mut summary, kind, size);
                if kind == 0x4000 {
                    stack.push((child.clone(), depth + 1));
                }
                nodes.push(Node {
                    path: child,
                    root,
                    folder: kind == 0x4000,
                });
            }
        }
    }
    summary.bytes_text = summary.bytes.to_string();
    summary.confirm = confirm_value(&nodes, &summary);
    summary.roots = roots
        .iter()
        .take(MAX_LISTED_ROOTS)
        .map(|r| r.chars().take(512).collect())
        .collect();
    Ok(Removal {
        nodes,
        roots,
        summary,
    })
}
pub(super) async fn preview(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Scanning the selected items…".into();
    });
    let removal = scan(raw, shared, paths).await?;
    shared.update(|s| {
        s.job.item_count = removal.summary.items;
        s.job.message = format!("{} items would be deleted.", removal.summary.items);
        s.job.removal = Some(removal.summary);
    });
    Ok(())
}
/// SFTP has no openat, so each folder between the selected item and the next deletion is
/// checked to still be a real folder. This narrows, but cannot close, a race with another
/// writer swapping a folder for a link. It only runs when the deletion's folder changes.
async fn chain_is_real(
    raw: &RawSftpSession,
    shared: &Shared,
    root: &str,
    parent: &str,
) -> Result<()> {
    let Some(rest) = parent.strip_prefix(root) else {
        return Ok(());
    };
    let mut current = root.to_string();
    let mut chain = vec![current.clone()];
    for part in rest.split('/').filter(|part| !part.is_empty()) {
        current.push('/');
        current.push_str(part);
        chain.push(current.clone());
    }
    for folder in chain {
        let attrs = remote_attributes(raw, shared, &folder)
            .await?
            .map_err(|e| format!("Cannot check {folder}: {e}."))?;
        if attrs.permissions.map(|m| m & 0xf000) != Some(0x4000) {
            return Err(format!(
                "A remote folder changed during the delete: {folder}."
            ));
        }
    }
    Ok(())
}
pub(super) async fn remove_tree(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
    confirm: String,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Checking the selected items…".into();
    });
    let removal = scan(raw, shared, paths).await?;
    if removal.summary.confirm != confirm {
        return Err(
            "The remote items changed since the preview, or it was not this one; nothing was deleted. Preview them again."
                .into(),
        );
    }
    let total = removal.nodes.len() as u64;
    shared.update(|s| {
        s.job.item_count = total;
        s.job.removal = Some(removal.summary.clone());
        s.job.message = "Deleting…".into();
    });
    let mut checked = String::new();
    for (index, node) in removal.nodes.iter().rev().enumerate() {
        let done = index as u64;
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err(format!(
                "Delete cancelled: {done} of {total} items were deleted and are not restored."
            ));
        }
        shared.update(|s| {
            s.job.item_index = done + 1;
            s.job.item_name = node.path.clone();
        });
        let root = &removal.roots[node.root];
        if node.path != *root {
            let parent = node.path.rsplit_once('/').map_or("", |(p, _)| p);
            if parent != checked {
                chain_is_real(raw, shared, root, parent)
                    .await
                    .map_err(|e| format!("{e} {done} of {total} items were deleted."))?;
                checked = parent.to_string();
            }
        }
        // Not raced against cancel: a request already sent may complete on the server, and
        // the reported count must match what is really gone. Cancel applies between items.
        let result = tokio::time::timeout(Duration::from_secs(20), async {
            if node.folder {
                raw.rmdir(node.path.clone()).await.map(|_| ())
            } else {
                raw.remove(node.path.clone()).await.map(|_| ())
            }
        })
        .await
        .map_err(|_| {
            format!(
                "The SFTP server did not respond in time. {done} of {total} items were deleted."
            )
        })?;
        match result {
            Ok(()) => (),
            // Someone else removing it first still gives the requested result.
            Err(error) if missing(&error) => (),
            Err(error) => {
                let why = if denied(&error) {
                    "permission denied".to_string()
                } else {
                    error.to_string()
                };
                return Err(format!(
                    "Cannot delete {}: {why}. {done} of {total} items were deleted and are not restored.",
                    node.path
                ));
            }
        }
        shared.update(|s| s.job.completed += 1);
    }
    shared.update(|s| s.job.message = format!("Deleted {total} items."));
    Ok(())
}
