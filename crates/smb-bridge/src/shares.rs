//! A Windows computer's file shares (SMB 2 and 3), served to the file connection as SFTP, so
//! the panel, transfer queue, editor and agent tools work on them unchanged. The SFTP server
//! runs inside LinXTerm, over an in-memory stream; nothing listens on a port.
//!
//! Paths are `/<share>/<folder>/<file>`. `/` lists the shares the server reports, or the share
//! the person named when the server does not report them.
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, Status,
    StatusCode, Version,
};
use russh_sftp::server::{Handler, StatusReply};
use smb::resource::{Directory, Resource, ResourceHandle};
use smb::{
    Client, ClientConfig, CreateDisposition, CreateOptions, FileAccessMask, FileAllInformation,
    FileAttributes as SmbAttributes, FileBasicInformation, FileCreateArgs,
    FileDirectoryInformation, FileDispositionInformation, FileEndOfFileInformation,
    FileRenameInformation, ReadAt, ShareAccessFlags, UncPath, WriteAt,
};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;

/// Open files and folders a client may hold at once.
const MOST_HANDLES: usize = 256;
/// Largest read answered at once.
const MOST_READ: u32 = 256 * 1024;
const PAGE: usize = 128;
/// Seconds between 1601, where Windows file times start, and 1970.
const WINDOWS_EPOCH: u64 = 11_644_473_600;

/// Where to sign in. The password stays in memory for this connection's shares only.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub share: Option<String>,
    pub username: String,
    pub password: String,
}

enum Opened {
    File(smb::File),
    Folder(Vec<File>),
}

pub struct Shares {
    client: Arc<Client>,
    server: String,
    username: String,
    password: String,
    address: std::net::SocketAddr,
    /// Shares listed at `/`: those the server reports, and any the person named.
    listed: Vec<String>,
    /// Whether the server has been asked for its list.
    asked: bool,
    connected: HashSet<String>,
    home: String,
    handles: HashMap<SftpHandle, Opened>,
    next: u64,
}

/// What an SMB status means to an SFTP client.
fn failure(error: smb::Error) -> StatusReply {
    let status = match &error {
        smb::Error::UnexpectedMessageStatus(status) => Some(*status),
        smb::Error::ReceivedErrorMessage(status, _) => Some(*status),
        _ => None,
    };
    match status {
        Some(0xC000_000F | 0xC000_0034 | 0xC000_003A | 0xC000_0033) => {
            StatusCode::NoSuchFile.with_message("No such file or folder.")
        }
        Some(0xC000_0022 | 0xC000_00BA) => {
            StatusCode::PermissionDenied.with_message("Access denied.")
        }
        Some(0xC000_0035) => StatusCode::Failure.with_message("The destination already exists."),
        Some(0xC000_0101) => StatusCode::Failure.with_message("The folder is not empty."),
        Some(0xC000_0043) => {
            StatusCode::Failure.with_message("The file is in use on the remote computer.")
        }
        Some(0xC000_00CC) => StatusCode::NoSuchFile.with_message("There is no such share."),
        _ => StatusCode::Failure.with_message(error.to_string()),
    }
}

