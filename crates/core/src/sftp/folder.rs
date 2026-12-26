//! Bounded, serial recursive folder downloads on the existing authenticated SFTP owner.
//!
//! The complete remote tree is scanned before anything is written. Every local path is
//! built from checked single names below one chosen destination folder. Remote links and
//! special files are reported, never followed or recreated. Names this system cannot
//! represent are reported, never renamed.
use super::batch::decision;
use super::*;
use std::{
    collections::BTreeSet,
    path::{Component, Path},
};

const MAX_ITEMS: usize = 10000;
const MAX_DEPTH: usize = 64;
const MAX_NAME_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MAX_REPORTED: usize = 20;
const MAX_REPORT_CHARS: usize = 512;

struct Item {
    /// Checked single-name components below the destination, including the root's name.
    components: Vec<String>,
    remote: String,
    directory: bool,
    size: Option<u64>,
    mode: Option<u32>,
    mtime: Option<u32>,
}
#[derive(Default)]
struct Plan {
    /// Copy what links point to, instead of leaving them out. Items then carry the real path.
    follow: bool,
    items: Vec<Item>,
    not_copied: Vec<String>,
    not_copied_count: u64,
    name_bytes: usize,
}
impl Plan {
    fn exclude(&mut self, remote: &str, reason: &str) {
        self.not_copied_count += 1;
        if self.not_copied.len() < MAX_REPORTED {
            self.not_copied.push(not_copied_text(remote, reason));
        }
    }
}
fn not_copied_text(remote: &str, reason: &str) -> String {
    format!(
        "{}: {reason}",
        remote.chars().take(MAX_REPORT_CHARS).collect::<String>()
    )
}

