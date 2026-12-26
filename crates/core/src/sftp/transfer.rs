use super::*;
use russh_sftp::protocol::{OpenFlags, Packet};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) fn temporary_name() -> String {
    format!(
        ".linxterm-{}-{}.part",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
/// The part of a single-file transfer, named for exactly this source, destination, size and
/// modification time: a later try finds it and continues, and a changed source never does.
pub(super) fn resume_name(source: &str, destination: &str, size: u64, mtime: u32) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!("{source}\0{destination}\0{size}\0{mtime}").as_bytes());
    let short: String = digest[..10].iter().map(|b| format!("{b:02x}")).collect();
    format!(".linxterm-resume-{short}.part")
}
/// Whether an SFTP error means the connection went, rather than the server refusing.
fn lost(error: &russh_sftp::client::error::Error) -> bool {
    !matches!(error, russh_sftp::client::error::Error::Status(_))
}
/// An error as a sentence ending in a full stop: the library says only "Timeout" when the network goes,
/// which read as "Timeout The part received is kept".
fn sentence(error: &russh_sftp::client::error::Error) -> String {
    let text = error.to_string();
    let text = text.trim().trim_end_matches('.');
    if text.is_empty() {
        "The connection stopped answering.".into()
    } else {
        format!("{text}.")
    }
}
#[test]
fn an_error_reads_as_a_sentence() {
    assert_eq!(
        sentence(&russh_sftp::client::error::Error::Timeout),
        "Timeout."
    );
}
/// The part was kept for another try.
fn kept(shared: &Shared) {
    shared.update(|s| s.job.interrupted = true);
}
pub(super) fn progress(shared: &Shared, bytes: u64, total: Option<u64>) {
    shared.update(|s| {
        s.job.file_transferred = bytes;
        s.job.file_total = total;
        s.job.transferred = if s.job.batch {
            s.job.bytes_completed.saturating_add(bytes)
        } else {
            bytes
        };
        s.job.transferred_text = s.job.transferred.to_string();
        if !s.job.batch {
            s.job.total = total;
            s.job.total_text = total.map(|n| n.to_string());
        }
    });
}
/// A download's reads: their size, and how many are asked for ahead of the one being written.
const READ_SIZE: u32 = 32_768;
const READS_IN_FLIGHT: usize = 16;
fn eof(error: &russh_sftp::client::error::Error) -> bool {
    matches!(error,russh_sftp::client::error::Error::Status(status) if status.status_code==StatusCode::Eof)
}
pub(super) async fn existing(
    raw: &RawSftpSession,
    shared: &Shared,
    path: &str,
) -> Result<Option<FileAttributes>> {
    let result = tokio::select! {_=shared.cancelled()=>return Err("Operation cancelled.".into()),value=raw.lstat(path)=>value};
    match result {
        Ok(value) => Ok(Some(value.attrs)),
        Err(russh_sftp::client::error::Error::Status(s))
            if s.status_code == StatusCode::NoSuchFile =>
        {
            Ok(None)
        }
        Err(error) => Err(error.to_string()),
    }
}
pub(super) fn local_destination(path: &Path, overwrite: bool) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(_) if !overwrite => Err(format!(
            "The local destination already exists: {}",
            path.display()
        )),
        Ok(metadata) if !metadata.is_file() || metadata.file_type().is_symlink() => Err(
            "The local destination must be a regular file; symbolic links are not replaced.".into(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
pub(super) struct LocalTemporary {
    pub(super) path: PathBuf,
    pub(super) file: Option<File>,
    /// Left in place for another try to continue.
    pub(super) keep: bool,
}
impl Drop for LocalTemporary {
    fn drop(&mut self) {
        self.file.take();
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// What a download already knows about the remote file it is about to receive.
pub(super) struct Incoming {
    pub size: Option<u64>,
    pub mtime: Option<u32>,
    /// Final Unix access for the published file; staging itself stays owner-only.
    pub mode: Option<u32>,
}
pub(super) async fn download(
    raw: &RawSftpSession,
    shared: &Shared,
    remote: String,
    destination: PathBuf,
    overwrite: bool,
) -> Result<()> {
    local_destination(&destination, overwrite)?;
    let attrs = bounded(shared, raw.stat(remote.clone())).await?.attrs;
    if attrs
        .permissions
        .is_some_and(|p| p & 0xf000 != 0x8000 && p & 0xf000 != 0)
    {
        return Err(
            "This is not a regular file. Use Download folder for folders; links to folders are not followed.".into(),
        );
    }
    let resume = match (attrs.size, attrs.mtime) {
        (Some(size), Some(mtime)) => Some(resume_name(
            &remote,
            &destination.to_string_lossy(),
            size,
            mtime,
        )),
        _ => None,
    };
    let handle = bounded(
        shared,
        raw.open(remote, OpenFlags::READ, FileAttributes::empty()),
    )
    .await?
    .handle;
    receive(
        raw,
        shared,
        handle,
        Incoming {
            size: attrs.size,
            mtime: attrs.mtime,
            mode: None,
        },
        &destination,
        overwrite,
        &|| Ok(()),
        resume,
    )
    .await
    .map(|_| ())
}
/// Staged receive into the destination's folder: `verify` runs immediately before publishing.
/// Owns `handle`. The partial file is removed on every failure or cancellation, except that
/// with `resume`, the part's name, a part the connection broke off is kept, and a part already
/// there from such a try is continued.
#[allow(clippy::too_many_arguments)]
pub(super) async fn receive(
    raw: &RawSftpSession,
    shared: &Shared,
    handle: russh_sftp::protocol::SftpHandle,
    incoming: Incoming,
    destination: &Path,
    overwrite: bool,
    verify: &dyn Fn() -> Result<()>,
    resume: Option<String>,
) -> Result<u64> {
    let result=async {
        local_destination(destination,overwrite)?;
        let folder=destination.parent().ok_or("Choose a destination folder.")?;
        let temporary=folder.join(resume.clone().unwrap_or_else(temporary_name));
        let mut offset=0;
        let mut options=OpenOptions::new();
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
        if resume.is_some() {
            match std::fs::symlink_metadata(&temporary) {
                Ok(m) if m.is_file() && !m.file_type().is_symlink() && incoming.size.is_some_and(|size| m.len() <= size) => {
                    offset=m.len();options.append(true);
                }
                Ok(_) => {std::fs::remove_file(&temporary).map_err(|e|format!("Cannot replace an old part of this download: {e}"))?;options.write(true).create_new(true);}
                Err(_) => {options.write(true).create_new(true);}
            }
        } else {options.write(true).create_new(true);}
        let mut local=LocalTemporary{file:Some(options.open(&temporary).map_err(|e|format!("Cannot create a download in this folder: {e}"))?),path:temporary,keep:false};
        progress(shared,offset,incoming.size);
        // Several reads are in flight at once, so the server is not waited on for each 32 KiB in turn
        // (one read at a time took 4 GiB from a computer on the same network at 6 MiB/s).
        // The file is still written in order, so a part kept for Try again is always whole.
        use futures_util::StreamExt;
        let mut asked=offset;
        let mut reads=futures_util::stream::FuturesOrdered::new();
        loop {
            // While the size is known, up to READS_IN_FLIGHT reads ahead; past it, one at a time until the
            // server says the end, as before, for a file that grew.
            while reads.len()<READS_IN_FLIGHT && (reads.is_empty() || incoming.size.is_some_and(|size| asked<size)) {
                let (at,handle)=(asked,handle.clone());
                reads.push_back(async move {(at,raw.read(handle,at,READ_SIZE).await)});
                asked=asked.saturating_add(u64::from(READ_SIZE));
            }
            let next=tokio::select!{_=shared.cancelled()=>return Err("Download cancelled; the destination was preserved.".into()),value=reads.next()=>value};
            let Some((at,result))=next else {break};
            debug_assert_eq!(at,offset);
            let data=match result {
                Ok(data)=>data.data,
                Err(error) if eof(&error)=>break,
                Err(error) if resume.is_some() && lost(&error) => {
                    local.keep=true;kept(shared);
                    return Err(format!("{} The part received is kept; Try again continues it.", sentence(&error)));
                }
                Err(error)=>return Err(error.to_string())
            };
            if data.is_empty(){return Err("The server returned empty file data without EOF.".into());}
            local.file.as_mut().unwrap().write_all(&data).map_err(|e|format!("Cannot write the download: {e}"))?;
            offset=offset.checked_add(data.len() as u64).ok_or("File size overflow.")?;progress(shared,offset,incoming.size);
            if data.len()<READ_SIZE as usize {
                // A short read: the reads asked after it start at the wrong place, so ask again from here.
                reads=futures_util::stream::FuturesOrdered::new();asked=offset;
            }
        }
        if shared.stop.load(Ordering::SeqCst)||shared.cancel.load(Ordering::SeqCst){return Err("Download cancelled; the destination was preserved.".into());}
        if let Some(mtime)=incoming.mtime{let _=local.file.as_ref().unwrap().set_modified(UNIX_EPOCH+Duration::from_secs(u64::from(mtime)));}
        #[cfg(not(unix))] let _=incoming.mode;
        #[cfg(unix)] if let Some(mode)=incoming.mode {use std::os::unix::fs::PermissionsExt;local.file.as_ref().unwrap().set_permissions(std::fs::Permissions::from_mode(mode)).map_err(|e|e.to_string())?;}
        local.file.as_ref().unwrap().sync_all().map_err(|e|e.to_string())?;local.file.take();
        verify()?;
        local_destination(destination,overwrite)?;
        publish_local(&local.path,destination,overwrite)?;Ok(offset)
    }.await;
    let _ = tokio::time::timeout(Duration::from_millis(250), raw.close(handle)).await;
    result
}
/// Windows only accepts paths beyond MAX_PATH in this API in extended-length form.
#[cfg(windows)]
fn extended(path: &Path) -> std::ffi::OsString {
    use std::path::Component;
    let text = path.to_string_lossy().replace('/', "\\");
    if !path.is_absolute()
        || text.starts_with("\\\\?\\")
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return path.as_os_str().to_owned();
    }
    match text.strip_prefix("\\\\") {
        Some(unc) => format!("\\\\?\\UNC\\{unc}").into(),
        None => format!("\\\\?\\{text}").into(),
    }
}
pub(super) fn publish_local(temporary: &Path, destination: &Path, overwrite: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
        }
        let source: Vec<_> = extended(temporary).encode_wide().chain(Some(0)).collect();
        let target: Vec<_> = extended(destination).encode_wide().chain(Some(0)).collect();
        let flags = if overwrite { 1 } else { 0 };
        // Same-directory staging keeps this rename on the same volume; no copy fallback.
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), flags) } == 0 {
            return Err(format!(
                "Cannot finish the download: {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    #[cfg(not(windows))]
    {
        if overwrite {
            std::fs::rename(temporary, destination).map_err(|e| e.to_string())?;
        } else {
            publish_new(temporary, destination).map_err(|e| {
                format!("Cannot finish the download without replacing another file: {e}")
            })?;
        }
    }
    Ok(())
}
/// Gives a finished download its name, replacing nothing. A link does that in one step, but USB
/// sticks with FAT or exFAT and some network folders have no links.
#[cfg(not(windows))]
fn publish_new(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(temporary, destination) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
            take_name(temporary, destination)
        }
        done => done,
    }
}
/// The name is taken first, by an empty file that only a name not in use allows.
#[cfg(not(windows))]
fn take_name(temporary: &Path, destination: &Path) -> std::io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    std::fs::rename(temporary, destination).inspect_err(|_| {
        let _ = std::fs::remove_file(destination);
    })
}
/// Atomically replaces `destination`; callers have checked the server offers this extension.
pub(super) async fn replace_file(
    raw: &RawSftpSession,
    shared: &Shared,
    temporary: &str,
    destination: &str,
) -> Result<()> {
    let mut encoded = Vec::new();
    for path in [temporary, destination] {
        encoded.extend_from_slice(&(path.len() as u32).to_be_bytes());
        encoded.extend_from_slice(path.as_bytes());
    }
    match bounded(shared, raw.extended("posix-rename@openssh.com", encoded)).await? {
        Packet::Status(s) if s.status_code == StatusCode::Ok => Ok(()),
        Packet::Status(s) => Err(s.error_message),
        _ => Err("Invalid replacement response.".into()),
    }
}
/// With `resumable`, a part the connection broke off is kept on the server under its resume
/// name, and a later upload of the same unchanged file continues it.
#[allow(clippy::too_many_arguments)]
pub(super) async fn upload(
    raw: &RawSftpSession,
    shared: &Shared,
    replace: bool,
    local_path: PathBuf,
    remote: String,
    overwrite: bool,
    resumable: bool,
) -> Result<()> {
    let mut local = File::open(&local_path).map_err(|e| format!("Cannot open the upload: {e}"))?;
    let metadata = local.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Upload currently supports regular files.".into());
    }
    let previous = existing(raw, shared, &remote).await?;
    if previous.is_some() && !overwrite {
        return Err("The remote destination already exists. Confirm replacement or choose a different name.".into());
    }
    if let Some(attrs) = &previous {
        if attrs
            .permissions
            .is_some_and(|p| p & 0xf000 != 0x8000 && p & 0xf000 != 0)
        {
            return Err("The remote destination must be a regular file; links and folders are not replaced.".into());
        }
        if !replace {
            return Err(
                "This server does not support atomic replacement. Upload using a new filename."
                    .into(),
            );
        }
    }
    let parent = remote
        .rsplit_once('/')
        .map(|(p, _)| if p.is_empty() { "/" } else { p })
        .ok_or("Remote path has no parent.")?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .and_then(|v| u32::try_from(v.as_secs()).ok());
    // S3: an object appears only when complete, so it goes straight to its name.
    let direct = shared.direct_upload.load(Ordering::SeqCst);
    let whole = shared.whole_files.load(Ordering::SeqCst);
    let resume = mtime
        .filter(|_| resumable && !direct && !whole)
        .map(|mtime| {
            resume_name(
                &local_path.to_string_lossy(),
                &remote,
                metadata.len(),
                mtime,
            )
        });
    let temporary = if direct {
        remote.clone()
    } else {
        remote_join(parent, &resume.clone().unwrap_or_else(temporary_name))?
    };
    // A part from an earlier try of this same file continues; anything else by that name goes.
    let mut start = 0;
    if resume.is_some() {
        match existing(raw, shared, &temporary).await? {
            Some(attrs)
                if attrs.permissions.is_some_and(|p| p & 0xf000 == 0x8000)
                    && attrs.size.is_some_and(|size| size <= metadata.len()) =>
            {
                start = attrs.size.unwrap_or(0);
            }
            Some(_) => {
                bounded(shared, raw.remove(temporary.clone())).await?;
            }
            None => {}
        }
    }
    let flags = if direct {
        OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE
    } else if start > 0 {
        OpenFlags::WRITE
    } else {
        OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE
    };
    let handle = bounded(
        shared,
        raw.open(
            temporary.clone(),
            flags,
            FileAttributes {
                permissions: Some(0o600),
                ..FileAttributes::empty()
            },
        ),
    )
    .await?
    .handle;
    use std::io::Seek;
    local
        .seek(std::io::SeekFrom::Start(start))
        .map_err(|e| format!("Cannot continue the upload: {e}"))?;
    let mut keep = false;
    let copied: Result<()> = async {
        let mut offset = start;
        let mut buffer = vec![0u8; 32768];
        progress(shared, offset, Some(metadata.len()));
        loop {
            let count = local.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            let written = tokio::select! {
                _ = shared.cancelled() => return Err("Operation cancelled.".into()),
                value = tokio::time::timeout(
                    // A write can carry a whole part of a large object to the service.
                    Duration::from_secs(if direct { 900 } else { 20 }),
                    raw.write(handle.clone(), offset, buffer[..count].to_vec()),
                ) => value,
            };
            match written {
                Ok(Ok(_)) => {}
                Ok(Err(error)) if resume.is_some() && lost(&error) => {
                    keep = true;
                    return Err(format!(
                        "{} The part sent is kept; Try again continues it.",
                        sentence(&error)
                    ));
                }
                Ok(Err(error)) => return Err(error.to_string()),
                Err(_) if resume.is_some() => {
                    keep = true;
                    return Err(
                        "The SFTP server did not respond in time. The part sent is kept; Try again continues it."
                            .into(),
                    );
                }
                Err(_) => return Err("The SFTP server did not respond in time.".into()),
            }
            offset = offset
                .checked_add(count as u64)
                .ok_or("File size overflow.")?;
            progress(shared, offset, Some(metadata.len()));
        }
        if offset != metadata.len() {
            return Err(
                "The local file size changed during upload; the destination was preserved.".into(),
            );
        }
        Ok(())
    }
    .await;
    if direct && copied.is_err() {
        // Closing would finish the object from what was sent so far.
        let mut encoded = Vec::new();
        let named = handle.as_bytes();
        encoded.extend_from_slice(&(named.len() as u32).to_be_bytes());
        encoded.extend_from_slice(named);
        let _ = tokio::time::timeout(
            Duration::from_secs(30),
            raw.extended(s3::ABORT_UPLOAD, encoded),
        )
        .await;
        return copied;
    }
    let closed = tokio::time::timeout(
        if direct {
            Duration::from_secs(900)
        } else {
            Duration::from_millis(1000)
        },
        raw.close(handle),
    )
    .await
    .map_err(|_| "The upload handle did not close.".to_string())
    .and_then(|v| v.map(|_| ()).map_err(|e| e.to_string()));
    let result = async {
        copied?;
        closed?;
        if direct {
            return Ok(());
        }
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Upload cancelled; the destination was preserved.".into());
        }
        // Preserve existing permissions when replacing; new uploads start owner-only.
        let mode = previous
            .as_ref()
            .and_then(|a| a.permissions)
            .map(|p| p & 0o777)
            .unwrap_or(0o600);
        bounded(
            shared,
            raw.setstat(
                temporary.clone(),
                FileAttributes {
                    permissions: Some(mode),
                    mtime,
                    atime: mtime,
                    ..FileAttributes::empty()
                },
            ),
        )
        .await?;
        if previous.is_some() {
            replace_file(raw, shared, &temporary, &remote).await?;
        } else {
            bounded(shared, raw.rename(temporary.clone(), remote)).await?;
        }
        Ok(())
    }
    .await;
    if direct {
        return result;
    }
    if let Err(error) = result {
        if keep && !shared.cancel.load(Ordering::SeqCst) {
            kept(shared);
            return Err(error);
        }
        let removed =
            tokio::time::timeout(Duration::from_millis(500), raw.remove(temporary.clone())).await;
        return Err(if matches!(removed, Ok(Ok(_))) {
            error
        } else {
            format!("{error} Partial upload may remain at {temporary}")
        });
    }
    Ok(())
}