/// Signing in failed, said in the person's terms.
pub fn sign_in_failure(error: &smb::Error) -> String {
    // Servers refuse a sign-in in an answer they do not sign. The library is right not to believe what such an
    // answer says, so this names what it most often is.
    if matches!(error, smb::Error::InvalidMessage(said) if said.contains("not signed")) {
        return "The remote computer refused the sign-in, most likely because it did not accept that account or password. Its answer was not signed, so nothing more is certain.".into();
    }
    let status = match error {
        smb::Error::UnexpectedMessageStatus(status) => Some(*status),
        smb::Error::ReceivedErrorMessage(status, _) => Some(*status),
        _ => None,
    };
    match status {
        Some(0xC000_006D) => "The remote computer did not accept that account or password.".into(),
        Some(0xC000_0072) => "That account is turned off on the remote computer.".into(),
        Some(0xC000_00CC) => "The remote computer has no share by that name.".into(),
        Some(0xC000_0022) => "That account may not use this share.".into(),
        _ => format!("The remote computer's file shares could not be reached: {error}"),
    }
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

fn folder_attributes() -> FileAttributes {
    let mut attrs = FileAttributes::empty();
    attrs.set_dir(true);
    attrs.permissions = Some(attrs.permissions.unwrap_or(0) | 0o755);
    attrs
}

fn unix_seconds(time: smb::binrw_util::file_time::FileTime) -> Option<u32> {
    let seconds = (*time / 10_000_000).checked_sub(WINDOWS_EPOCH)?;
    u32::try_from(seconds).ok()
}

fn file_time(seconds: u32) -> smb::binrw_util::file_time::FileTime {
    smb::binrw_util::file_time::FileTime::from((u64::from(seconds) + WINDOWS_EPOCH) * 10_000_000)
}

fn attributes(
    directory: bool,
    size: u64,
    modified: smb::binrw_util::file_time::FileTime,
    readonly: bool,
) -> FileAttributes {
    let mut attrs = if directory {
        folder_attributes()
    } else {
        let mut attrs = FileAttributes::empty();
        attrs.set_regular(true);
        attrs.permissions =
            Some(attrs.permissions.unwrap_or(0) | if readonly { 0o444 } else { 0o644 });
        attrs.size = Some(size);
        attrs
    };
    if let Some(mtime) = unix_seconds(modified) {
        attrs.mtime = Some(mtime);
        attrs.atime = Some(mtime);
    }
    attrs
}

fn handle_of(resource: &Resource) -> &ResourceHandle {
    match resource {
        Resource::File(file) => file,
        Resource::Directory(folder) => folder,
        Resource::Pipe(pipe) => pipe,
    }
}

/// `/a/./b/../c` as `/a/c`, relative paths taken from `home`, as the file helper does.
pub fn normalize(path: &str, home: &str) -> String {
    let full = if path.starts_with(['/', '\\']) {
        path.to_string()
    } else if path.is_empty() || path == "." {
        home.to_string()
    } else {
        format!("{}/{}", home.trim_end_matches('/'), path)
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

/// A normalized path's share and its path within the share, with Windows separators.
fn split(path: &str) -> Option<(&str, String)> {
    let rest = path.trim_start_matches('/');
    if rest.is_empty() {
        return None;
    }
    let (share, inner) = rest.split_once('/').unwrap_or((rest, ""));
    Some((share, inner.replace('/', "\\")))
}

fn string(data: &[u8], at: &mut usize) -> Option<String> {
    let length = u32::from_be_bytes(data.get(*at..*at + 4)?.try_into().ok()?) as usize;
    let text = data.get(*at + 4..*at + 4 + length)?;
    *at += 4 + length;
    String::from_utf8(text.to_vec()).ok()
}

impl Shares {
    /// Signs in, so that a wrong password is reported before the panel opens.
    pub async fn connect(target: Target) -> Result<Self, String> {
        let address = tokio::net::lookup_host((target.host.as_str(), target.port))
            .await
            .map_err(|e| format!("{} could not be found: {e}", target.host))?
            .next()
            .ok_or_else(|| format!("{} could not be found.", target.host))?;
        let client = Arc::new(Client::new(ClientConfig::default()));
        client
            .connect_to_address(&target.host, address)
            .await
            .map_err(|e| sign_in_failure(&e))?;
        let mut shares = Self {
            client,
            server: target.host,
            username: target.username,
            password: target.password,
            address,
            listed: Vec::new(),
            asked: false,
            connected: HashSet::new(),
            home: "/".into(),
            handles: HashMap::new(),
            next: 0,
        };
        match target.share.filter(|s| !s.is_empty()) {
            Some(share) => {
                if share.contains(['/', '\\']) {
                    return Err("Name the share alone, such as Users or C$.".into());
                }
                shares.join(&share).await.map_err(|e| sign_in_failure(&e))?;
                if !shares.listed.iter().any(|s| s.eq_ignore_ascii_case(&share)) {
                    shares.listed.push(share.clone());
                }
                shares.home = format!("/{share}");
            }
            None => {
                shares.ask_for_list().await;
                if shares.listed.is_empty() {
                    return Err("The remote computer did not list its shares. Name the share to open, such as Users or C$.".into());
                }
            }
        }
        shares.listed.sort_by_key(|s| s.to_lowercase());
        Ok(shares)
    }

    /// The server's own list of disk shares, asked once, on a connection of its own: some
    /// servers do not answer it, and a server that fails at it must not take this connection
    /// down with it.
    async fn ask_for_list(&mut self) {
        if self.asked {
            return;
        }
        self.asked = true;
        let client = Client::new(ClientConfig::default());
        let asked = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            client
                .connect_to_address(&self.server, self.address)
                .await?;
            client
                .ipc_connect(&self.server, &self.username, self.password.clone())
                .await?;
            client.list_shares(&self.server).await
        })
        .await;
        if let Ok(Ok(shares)) = asked {
            for share in shares {
                if share.share_type.kind() != smb_rpc::interface::ShareKind::Disk {
                    continue;
                }
                if let Some(name) = share.netname.as_ref() {
                    let name = name.to_string();
                    if !name.is_empty()
                        && !name.contains(['/', '\\'])
                        && !self.listed.iter().any(|s| s.eq_ignore_ascii_case(&name))
                    {
                        self.listed.push(name);
                    }
                }
            }
            self.listed.sort_by_key(|s| s.to_lowercase());
        }
        let _ = client.close().await;
    }

    async fn join(&mut self, share: &str) -> smb::Result<()> {
        if self.connected.contains(&share.to_lowercase()) {
            return Ok(());
        }
        let root = UncPath::from_str(&format!("//{}/{share}", self.server))?;
        self.client
            .share_connect(&root, &self.username, self.password.clone())
            .await?;
        self.connected.insert(share.to_lowercase());
        Ok(())
    }

    fn resolve(&self, remote: &str) -> Result<String, StatusReply> {
        if remote.contains('\0') {
            return Err(StatusCode::BadMessage.with_message("Paths cannot contain NUL."));
        }
        Ok(normalize(remote, &self.home))
    }

    /// The UNC path for a path inside a share, joining that share first.
    async fn unc(&mut self, remote: &str) -> Result<(String, UncPath), StatusReply> {
        let path = self.resolve(remote)?;
        let (share, inner) = split(&path).ok_or_else(|| {
            StatusCode::PermissionDenied.with_message("The list of shares cannot be changed.")
        })?;
        let share = share.to_string();
        self.join(&share).await.map_err(failure)?;
        let root = UncPath::from_str(&format!("//{}/{share}", self.server))
            .map_err(|e| StatusCode::BadMessage.with_message(e.to_string()))?;
        Ok((
            share,
            if inner.is_empty() {
                root
            } else {
                root.with_path(&inner)
            },
        ))
    }

    async fn open_resource(
        &mut self,
        remote: &str,
        args: FileCreateArgs,
    ) -> Result<Resource, StatusReply> {
        let (_, unc) = self.unc(remote).await?;
        // Other programs may keep the file open and go on reading and writing it, as a service does
        // with its log: the library itself would refuse them once LinXTerm asks to write.
        let shared = ShareAccessFlags::new()
            .with_read(true)
            .with_write(true)
            .with_delete(true);
        let args = args.with_share_access(shared);
        self.client.create_file(&unc, &args).await.map_err(failure)
    }

    fn keep(&mut self, opened: Opened) -> Result<SftpHandle, StatusReply> {
        if self.handles.len() >= MOST_HANDLES {
            return Err(StatusCode::Failure.with_message("Too many open files."));
        }
        self.next += 1;
        let handle = SftpHandle::from(self.next.to_string());
        self.handles.insert(handle.clone(), opened);
        Ok(handle)
    }

    async fn attributes_of(&mut self, remote: &str) -> Result<FileAttributes, StatusReply> {
        let path = self.resolve(remote)?;
        match split(&path) {
            None => return Ok(folder_attributes()),
            Some((_, inner)) if inner.is_empty() => {
                self.unc(&path).await?;
                return Ok(folder_attributes());
            }
            Some(_) => {}
        }
        let resource = self
            .open_resource(
                &path,
                FileCreateArgs::make_open_existing(
                    FileAccessMask::new().with_file_read_attributes(true),
                ),
            )
            .await?;
        let handle = handle_of(&resource);
        let info = handle.query_info::<FileAllInformation>().await;
        let _ = handle.close().await;
        let info = info.map_err(failure)?;
        Ok(attributes(
            bool::from(info.standard.directory),
            info.standard.end_of_file,
            info.basic.last_write_time,
            info.basic.file_attributes.readonly(),
        ))
    }

    async fn apply(&mut self, remote: &str, attrs: &FileAttributes) -> Result<(), StatusReply> {
        if attrs.size.is_none() && attrs.mtime.is_none() {
            // Permissions and owners have no meaning on a share; they are left as they are.
            return Ok(());
        }
        let resource = self
            .open_resource(
                remote,
                FileCreateArgs::make_open_existing(
                    FileAccessMask::new()
                        .with_file_write_attributes(true)
                        .with_file_write_data(true),
                ),
            )
            .await?;
        let result = set(handle_of(&resource), attrs).await;
        let _ = handle_of(&resource).close().await;
        result
    }

    async fn remove_path(&mut self, remote: &str, directory: bool) -> Result<(), StatusReply> {
        let mut args = FileCreateArgs::make_open_existing(FileAccessMask::new().with_delete(true));
        args.set_options(if directory {
            CreateOptions::new().with_directory_file(true)
        } else {
            CreateOptions::new().with_non_directory_file(true)
        });
        let resource = self.open_resource(remote, args).await?;
        let handle = handle_of(&resource);
        let result = handle.set_info(FileDispositionInformation::default()).await;
        let closed = handle.close().await;
        result.map_err(failure)?;
        closed.map_err(failure)
    }

    async fn rename_to(&mut self, from: &str, to: &str, replace: bool) -> Result<(), StatusReply> {
        let to = self.resolve(to)?;
        let (from_share, _) = self.unc(from).await?;
        let (to_share, inner) = split(&to).ok_or_else(|| {
            StatusCode::PermissionDenied.with_message("The list of shares cannot be changed.")
        })?;
        if !to_share.eq_ignore_ascii_case(&from_share) || inner.is_empty() {
            return Err(StatusCode::OpUnsupported.with_message("Files move within one share only."));
        }
        let resource = self
            .open_resource(
                from,
                FileCreateArgs::make_open_existing(FileAccessMask::new().with_delete(true)),
            )
            .await?;
        let handle = handle_of(&resource);
        let result = handle
            .set_info(FileRenameInformation {
                replace_if_exists: replace.into(),
                root_directory: 0,
                file_name: inner.as_str().into(),
            })
            .await;
        let closed = handle.close().await;
        result.map_err(failure)?;
        closed.map_err(failure)
    }
}

async fn set(handle: &ResourceHandle, attrs: &FileAttributes) -> Result<(), StatusReply> {
    if let Some(size) = attrs.size {
        handle
            .set_info(FileEndOfFileInformation { end_of_file: size })
            .await
            .map_err(failure)?;
    }
    if let Some(mtime) = attrs.mtime {
        // Zero leaves a time as it is.
        let zero = smb::binrw_util::file_time::FileTime::from(0);
        handle
            .set_info(FileBasicInformation {
                creation_time: zero,
                last_access_time: zero,
                last_write_time: file_time(mtime),
                change_time: zero,
                file_attributes: SmbAttributes::new(),
            })
            .await
            .map_err(failure)?;
    }
    Ok(())
}

impl Handler for Shares {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported.with_message("Windows file shares do not do this.")
    }

    async fn init(
        &mut self,
        version: u32,
        _: HashMap<String, String>,
    ) -> Result<Version, Self::Error> {
        if version < 3 {
            return Err(StatusCode::OpUnsupported.with_message("SFTP version 3 is required."));
        }
        let mut answer = Version::new();
        answer
            .extensions
            .insert("posix-rename@openssh.com".into(), "1".into());
        Ok(answer)
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        Ok(Name {
            id,
            files: vec![File::dummy(self.resolve(&path)?)],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        Ok(Attrs {
            id,
            attrs: self.attributes_of(&path).await?,
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        self.stat(id, path).await
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, Self::Error> {
        match self.handles.get(&handle) {
            Some(Opened::File(file)) => {
                let info = file
                    .query_info::<FileAllInformation>()
                    .await
                    .map_err(failure)?;
                Ok(Attrs {
                    id,
                    attrs: attributes(
                        false,
                        info.standard.end_of_file,
                        info.basic.last_write_time,
                        info.basic.file_attributes.readonly(),
                    ),
                })
            }
            Some(Opened::Folder(_)) => Ok(Attrs {
                id,
                attrs: folder_attributes(),
            }),
            None => Err(StatusCode::Failure.with_message("No such handle.")),
        }
    }

    async fn setstat(
        &mut self,
        id: u32,
        path: String,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        self.apply(&path, &attrs).await?;
        Ok(ok(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        match self.handles.get(&handle) {
            Some(Opened::File(file)) => {
                set(file, &attrs).await?;
                Ok(ok(id))
            }
            _ => Err(StatusCode::Failure.with_message("No such file handle.")),
        }
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let path = self.resolve(&path)?;
        let entries = if split(&path).is_none() {
            self.ask_for_list().await;
            self.listed
                .iter()
                .map(|share| File::new(share.clone(), folder_attributes()))
                .collect()
        } else {
            let resource = self
                .open_resource(
                    &path,
                    FileCreateArgs::make_open_existing(
                        FileAccessMask::new()
                            .with_file_read_data(true)
                            .with_file_read_attributes(true),
                    ),
                )
                .await?;
            let Resource::Directory(folder) = resource else {
                let _ = handle_of(&resource).close().await;
                return Err(StatusCode::Failure.with_message("That is not a folder."));
            };
            let folder = Arc::new(folder);
            let listing = async {
                use futures_util::StreamExt;
                let mut entries = Vec::new();
                let mut stream = Directory::query::<FileDirectoryInformation>(&folder, "*").await?;
                while let Some(entry) = stream.next().await {
                    let entry = entry?;
                    let name = entry.file_name.to_string();
                    if name == "." || name == ".." {
                        continue;
                    }
                    entries.push(File::new(
                        name,
                        attributes(
                            entry.file_attributes.directory(),
                            entry.end_of_file,
                            entry.last_write_time,
                            entry.file_attributes.readonly(),
                        ),
                    ));
                }
                smb::Result::Ok(entries)
            }
            .await;
            let _ = folder.close().await;
            listing.map_err(failure)?
        };
        let handle = self.keep(Opened::Folder(entries))?;
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        match self.handles.get_mut(&handle) {
            Some(Opened::Folder(entries)) if entries.is_empty() => Err(StatusCode::Eof.into()),
            Some(Opened::Folder(entries)) => {
                let page = entries.drain(..entries.len().min(PAGE)).collect();
                Ok(Name { id, files: page })
            }
            _ => Err(StatusCode::Failure.with_message("No such folder handle.")),
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        pflags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let write = pflags.contains(OpenFlags::WRITE) || pflags.contains(OpenFlags::APPEND);
        let create = pflags.contains(OpenFlags::CREATE);
        let truncate = pflags.contains(OpenFlags::TRUNCATE);
        let disposition = match (create, pflags.contains(OpenFlags::EXCLUDE), truncate) {
            (true, true, _) => CreateDisposition::Create,
            (true, false, true) => CreateDisposition::OverwriteIf,
            (true, false, false) => CreateDisposition::OpenIf,
            (false, _, true) => CreateDisposition::Overwrite,
            (false, _, false) => CreateDisposition::Open,
        };
        let mut access = FileAccessMask::new().with_file_read_attributes(true);
        if pflags.contains(OpenFlags::READ) {
            access = access.with_file_read_data(true);
        }
        if write {
            access = access
                .with_file_write_data(true)
                .with_file_append_data(true)
                .with_file_write_attributes(true);
        }
        let args = FileCreateArgs::make_open_existing(access)
            .with_disposition(disposition)
            .with_attributes(SmbAttributes::new())
            .with_options(CreateOptions::new().with_non_directory_file(true));
        let resource = self.open_resource(&filename, args).await?;
        let Resource::File(file) = resource else {
            let _ = handle_of(&resource).close().await;
            return Err(StatusCode::Failure.with_message("That is not a file."));
        };
        let handle = self.keep(Opened::File(file))?;
        Ok(Handle { id, handle })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let Some(Opened::File(file)) = self.handles.get(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        let mut data = vec![0u8; len.min(MOST_READ) as usize];
        let mut filled = 0;
        while filled < data.len() {
            match file
                .read_at(&mut data[filled..], offset + filled as u64)
                .await
                .map_err(failure)?
            {
                0 => break,
                count => filled += count,
            }
        }
        if filled == 0 {
            return Err(StatusCode::Eof.into());
        }
        data.truncate(filled);
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, Self::Error> {
        let Some(Opened::File(file)) = self.handles.get(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        let mut written = 0;
        while written < data.len() {
            match file
                .write_at(&data[written..], offset + written as u64)
                .await
                .map_err(failure)?
            {
                0 => return Err(StatusCode::Failure.with_message("The share stopped taking data.")),
                count => written += count,
            }
        }
        Ok(ok(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        match self.handles.remove(&handle) {
            Some(Opened::File(file)) => file.close().await.map(|_| ok(id)).map_err(failure),
            Some(Opened::Folder(_)) => Ok(ok(id)),
            None => Err(StatusCode::Failure.with_message("No such handle.")),
        }
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        self.remove_path(&filename, false).await?;
        Ok(ok(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _: FileAttributes,
    ) -> Result<Status, Self::Error> {
        let args = FileCreateArgs::make_create_new(
            SmbAttributes::new().with_directory(true),
            CreateOptions::new().with_directory_file(true),
        );
        let resource = self.open_resource(&path, args).await?;
        handle_of(&resource).close().await.map_err(failure)?;
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        self.remove_path(&path, true).await?;
        Ok(ok(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: String,
        newpath: String,
    ) -> Result<Status, Self::Error> {
        self.rename_to(&oldpath, &newpath, false).await?;
        Ok(ok(id))
    }

    async fn extended(
        &mut self,
        id: u32,
        request: String,
        data: Vec<u8>,
    ) -> Result<Packet, Self::Error> {
        if request != "posix-rename@openssh.com" {
            return Err(self.unimplemented());
        }
        let mut at = 0;
        let (Some(from), Some(to)) = (string(&data, &mut at), string(&data, &mut at)) else {
            return Err(StatusCode::BadMessage.with_message("A rename needs two paths."));
        };
        self.rename_to(&from, &to, true).await?;
        Ok(Packet::Status(ok(id)))
    }
}