/// Explains why a remote name cannot be a local name here, without ever renaming it.
pub(super) fn local_name_problem(name: &str, windows: bool) -> Option<&'static str> {
    if name.contains('\u{fffd}') {
        // The protocol layer decoded a non-UTF-8 name lossily; it cannot be requested back.
        return Some("the remote name is not valid UTF-8");
    }
    if !windows {
        if name.len() > 255 {
            return Some("the name is longer than 255 bytes");
        }
        return None;
    }
    if name.encode_utf16().count() > 255 {
        return Some("the name is longer than 255 characters");
    }
    if name
        .chars()
        .any(|c| (c as u32) < 32 || matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*'))
    {
        return Some("the name contains a character Windows does not allow");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("Windows does not allow a name ending in a dot or space");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_uppercase();
    let numbered = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    if numbered
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
    {
        return Some("this is a reserved device name on Windows");
    }
    None
}
/// Windows, and a Mac's disk unless it was made otherwise, take "A" and "a" for one name.
const EITHER_CASE: bool = cfg!(any(windows, target_os = "macos"));
/// The folder-level key that detects names this system would treat as the same item.
pub(super) fn collision_key(name: &str, either_case: bool) -> String {
    if either_case {
        name.to_lowercase()
    } else {
        name.into()
    }
}
pub(super) fn valid_remote_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\0')
}
/// Defense in depth: a checked name must still be exactly one normal path component.
fn single_component(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
}
/// Reads one folder, always closing its handle. `None` means the job was cancelled.
pub(super) async fn read_folder(
    raw: &RawSftpSession,
    shared: &Shared,
    path: &str,
) -> std::result::Result<Option<Vec<russh_sftp::protocol::File>>, russh_sftp::client::error::Error>
{
    let handle = tokio::select! {
        _=shared.cancelled()=>return Ok(None),
        value=raw.opendir(path)=>value?.handle,
    };
    let mut files = Vec::new();
    let result = loop {
        let page = tokio::select! {
            _=shared.cancelled()=>break Ok(None),
            page=raw.readdir(handle.clone())=>page,
        };
        match page {
            Err(russh_sftp::client::error::Error::Status(s))
                if s.status_code == StatusCode::Eof =>
            {
                break Ok(Some(()))
            }
            Err(error) => break Err(error),
            Ok(page) if page.files.is_empty() => break Ok(Some(())),
            Ok(page) => {
                files.extend(page.files);
                // The caller reports the limit; stop holding more of an oversized listing.
                if files.len() > MAX_ITEMS + 2 {
                    break Ok(Some(()));
                }
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_millis(250), raw.close(handle)).await;
    result.map(|done| done.map(|_| files))
}
pub(super) fn denied(error: &russh_sftp::client::error::Error) -> bool {
    matches!(error,russh_sftp::client::error::Error::Status(s) if s.status_code==StatusCode::PermissionDenied)
}
/// Walks every folder already in the plan. `tolerant_roots` reports an unreadable selected
/// folder like any subfolder; otherwise a single chosen root that cannot be read is an error.
async fn scan(
    raw: &RawSftpSession,
    shared: &Shared,
    mut plan: Plan,
    tolerant_roots: bool,
) -> Result<Plan> {
    let root_count = plan.items.len();
    let windows = cfg!(windows);
    // Depth-first with an explicit cursor keeps parents before children in plan order.
    let mut stack: Vec<usize> = (0..root_count)
        .rev()
        .filter(|&i| plan.items[i].directory)
        .collect();
    while let Some(index) = stack.pop() {
        let (remote, components) = {
            let parent = &plan.items[index];
            (parent.remote.clone(), parent.components.clone())
        };
        shared.update(|s| s.job.item_name = remote.clone());
        let mut files = match read_folder(raw, shared, &remote).await {
            Ok(Some(files)) => files,
            Ok(None) => {
                return Err("Download cancelled while scanning; nothing was written.".into())
            }
            Err(error) if denied(&error) && (index >= root_count || tolerant_roots) => {
                plan.exclude(
                    &remote,
                    "permission denied; only an empty folder was created",
                );
                continue;
            }
            Err(error) => return Err(format!("Cannot read {remote}: {error}")),
        };
        files.retain(|f| f.filename != "." && f.filename != "..");
        files.sort_by(|a, b| a.filename.cmp(&b.filename));
        let mut seen = BTreeSet::new();
        let mut directories = Vec::new();
        for file in files {
            if !valid_remote_name(&file.filename) || file.filename.len() > 8192 {
                // A compliant server never sends a path here; treat it as hostile.
                return Err(format!(
                    "The server returned an invalid filename in {remote}; nothing was written."
                ));
            }
            let path = remote_join(&remote, &file.filename)?;
            plan.name_bytes += path.len();
            if plan.items.len() >= MAX_ITEMS
                || plan.name_bytes > MAX_NAME_BYTES
                || components.len() > MAX_DEPTH
            {
                return Err("Download exceeds 10,000 items or 64 folder levels; choose a smaller folder. Nothing was written.".into());
            }
            let mut attrs = file.attrs.clone();
            let mut source = path.clone();
            let mut kind = match attrs.permissions {
                Some(mode) => mode & 0xf000,
                // Never guess: a type-less entry might be a link.
                None => match transfer::existing(raw, shared, &path).await? {
                    Some(attrs) => attrs.permissions.unwrap_or(0) & 0xf000,
                    None => 0,
                },
            };
            if kind == 0xa000 && plan.follow {
                match follow(raw, shared, &path, &remote).await? {
                    Ok((real, target)) => {
                        kind = target.permissions.unwrap_or(0) & 0xf000;
                        attrs = target;
                        source = real;
                    }
                    Err(reason) => {
                        plan.exclude(&path, reason);
                        continue;
                    }
                }
            }
            let mode = attrs.permissions;
            let reason = match kind {
                0x4000 | 0x8000 => None,
                0xa000 => Some("links are not followed"),
                0 => Some("the server did not report its type"),
                _ => Some("special files are not copied"),
            };
            if let Some(reason) = reason {
                plan.exclude(&path, reason);
                continue;
            }
            if let Some(problem) = local_name_problem(&file.filename, windows)
                .or((!single_component(&file.filename)).then_some("the name is not a single path"))
            {
                plan.exclude(&path, problem);
                continue;
            }
            if !seen.insert(collision_key(&file.filename, EITHER_CASE)) {
                plan.exclude(&path, "another item in this folder has the same local name");
                continue;
            }
            let mut child = components.clone();
            child.push(file.filename);
            let directory = kind == 0x4000;
            plan.items.push(Item {
                components: child,
                remote: source,
                directory,
                size: if directory { Some(0) } else { attrs.size },
                mode,
                mtime: attrs.mtime,
            });
            if directory {
                directories.push(plan.items.len() - 1);
            }
        }
        // Reverse so the sorted first folder is scanned next.
        stack.extend(directories.into_iter().rev());
        let count = plan.items.len() as u64;
        shared.update(|s| s.job.item_count = count);
    }
    // Parents always precede children, and siblings stay in a stable order for progress.
    plan.items.sort_by(|a, b| a.components.cmp(&b.components));
    Ok(plan)
}

/// What a remote link points to, by its real path, or why it is left out. A link to a folder
/// that holds `inside`, the folder being read, would copy forever, so it is left out too.
async fn follow(
    raw: &RawSftpSession,
    shared: &Shared,
    link: &str,
    inside: &str,
) -> Result<std::result::Result<(String, FileAttributes), &'static str>> {
    let target = tokio::select! {
        _ = shared.cancelled() => return Err("Download cancelled while scanning; nothing was written.".into()),
        value = tokio::time::timeout(Duration::from_secs(20), raw.stat(link.to_string())) => value,
    };
    let target = match target {
        Ok(Ok(target)) => target.attrs,
        Ok(Err(_)) => return Ok(Err("the link's target is missing or cannot be read")),
        Err(_) => return Err("The SFTP server did not respond in time.".into()),
    };
    let Ok(real) = canonical(raw, shared, link).await else {
        return Ok(Err("the link's target is missing or cannot be read"));
    };
    let folder = target.permissions.is_some_and(|m| m & 0xf000 == 0x4000);
    if folder && (real == "/" || inside == real || inside.starts_with(&format!("{real}/"))) {
        return Ok(Err("the link leads back into a folder being copied"));
    }
    Ok(Ok((real, target)))
}
/// Symbolic links and junctions, but not cloud placeholders, which are ordinary items.
fn linked(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}
/// True when no part of the chain below the destination is anything but a real folder.
/// Checked again immediately before each publish, so writes cannot pass through a link.
fn chain_is_real(destination: &Path, components: &[String]) -> Result<()> {
    let mut current = destination.to_path_buf();
    for name in components {
        current.push(name);
        let metadata = std::fs::symlink_metadata(&current)
            .map_err(|e| format!("Cannot inspect {}: {e}", current.display()))?;
        if linked(&metadata) || !metadata.is_dir() {
            return Err(format!(
                "A local folder changed during the download: {}",
                current.display()
            ));
        }
    }
    Ok(())
}
enum Local {
    Missing,
    File,
    Folder,
    Other,
}
fn local_kind(path: &Path) -> Result<Local> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if linked(&m) => Ok(Local::Other),
        Ok(m) if m.is_dir() => Ok(Local::Folder),
        Ok(m) if m.is_file() => Ok(Local::File),
        Ok(_) => Ok(Local::Other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Local::Missing),
        Err(e) => Err(format!("Cannot inspect {}: {e}", path.display())),
    }
}
#[cfg(unix)]
fn folder_builder() -> std::fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = std::fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}
#[cfg(not(unix))]
fn folder_builder() -> std::fs::DirBuilder {
    std::fs::DirBuilder::new()
}
fn create_folder(path: &Path) -> Result<()> {
    folder_builder()
        .create(path)
        .map_err(|e| format!("Cannot create {}: {e}", path.display()))
}
/// New files are owner-only and keep only the remote owner-execute bit; set-id and
/// group/other bits are not imported. A replaced file keeps its existing local access.
fn local_mode(remote: Option<u32>, replacing: Option<&Path>) -> Option<u32> {
    if let Some(path) = replacing {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = std::fs::symlink_metadata(path) {
                return Some(metadata.permissions().mode() & 0o777);
            }
        }
        #[cfg(not(unix))]
        let _ = path;
    }
    Some(if remote.is_some_and(|m| m & 0o100 != 0) {
        0o700
    } else {
        0o600
    })
}

