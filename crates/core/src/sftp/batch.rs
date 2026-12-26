//! Bounded, serial folder uploads on the existing authenticated SFTP owner.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    Ask,
    Skip,
    Replace,
    Error,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictChoice {
    Skip,
    Replace,
    Cancel,
}
#[derive(Clone, Serialize)]
pub struct TransferConflict {
    pub id: u64,
    /// The remote item involved: the upload's destination or the download's source.
    pub remote: String,
    /// Set for downloads: the existing local item that blocks the remote one.
    pub local: Option<String>,
    pub can_replace: bool,
    pub message: String,
}
pub(super) struct Item {
    pub(super) local: PathBuf,
    pub(super) relative: String,
    pub(super) directory: bool,
    pub(super) size: u64,
}
fn linked(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
/// With `follow`, links are uploaded as what they point to; a link to a folder that holds it
/// would upload forever, so it stops the upload instead.
pub(super) fn plan(
    paths: &[PathBuf],
    follow: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<Item>> {
    if paths.is_empty() || paths.len() > 256 {
        return Err("Choose 1–256 local files or folders per upload.".into());
    }
    struct Walk<'a, C: Fn() -> bool> {
        items: Vec<Item>,
        names: BTreeSet<String>,
        follow: bool,
        /// Real paths of the folders being walked, outermost first.
        within: Vec<PathBuf>,
        cancelled: &'a C,
    }
    fn walk<C: Fn() -> bool>(
        local: PathBuf,
        relative: String,
        depth: usize,
        state: &mut Walk<'_, C>,
    ) -> Result<()> {
        let (items, names, cancelled) = (&mut state.items, &mut state.names, state.cancelled);
        if cancelled() {
            return Err("Upload cancelled.".into());
        }
        if items.len() >= 10000 || depth > 64 {
            return Err(
                "Upload exceeds 10,000 items or 64 folder levels; choose a smaller batch.".into(),
            );
        }
        if !names.insert(relative.clone()) {
            return Err(format!(
                "More than one selected item has the destination name {relative}."
            ));
        }
        let metadata = if state.follow {
            std::fs::metadata(&local)
        } else {
            std::fs::symlink_metadata(&local)
        }
        .map_err(|e| format!("Cannot inspect {}: {e}", local.display()))?;
        if (!state.follow && linked(&metadata)) || (!metadata.is_file() && !metadata.is_dir()) {
            return Err(format!("Only regular files and folders can be uploaded; links, reparse points and special files are not followed: {}",local.display()));
        }
        let directory = metadata.is_dir();
        items.push(Item {
            local: local.clone(),
            relative: relative.clone(),
            directory,
            size: if directory { 0 } else { metadata.len() },
        });
        let real = if directory && state.follow {
            let real = local
                .canonicalize()
                .map_err(|e| format!("Cannot inspect {}: {e}", local.display()))?;
            if state.within.iter().any(|outer| outer.starts_with(&real)) {
                return Err(format!(
                    "A link leads back into a folder being uploaded: {}",
                    local.display()
                ));
            }
            Some(real)
        } else {
            None
        };
        if directory {
            let mut children = Vec::new();
            for child in std::fs::read_dir(&local).map_err(|e| e.to_string())? {
                if cancelled() {
                    return Err("Upload cancelled.".into());
                }
                if children.len() + items.len() >= 10000 {
                    return Err("Upload exceeds 10,000 items; choose a smaller batch.".into());
                }
                children.push(child.map_err(|e| e.to_string())?);
            }
            children.sort_by_key(|e| e.file_name());
            for child in children {
                let name = child
                    .file_name()
                    .into_string()
                    .map_err(|_| "A local filename is not valid Unicode.".to_string())?;
                let next = remote_join(&relative, &name)?;
                if let Some(real) = &real {
                    state.within.push(real.clone());
                }
                let walked = walk(child.path(), next, depth + 1, state);
                if real.is_some() {
                    state.within.pop();
                }
                walked?;
            }
        }
        Ok(())
    }
    let mut state = Walk {
        items: Vec::new(),
        names: BTreeSet::new(),
        follow,
        within: Vec::new(),
        cancelled: &cancelled,
    };
    for path in paths {
        if !path.is_absolute() {
            return Err("Upload paths must be absolute.".into());
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Choose a named file or folder, not a filesystem root.")?;
        // Validate the top-level name without introducing a leading slash.
        remote_join("/", name)?;
        walk(path.clone(), name.into(), 0, &mut state)?;
    }
    Ok(state.items)
}
/// The MCP adapter checks the complete tree against its startup grants before queuing it:
/// what links point to must be inside them too.
pub fn validate_upload_sources(paths: &[PathBuf], follow: bool, roots: &[PathBuf]) -> Result<()> {
    for item in plan(paths, follow, || false)? {
        let actual = item.local.canonicalize().map_err(|e| e.to_string())?;
        if !roots.iter().any(|root| actual.starts_with(root)) {
            return Err("Local file access is outside the explicit --transfer-root grants.".into());
        }
    }
    Ok(())
}
/// One conflict decision for either transfer direction. `local` marks a download.
pub(super) async fn decision(
    shared: &Shared,
    remote: &str,
    local: Option<&str>,
    can_replace: bool,
    message: &str,
    policy: &mut ConflictPolicy,
) -> Result<ConflictChoice> {
    let shown = local.unwrap_or(remote);
    let verb = if local.is_some() {
        "Download"
    } else {
        "Upload"
    };
    match policy {
        ConflictPolicy::Skip => return Ok(ConflictChoice::Skip),
        ConflictPolicy::Replace if can_replace => return Ok(ConflictChoice::Replace),
        ConflictPolicy::Replace => {
            return Err(format!(
                "Cannot replace a link, folder or unsupported destination: {shown}"
            ))
        }
        ConflictPolicy::Error => return Err(format!("The destination already exists: {shown}")),
        ConflictPolicy::Ask => (),
    }
    let (tx, rx) = oneshot::channel();
    {
        let mut inner = shared.inner.lock().unwrap();
        inner.snapshot.conflict = Some(TransferConflict {
            id: NEXT_ID.fetch_add(1, Ordering::SeqCst),
            remote: remote.into(),
            local: local.map(Into::into),
            can_replace,
            message: message.into(),
        });
        inner.snapshot.job.state = "waiting".into();
        inner.snapshot.job.message = "Waiting for a file conflict decision.".into();
        inner.transfer_response = Some(tx);
    }
    let result = tokio::select! {
        _=shared.cancelled()=>Err(format!("{verb} cancelled while waiting for a file conflict decision.")),
        reply=tokio::time::timeout(Duration::from_secs(300),rx)=>reply.map_err(|_|format!("File conflict decision timed out; {} stopped.",verb.to_lowercase())).and_then(|v|v.map_err(|_|"File conflict decision ended.".to_string())),
    };
    {
        let mut inner = shared.inner.lock().unwrap();
        inner.snapshot.conflict = None;
        inner.transfer_response = None;
        inner.snapshot.job.state = "running".into();
    }
    let (choice, all) = result?;
    if choice == ConflictChoice::Cancel {
        shared.cancel.store(true, Ordering::SeqCst);
        return Err(format!("{verb} cancelled; completed files remain."));
    }
    if all {
        *policy = if choice == ConflictChoice::Skip {
            ConflictPolicy::Skip
        } else {
            ConflictPolicy::Replace
        };
    }
    Ok(choice)
}
pub(super) async fn upload_batch(
    raw: &RawSftpSession,
    shared: &Shared,
    replace: bool,
    locals: Vec<PathBuf>,
    remote: String,
    mut policy: ConflictPolicy,
    follow_links: bool,
) -> Result<()> {
    let items = plan(&locals, follow_links, || {
        shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst)
    })?;
    let total = items.iter().try_fold(0u64, |n, i| {
        n.checked_add(i.size).ok_or("Upload size overflow.")
    })?;
    let destination = bounded(shared, raw.lstat(remote.clone())).await?.attrs;
    if destination.permissions.is_none_or(|m| m & 0xf000 != 0x4000) {
        return Err("Choose an existing remote folder; links are not followed.".into());
    }
    shared.update(|s| {
        s.job.batch = true;
        s.job.total = Some(total);
        s.job.total_text = Some(total.to_string());
        s.job.transferred_text = "0".into();
        s.job.item_count = items.len() as u64;
    });
    let mut skipped_folders: Vec<String> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Upload cancelled; completed files remain.".into());
        }
        let path = format!("{}/{}", remote.trim_end_matches('/'), item.relative);
        valid_path(&path)?;
        shared.update(|s| {
            s.job.item_index = index as u64 + 1;
            s.job.item_name = path.clone();
            s.job.file_transferred = 0;
            s.job.file_total = Some(item.size);
        });
        let blocked = skipped_folders
            .iter()
            .any(|folder| item.relative.starts_with(&format!("{folder}/")));
        let existing = if blocked {
            None
        } else {
            transfer::existing(raw, shared, &path).await?
        };
        let merge = item.directory
            && existing
                .as_ref()
                .is_some_and(|a| a.permissions.is_some_and(|m| m & 0xf000 == 0x4000));
        let mut skip = blocked;
        let mut overwrite = false;
        if existing.is_some() && !merge && !blocked {
            let safe = !item.directory
                && replace
                && existing.as_ref().is_some_and(|a| {
                    a.permissions
                        .is_some_and(|m| m & 0xf000 == 0x8000 || m & 0xf000 == 0)
                });
            let message = if safe {
                "A remote file already exists."
            } else {
                "This destination cannot be replaced safely. Skip it or cancel the upload."
            };
            match decision(shared, &path, None, safe, message, &mut policy).await? {
                ConflictChoice::Skip => {
                    skip = true;
                    if item.directory {
                        skipped_folders.push(item.relative.clone());
                    }
                }
                ConflictChoice::Replace => overwrite = true,
                ConflictChoice::Cancel => unreachable!(),
            }
        }
        if skip {
            shared.update(|s| {
                s.job.skipped += 1;
                s.job.skipped_bytes += item.size;
            });
            continue;
        }
        let current = if follow_links {
            std::fs::metadata(&item.local)
        } else {
            std::fs::symlink_metadata(&item.local)
        }
        .map_err(|e| e.to_string())?;
        if (!follow_links && linked(&current))
            || current.is_dir() != item.directory
            || (!item.directory && (!current.is_file() || current.len() != item.size))
        {
            return Err(format!(
                "Local source changed during upload: {}",
                item.local.display()
            ));
        }
        if item.directory {
            if !merge {
                bounded(
                    shared,
                    raw.mkdir(
                        path,
                        FileAttributes {
                            permissions: Some(0o700),
                            ..FileAttributes::empty()
                        },
                    ),
                )
                .await?;
            }
        } else {
            transfer::upload(
                raw,
                shared,
                replace,
                item.local.clone(),
                path,
                overwrite,
                false,
            )
            .await?;
        }
        shared.update(|s| {
            s.job.completed += 1;
            s.job.bytes_completed += item.size;
        });
    }
    shared.update(|s| {
        s.job.message = format!(
            "Upload complete: {} items completed, {} skipped; {} bytes transferred.",
            s.job.completed, s.job.skipped, s.job.transferred
        )
    });
    Ok(())
}