fn check_destination(destination: &Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(destination)
        .map_err(|e| format!("Cannot open the destination folder: {e}"))?;
    if linked(&metadata) || !metadata.is_dir() {
        return Err("Choose an existing local destination folder; links are not followed.".into());
    }
    Ok(())
}
pub(super) async fn download_folder(
    raw: &RawSftpSession,
    shared: &Shared,
    remote: String,
    destination: PathBuf,
    policy: ConflictPolicy,
    follow_links: bool,
) -> Result<()> {
    check_destination(&destination)?;
    let start = if follow_links {
        bounded(shared, raw.stat(remote.clone())).await?.attrs
    } else {
        bounded(shared, raw.lstat(remote.clone())).await?.attrs
    };
    if start.permissions.is_none_or(|m| m & 0xf000 != 0x4000) {
        return Err(if follow_links {
            "Choose a remote folder.".into()
        } else {
            "Choose a remote folder; links are not followed.".into()
        });
    }
    let root = canonical(raw, shared, &remote).await?;
    let name = root
        .rsplit('/')
        .find(|p| !p.is_empty())
        .ok_or("Choose a named remote folder, not the filesystem root.")?
        .to_string();
    if !valid_remote_name(&name) {
        return Err("Choose a named remote folder, not the filesystem root.".into());
    }
    if let Some(problem) = local_name_problem(&name, cfg!(windows)) {
        return Err(format!("Cannot create the folder {name} here: {problem}."));
    }
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Scanning the remote folder…".into();
    });
    let mut plan = Plan {
        follow: follow_links,
        ..Plan::default()
    };
    plan.items.push(Item {
        components: vec![name],
        remote: root,
        directory: true,
        size: None,
        mode: None,
        mtime: None,
    });
    let plan = scan(raw, shared, plan, false).await?;
    copy_plan(raw, shared, plan, destination, policy).await
}
/// Copies selected remote files and folders side by side into one destination. Selected
/// items that are links, gone, unreadable or unrepresentable are reported, not copied.
pub(super) async fn download_batch(
    raw: &RawSftpSession,
    shared: &Shared,
    mut remotes: Vec<String>,
    destination: PathBuf,
    policy: ConflictPolicy,
    follow_links: bool,
) -> Result<()> {
    check_destination(&destination)?;
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Scanning the selected items…".into();
    });
    let windows = cfg!(windows);
    // Byte order decides which of two colliding names is kept, as it does inside a folder.
    remotes.sort();
    remotes.dedup();
    let mut plan = Plan {
        follow: follow_links,
        ..Plan::default()
    };
    let mut paths = BTreeSet::new();
    let mut names = BTreeSet::new();
    for remote in remotes {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Download cancelled while scanning; nothing was written.".into());
        }
        shared.update(|s| s.job.item_name = remote.clone());
        let attrs = match remote_attributes(raw, shared, &remote).await? {
            Ok(attrs) => attrs,
            Err(error) if denied(&error) => {
                plan.exclude(&remote, "permission denied");
                continue;
            }
            Err(error) if missing(&error) => {
                plan.exclude(&remote, "it no longer exists");
                continue;
            }
            Err(error) => return Err(format!("Cannot read {remote}: {error}")),
        };
        let mut attrs = attrs;
        // A selected link, followed: copied as what it points to, under the link's own name.
        let mut named = None;
        if follow_links && attrs.permissions.is_some_and(|m| m & 0xf000 == 0xa000) {
            match bounded(shared, raw.stat(remote.clone())).await {
                Ok(target) => {
                    attrs = target.attrs;
                    named = remote.rsplit('/').find(|p| !p.is_empty()).map(String::from);
                }
                Err(_) => {
                    plan.exclude(&remote, "the link's target is missing or cannot be read");
                    continue;
                }
            }
        }
        let mode = attrs.permissions;
        let directory = match mode.map(|m| m & 0xf000) {
            Some(0x4000) => true,
            Some(0x8000) => false,
            Some(0xa000) => {
                plan.exclude(&remote, "links are not followed");
                continue;
            }
            None => {
                plan.exclude(&remote, "the server did not report its type");
                continue;
            }
            Some(_) => {
                plan.exclude(&remote, "special files are not copied");
                continue;
            }
        };
        // Safe to resolve now: the item is not a link, or is one being followed.
        let actual = canonical(raw, shared, &remote).await?;
        if !paths.insert(actual.clone()) {
            continue;
        }
        let name = named.unwrap_or_else(|| {
            actual
                .rsplit('/')
                .find(|p| !p.is_empty())
                .unwrap_or_default()
                .to_string()
        });
        if !valid_remote_name(&name) {
            plan.exclude(&remote, "the filesystem root cannot be copied");
            continue;
        }
        if let Some(problem) = local_name_problem(&name, windows)
            .or((!single_component(&name)).then_some("the name is not a single path"))
        {
            plan.exclude(&actual, problem);
            continue;
        }
        if !names.insert(collision_key(&name, EITHER_CASE)) {
            plan.exclude(&actual, "another selected item has the same local name");
            continue;
        }
        plan.name_bytes += actual.len();
        if plan.items.len() >= MAX_ITEMS || plan.name_bytes > MAX_NAME_BYTES {
            return Err("Download exceeds 10,000 items; select fewer. Nothing was written.".into());
        }
        plan.items.push(Item {
            components: vec![name],
            remote: actual,
            directory,
            size: if directory { Some(0) } else { attrs.size },
            mode,
            mtime: attrs.mtime,
        });
    }
    let plan = scan(raw, shared, plan, true).await?;
    copy_plan(raw, shared, plan, destination, policy).await
}
pub(super) fn missing(error: &russh_sftp::client::error::Error) -> bool {
    matches!(error,russh_sftp::client::error::Error::Status(s) if s.status_code==StatusCode::NoSuchFile)
}
/// One bounded lstat, keeping the protocol status so the caller can classify a refusal.
pub(super) async fn remote_attributes(
    raw: &RawSftpSession,
    shared: &Shared,
    path: &str,
) -> Result<std::result::Result<FileAttributes, russh_sftp::client::error::Error>> {
    tokio::select! {
        _=shared.cancelled()=>Err("Operation cancelled.".into()),
        value=tokio::time::timeout(Duration::from_secs(20),raw.lstat(path.to_string()))=>match value {
            Ok(result)=>Ok(result.map(|a|a.attrs)),
            Err(_)=>Err("The SFTP server did not respond in time.".into()),
        },
    }
}
async fn copy_plan(
    raw: &RawSftpSession,
    shared: &Shared,
    mut plan: Plan,
    destination: PathBuf,
    mut policy: ConflictPolicy,
) -> Result<()> {
    if policy == ConflictPolicy::Error && plan.not_copied_count > 0 {
        return Err(format!(
            "{} items cannot be copied, first {}. Nothing was written.",
            plan.not_copied_count, plan.not_copied[0]
        ));
    }
    // Planned sizes are only progress hints; a type-checked file may lack a reported size.
    let total = if plan.items.iter().all(|i| i.size.is_some() || i.directory) {
        plan.items
            .iter()
            .try_fold(0u64, |n, i| n.checked_add(i.size.unwrap_or(0)))
    } else {
        None
    };
    shared.update(|s| {
        s.job.total = total;
        s.job.total_text = total.map(|n| n.to_string());
        s.job.transferred_text = "0".into();
        s.job.item_count = plan.items.len() as u64;
        s.job.not_copied = plan.not_copied_count;
        s.job.not_copied_items = std::mem::take(&mut plan.not_copied);
        s.job.message = "Downloading…".into();
    });
    let mut skipped_folders: Vec<Vec<String>> = Vec::new();
    for (index, item) in plan.items.iter().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Download cancelled; completed files remain.".into());
        }
        let parent_components = &item.components[..item.components.len() - 1];
        let mut local = destination.clone();
        local.extend(&item.components);
        let planned = item.size.unwrap_or(0);
        shared.update(|s| {
            s.job.item_index = index as u64 + 1;
            s.job.item_name = item.remote.clone();
            s.job.file_transferred = 0;
            s.job.file_total = item.size;
        });
        let blocked = skipped_folders
            .iter()
            .any(|folder| item.components.starts_with(folder));
        let mut skip = blocked;
        let mut overwrite = false;
        let mut merge = false;
        if !blocked {
            let kind = local_kind(&local)?;
            merge = item.directory && matches!(kind, Local::Folder);
            if !matches!(kind, Local::Missing) && !merge {
                let safe = !item.directory && matches!(kind, Local::File);
                let message = if safe {
                    "A local file already exists."
                } else {
                    "This local item cannot be replaced safely. Skip it or cancel the download."
                };
                let shown = local.display().to_string();
                match decision(
                    shared,
                    &item.remote,
                    Some(&shown),
                    safe,
                    message,
                    &mut policy,
                )
                .await?
                {
                    ConflictChoice::Skip => {
                        skip = true;
                        if item.directory {
                            skipped_folders.push(item.components.clone());
                        }
                    }
                    ConflictChoice::Replace => overwrite = true,
                    ConflictChoice::Cancel => unreachable!(),
                }
            }
        }
        if skip {
            shared.update(|s| {
                s.job.skipped += 1;
                s.job.skipped_bytes = s.job.skipped_bytes.saturating_add(planned);
            });
            continue;
        }
        chain_is_real(&destination, parent_components)?;
        if item.directory {
            if !merge {
                create_folder(&local)?;
            }
        } else {
            let mode = local_mode(item.mode, overwrite.then_some(local.as_path()));
            let handle = tokio::select! {
                _=shared.cancelled()=>return Err("Download cancelled; completed files remain.".to_string()),
                value=tokio::time::timeout(Duration::from_secs(20),async {
                    // Re-check without following immediately before opening the live tree.
                    let attrs=raw.lstat(item.remote.clone()).await?.attrs;
                    if attrs.permissions.is_none_or(|m|m&0xf000!=0x8000) {return Ok(None);}
                    Ok::<_,russh_sftp::client::error::Error>(Some(raw.open(item.remote.clone(),russh_sftp::protocol::OpenFlags::READ,FileAttributes::empty()).await?.handle))
                })=>value.map_err(|_|"The SFTP server did not respond in time.".to_string())?,
            };
            let handle = match handle {
                Ok(Some(handle)) => handle,
                Ok(None) => {
                    return Err(format!(
                        "A remote item changed during the download: {}",
                        item.remote
                    ))
                }
                Err(error) if denied(&error) && policy != ConflictPolicy::Error => {
                    shared.update(|s| {
                        s.job.not_copied += 1;
                        if s.job.not_copied_items.len() < MAX_REPORTED {
                            s.job
                                .not_copied_items
                                .push(not_copied_text(&item.remote, "permission denied"));
                        }
                        s.job.skipped_bytes = s.job.skipped_bytes.saturating_add(planned);
                    });
                    continue;
                }
                Err(error) => return Err(format!("Cannot read {}: {error}", item.remote)),
            };
            let received = transfer::receive(
                raw,
                shared,
                handle,
                transfer::Incoming {
                    size: item.size,
                    mtime: item.mtime,
                    mode,
                },
                &local,
                overwrite,
                &|| chain_is_real(&destination, parent_components),
                None,
            )
            .await?;
            shared.update(|s| {
                s.job.bytes_completed = s.job.bytes_completed.saturating_add(received);
            });
        }
        shared.update(|s| s.job.completed += 1);
    }
    shared.update(|s| {
        s.job.message = format!(
            "Download complete: {} items completed, {} skipped, {} not copied; {} bytes transferred.",
            s.job.completed, s.job.skipped, s.job.not_copied, s.job.transferred
        )
    });
    Ok(())
}
