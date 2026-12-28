//! Owned SFTP connections shared by the desktop and agent adapters. No shell commands.
mod attributes;
mod batch;
pub mod compare;
pub mod disk;
pub mod edit;
mod fetch;
mod folder;
mod forward;
pub(crate) mod ftp;
mod ftp_wire;
mod known_hosts;
mod monitor;
mod remove;
mod s3;
mod scp;
mod server_copy;
mod shares;
pub use attributes::{Account, AttributesSummary};
pub use batch::{validate_upload_sources, ConflictChoice, ConflictPolicy, TransferConflict};
pub use edit::{EditInfo, EditResult, Encoding, LineEnding, RemoteText, MAX_TEXT_BYTES};
pub use forward::{Forward, ForwardSpec, MAX_FORWARDS};
pub use remove::RemovalSummary;
pub use server_copy::CopyTarget;
pub use shares::ShareTarget;
pub mod queue;
mod sudo;
mod transfer;
mod transport;
use crate::{Session, Settings};
use russh_sftp::{
    client::RawSftpSession,
    protocol::{FileAttributes, StatusCode},
};
use serde::{Deserialize, Serialize};
use std::{
    future::Future,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, Notify};
use zeroize::Zeroizing;
pub fn jump_endpoint(value: &str, user: &str) -> Result<(String, String, u16)> {
    transport::parse_jump(value, user)
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
type Result<T> = std::result::Result<T, String>;
const MAX_ENTRIES: usize = 10000;
/// When the SSH connection under a file connection has ended. It cannot tell the server closing it from
/// the network going away: in both the keep-alives get no answer. A dropped network was reported as the
/// server closing it.
const CONNECTION_ENDED: &str =
    "The connection to the server ended: the server closed it or stopped answering (check the network). Reconnect to continue.";
fn permission_text(mode: u32) -> String {
    let mut value = String::from(match mode & 0xf000 {
        0x4000 => "d",
        0xa000 => "l",
        _ => "-",
    });
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 7;
        value.push(if bits & 4 != 0 { 'r' } else { '-' });
        value.push(if bits & 2 != 0 { 'w' } else { '-' });
        value.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    for (bit, index, on, off) in [
        (0o4000, 3, 's', 'S'),
        (0o2000, 6, 's', 'S'),
        (0o1000, 9, 't', 'T'),
    ] {
        if mode & bit != 0 {
            let c = if value.as_bytes()[index] == b'x' {
                on
            } else {
                off
            };
            value.replace_range(index..index + 1, &c.to_string());
        }
    }
    value
}

#[derive(Clone, Serialize, Default)]
pub struct Entry {
    pub name: String,
    pub kind: String,
    pub size: Option<u64>,
    pub modified: Option<u32>,
    pub permissions: String,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
}
#[derive(Clone, Serialize)]
pub struct Challenge {
    pub id: u64,
    pub kind: String,
    pub prompt: String,
    pub host: String,
    pub fingerprint: String,
    pub echo: bool,
}
#[derive(Clone, Serialize, Default)]
pub struct Job {
    pub id: u64,
    pub operation: String,
    pub state: String,
    pub message: String,
    pub transferred: u64,
    pub total: Option<u64>,
    pub transferred_text: String,
    pub total_text: Option<String>,
    pub batch: bool,
    pub item_name: String,
    pub item_index: u64,
    pub item_count: u64,
    pub completed: u64,
    pub skipped: u64,
    pub skipped_bytes: u64,
    /// Remote items a folder download deliberately did not copy, with a bounded sample.
    pub not_copied: u64,
    pub not_copied_items: Vec<String>,
    pub file_transferred: u64,
    pub file_total: Option<u64>,
    /// Set by remove_preview and remove_tree: what the selection contains.
    pub removal: Option<RemovalSummary>,
    /// Set by attributes_preview: the selection's permissions, owner and group.
    pub attributes: Option<AttributesSummary>,
    /// Set by read_text and write_text; the text itself is fetched separately.
    pub edit: Option<EditInfo>,
    /// The connection broke off a single-file transfer whose part was kept: trying it again
    /// continues from there.
    pub interrupted: bool,
    #[serde(skip)]
    bytes_completed: u64,
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    /// What a folder chooser asked to see, which is not what the file panel is showing.
    #[serde(skip)]
    pub folder_view: Option<FolderView>,
    pub monitoring: crate::monitoring::Snapshot,
    pub follow_folder: bool,
    pub terminal_folder: Option<String>,
    pub folder_status: String,
    pub phase: String,
    pub message: String,
    pub path: String,
    pub home: String,
    pub entries: Vec<Entry>,
    pub challenge: Option<Challenge>,
    pub conflict: Option<TransferConflict>,
    pub job: Job,
    /// Survives a later job replacing `job`, so the transfer queue cannot miss a result.
    #[serde(skip)]
    pub last_transfer: Option<Job>,
    /// Survives a later job replacing `job`, so an editor window cannot miss its result.
    pub last_edit: Option<EditResult>,
    /// The last few edit results, so that several editor tabs on one connection each find their own.
    pub recent_edits: Vec<EditResult>,
    /// The last few delete previews and deletes, and permission changes, as they ended. A panel
    /// finds its own here when a later job, such as a listing another panel on the same connection
    /// asked for, replaced `job`.
    pub recent_removals: Vec<Job>,
    pub forwards: Vec<Forward>,
    pub username: String,
    pub host: String,
    pub replace_supported: bool,
    /// The file helper in a Windows remote desktop can type text there.
    pub typing_supported: bool,
    /// The file helper in a Windows remote desktop can read its controls and act on one.
    pub controls_supported: bool,
    /// The file helper in a Windows remote desktop can say what that computer is doing.
    pub monitor_supported: bool,
    /// This connection's file server runs through sudo, and everything it does is done as root.
    pub as_root: bool,
    /// The server has no SFTP, and files go by SCP and shell commands instead.
    pub by_scp: bool,
}
/// The folders inside one folder. Links are included, because many of them lead to folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderView {
    pub path: String,
    pub folders: Vec<String>,
}
impl FolderView {
    pub(crate) fn of(path: String, entries: &[Entry]) -> Self {
        Self {
            path,
            folders: entries
                .iter()
                .filter(|e| matches!(e.kind.as_str(), "directory" | "link"))
                .map(|e| e.name.clone())
                .collect(),
        }
    }
}
struct Inner {
    snapshot: Snapshot,
    response: Option<oneshot::Sender<Zeroizing<String>>>,
    transfer_response: Option<oneshot::Sender<(ConflictChoice, bool)>>,
    /// The latest opened text, kept out of the frequently copied snapshot.
    /// Opened texts waiting to be fetched, newest last, each by its job.
    texts: Vec<Arc<RemoteText>>,
    /// Folder trees listed for comparing, waiting to be fetched, by job.
    trees: Vec<Arc<compare::Tree>>,
    /// Disk use measured by the connected system, waiting to be fetched, by job.
    disk_scans: Vec<Arc<disk::DiskScan>>,
    /// The helper's answer to a request for the remote desktop's controls, by its job.
    controls_answer: Option<(u64, String)>,
    folder_sequence: u64,
    folder_host: Option<String>,
    /// The server's host key as it was checked, "type base64", for telling another server.
    host_key: Option<String>,
}
pub(super) struct Shared {
    inner: Mutex<Inner>,
    stop: AtomicBool,
    cancel: AtomicBool,
    /// An object appears only when it is complete, so uploads need no temporary name.
    direct_upload: AtomicBool,
    /// Uploads cannot continue a part: SCP sends whole files only.
    whole_files: AtomicBool,
    wake: Notify,
    credentials: Option<Arc<crate::credentials::Cache>>,
    monitor_generation: AtomicU64,
    monitor_changed: Notify,
    forward_incoming: mpsc::UnboundedSender<forward::Incoming>,
}
impl Shared {
    fn update(&self, change: impl FnOnce(&mut Snapshot)) {
        change(&mut self.inner.lock().unwrap().snapshot);
    }
    async fn cancelled(&self) {
        loop {
            let notified = self.wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.stop.load(Ordering::SeqCst) || self.cancel.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
    async fn prompt(
        &self,
        kind: &str,
        host: &str,
        prompt: &str,
        fingerprint: &str,
        echo: bool,
    ) -> Result<Zeroizing<String>> {
        let (tx, rx) = oneshot::channel();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.snapshot.phase = "authentication".into();
            inner.snapshot.message = prompt.chars().take(4096).collect();
            inner.snapshot.challenge = Some(Challenge {
                id: NEXT_ID.fetch_add(1, Ordering::SeqCst),
                kind: kind.into(),
                host: host.into(),
                prompt: prompt.chars().take(4096).collect(),
                fingerprint: fingerprint.into(),
                echo,
            });
            inner.response = Some(tx);
        }
        let result = tokio::select! {
            _=self.cancelled()=>Err("Connection cancelled.".into()),
            result=tokio::time::timeout(Duration::from_secs(180),rx)=>result.map_err(|_| "Sign-in timed out.")?.map_err(|_| "Sign-in cancelled.".into()),
        };
        {
            let mut inner = self.inner.lock().unwrap();
            inner.response = None;
            inner.snapshot.challenge = None;
            inner.snapshot.phase = "connecting".into();
        }
        result
    }
}
async fn bounded<T, E: std::fmt::Display>(
    shared: &Shared,
    future: impl Future<Output = std::result::Result<T, E>>,
) -> Result<T> {
    tokio::select! {
        _=shared.cancelled()=>Err("Operation cancelled.".into()),
        value=tokio::time::timeout(Duration::from_secs(20),future)=>value.map_err(|_| "The SFTP server did not respond in time.".to_string())?.map_err(|e|e.to_string()),
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    /// The connected system downloads a web address itself. Only ever from a person's choice.
    FetchRemote {
        url: String,
        folder: String,
        name: String,
    },
    /// The server copies these itself: into `destination` on the same server with cp, or to
    /// another server with its own scp when `to` names one. Only a person's choice starts it.
    ServerCopy {
        sources: Vec<String>,
        destination: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<CopyTarget>,
    },
    /// The folders in a folder, for choosing one. The file panel stays where it is.
    ListFolders {
        path: String,
    },
    List {
        path: String,
    },
    /// Everything below a folder, for comparing it with another; fetch it with `remote_tree`.
    Tree {
        path: String,
    },
    /// Where the disk space under a folder goes, measured by the connected system over SSH;
    /// fetch it with `disk_scan`.
    DiskUsage {
        path: String,
    },
    Upload {
        local: PathBuf,
        remote: String,
        #[serde(default)]
        overwrite: bool,
    },
    UploadBatch {
        locals: Vec<PathBuf>,
        remote: String,
        #[serde(default)]
        conflicts: ConflictPolicy,
        /// Upload what links point to, instead of refusing them.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_links: bool,
    },
    Download {
        remote: String,
        local: PathBuf,
        #[serde(default)]
        overwrite: bool,
    },
    /// Copies the remote folder into a new or existing subfolder of `local`.
    DownloadFolder {
        remote: String,
        local: PathBuf,
        #[serde(default)]
        conflicts: ConflictPolicy,
        /// Copy what remote links point to, instead of leaving them out.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_links: bool,
    },
    /// Copies selected remote files and folders side by side into `local`.
    DownloadBatch {
        remotes: Vec<String>,
        local: PathBuf,
        #[serde(default)]
        conflicts: ConflictPolicy,
        /// Copy what remote links point to, instead of leaving them out.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_links: bool,
    },
    Mkdir {
        path: String,
    },
    /// Types text in the remote desktop through its file helper, for characters the RDP keyboard
    /// layout has no key for. Only an agent's or a person's desktop input asks for it.
    TypeText {
        text: String,
    },
    /// Reads the controls of the remote desktop through its file helper (`read`), or acts on one of
    /// them: the request is the helper's own, as JSON. Only an agent's desktop tools ask for it.
    Controls {
        read: bool,
        request: String,
    },
    Rename {
        path: String,
        destination: String,
    },
    Remove {
        path: String,
        directory: bool,
    },
    /// Counts what deleting these paths would remove and issues the matching `confirm`.
    RemovePreview {
        paths: Vec<String>,
    },
    /// Deletes the previewed items recursively; refused if the tree no longer matches.
    RemoveTree {
        paths: Vec<String>,
        confirm: String,
    },
    /// Reads the selection's permissions, owner and group, and with `recursive` everything inside
    /// it, with the server's user and group names, and issues the matching `confirm`.
    AttributesPreview {
        paths: Vec<String>,
        #[serde(default)]
        recursive: bool,
    },
    /// Changes the previewed items' permissions, owner or group; refused if they no longer match.
    /// Inside the selected folders, `files` and `folders` say which take the new permissions.
    SetAttributes {
        paths: Vec<String>,
        #[serde(default)]
        recursive: bool,
        #[serde(default)]
        mode: Option<u32>,
        #[serde(default)]
        owner: Option<u32>,
        #[serde(default)]
        group: Option<u32>,
        #[serde(default)]
        files: bool,
        #[serde(default)]
        folders: bool,
        confirm: String,
    },
    /// Opens a UTF-8 text file up to 4 MiB; fetch it with `remote_text` afterwards.
    ReadText {
        path: String,
        /// Reads it as this encoding instead of working one out.
        #[serde(default)]
        encoding: Option<edit::Encoding>,
    },
    /// Saves text in a staged replacement. `version` comes from `read_text`; without one
    /// the file must not exist yet. `force` skips only the changed-on-server check.
    WriteText {
        path: String,
        text: String,
        #[serde(default)]
        line_ending: LineEnding,
        #[serde(default)]
        bom: bool,
        #[serde(default)]
        encoding: edit::Encoding,
        #[serde(default)]
        version: Option<String>,
        #[serde(default)]
        force: bool,
    },
}
impl Operation {
    fn name(&self) -> &str {
        match self {
            Self::FetchRemote { .. } => "fetch_remote",
            Self::ServerCopy { .. } => "server_copy",
            Self::List { .. } => "list",
            Self::ListFolders { .. } => "list_folders",
            Self::Tree { .. } => "tree",
            Self::DiskUsage { .. } => "disk_usage",
            Self::Upload { .. } => "upload",
            Self::UploadBatch { .. } => "upload_batch",
            Self::Download { .. } => "download",
            Self::DownloadFolder { .. } => "download_folder",
            Self::DownloadBatch { .. } => "download_batch",
            Self::RemovePreview { .. } => "remove_preview",
            Self::RemoveTree { .. } => "remove_tree",
            Self::AttributesPreview { .. } => "attributes_preview",
            Self::SetAttributes { .. } => "set_attributes",
            Self::ReadText { .. } => "read_text",
            Self::WriteText { .. } => "write_text",
            Self::Mkdir { .. } => "mkdir",
            Self::TypeText { .. } => "type_text",
            Self::Controls { .. } => "controls",
            Self::Rename { .. } => "rename",
            Self::Remove { .. } => "remove",
        }
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::FetchRemote { folder, .. } => valid_path(folder)?,
            Self::ServerCopy {
                sources,
                destination,
                to,
            } => {
                valid_selection(sources)?;
                valid_path(destination)?;
                if sources.len() > 256
                    || !destination.starts_with('/')
                    || sources.iter().any(|s| !s.starts_with('/'))
                {
                    return Err("Choose 1–256 items by their full paths on the server.".into());
                }
                if let Some(to) = to {
                    to.validate()?;
                }
            }
            Self::List { path }
            | Self::ListFolders { path }
            | Self::Tree { path }
            | Self::DiskUsage { path }
            | Self::Mkdir { path }
            | Self::Remove { path, .. }
            | Self::ReadText { path, .. } => valid_path(path)?,
            Self::WriteText { path, text, .. } => {
                valid_path(path)?;
                if text.len() as u64 > MAX_TEXT_BYTES {
                    return Err(
                        "The editor handles text files up to 4 MiB. Upload larger files instead."
                            .into(),
                    );
                }
            }
            Self::Rename { path, destination } => {
                valid_path(path)?;
                valid_path(destination)?;
            }
            Self::TypeText { text } => {
                if text.is_empty() || text.chars().count() > linxterm_files::MOST_TYPED {
                    return Err("Type from 1 to 4096 characters at once.".into());
                }
            }
            Self::Controls { request, .. } => {
                if request.is_empty() || request.len() > 32 * 1024 {
                    return Err("The request for the controls is too long.".into());
                }
            }
            Self::UploadBatch { locals, remote, .. } => {
                valid_path(remote)?;
                if locals.is_empty()
                    || locals.len() > 256
                    || locals
                        .iter()
                        .any(|p| !p.is_absolute() || p.file_name().is_none())
                {
                    return Err("Choose 1–256 absolute local file/folder paths.".into());
                }
            }
            Self::DownloadFolder { local, remote, .. } => {
                valid_path(remote)?;
                if !local.is_absolute() {
                    return Err("Choose an absolute local destination folder.".into());
                }
            }
            Self::DownloadBatch { local, remotes, .. } => {
                valid_selection(remotes)?;
                if !local.is_absolute() {
                    return Err("Choose an absolute local destination folder.".into());
                }
            }
            Self::RemovePreview { paths } => valid_selection(paths)?,
            Self::AttributesPreview { paths, .. } => valid_selection(paths)?,
            Self::SetAttributes {
                paths,
                mode,
                owner,
                group,
                files,
                folders,
                confirm,
                ..
            } => {
                valid_selection(paths)?;
                attributes::valid_change(*mode, *files, *folders, *owner, *group)?;
                if confirm.is_empty() || confirm.len() > 64 {
                    return Err("Read the items first and pass its confirm value.".into());
                }
            }
            Self::RemoveTree { paths, confirm } => {
                valid_selection(paths)?;
                if confirm.is_empty() || confirm.len() > 64 {
                    return Err("Preview the items first and pass its confirm value.".into());
                }
            }
            Self::Upload { local, remote, .. } | Self::Download { local, remote, .. } => {
                valid_path(remote)?;
                if !local.is_absolute() || local.file_name().is_none() {
                    return Err("Choose an absolute local file path.".into());
                }
            }
        }
        Ok(())
    }
}
fn valid_path(path: &str) -> Result<()> {
    if path.is_empty() || path.len() > 8192 || path.contains('\0') {
        Err("Remote path must contain 1–8192 bytes and no NUL.".into())
    } else {
        Ok(())
    }
}
fn valid_selection(paths: &[String]) -> Result<()> {
    if paths.is_empty() || paths.len() > MAX_ENTRIES {
        return Err("Select 1–10,000 remote items.".into());
    }
    paths.iter().try_for_each(|path| valid_path(path))
}
pub fn remote_join(directory: &str, name: &str) -> Result<String> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err("Enter a single file or folder name.".into());
    }
    let path = format!("{}/{}", directory.trim_end_matches('/'), name);
    valid_path(&path)?;
    Ok(path)
}
fn resolve_all(directory: &str, paths: &[String]) -> Result<Vec<String>> {
    paths.iter().map(|path| resolve(directory, path)).collect()
}
fn resolve(directory: &str, path: &str) -> Result<String> {
    valid_path(path)?;
    let value = if path.starts_with('/') {
        path.into()
    } else {
        format!("{}/{}", directory.trim_end_matches('/'), path)
    };
    valid_path(&value)?;
    Ok(value)
}

pub struct SftpConnection {
    /// FTP has files and nothing else: no tunnels, monitoring or following a terminal.
    files_only: bool,
    shared: Arc<Shared>,
    commands: mpsc::Sender<Operation>,
    forward_commands: mpsc::UnboundedSender<forward::Command>,
    worker: Option<JoinHandle<()>>,
}
impl SftpConnection {
    pub fn connect(session: Session, known_hosts: Option<PathBuf>) -> Result<Self> {
        Self::connect_with_credentials(session, known_hosts, None)
    }
    pub fn connect_with_credentials(
        session: Session,
        known_hosts: Option<PathBuf>,
        credentials: Option<Arc<crate::credentials::Cache>>,
    ) -> Result<Self> {
        Self::connect_as(session, known_hosts, credentials, false)
    }
    /// `as_root` is only for a person's explicit request in the GUI. Agents never reach it.
    pub fn connect_as(
        session: Session,
        known_hosts: Option<PathBuf>,
        credentials: Option<Arc<crate::credentials::Cache>>,
        as_root: bool,
    ) -> Result<Self> {
        Self::start(session, known_hosts, credentials, as_root, None)
    }
    /// An FTP or FTPS connection whose conversation with the server goes to `log`.
    pub fn connect_ftp(
        session: Session,
        log: std::sync::mpsc::SyncSender<Vec<u8>>,
    ) -> Result<Self> {
        Self::start(session, None, None, false, Some(log))
    }
    fn start(
        session: Session,
        known_hosts: Option<PathBuf>,
        credentials: Option<Arc<crate::credentials::Cache>>,
        as_root: bool,
        log: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    ) -> Result<Self> {
        session.validate()?;
        session.routed()?;
        let session = session.for_files();
        let files_only = matches!(
            session.settings,
            Settings::Ftp { .. } | Settings::File { .. } | Settings::S3 { .. }
        );
        if files_only && as_root {
            return Err("Browsing as root is for SSH sessions.".into());
        }
        let username = match &session.settings {
            Settings::Ssh { username, .. } if username.is_empty() => {
                std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
            }
            Settings::Ssh { username, .. } => username.clone(),
            Settings::Ftp { username, .. } if username.is_empty() => "anonymous".to_string(),
            Settings::Ftp { username, .. } => username.clone(),
            Settings::S3 { access_key, .. } => access_key.clone(),
            Settings::File { .. } => {
                let name = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" })
                    .unwrap_or_default();
                if name.is_empty() {
                    "local".to_string()
                } else {
                    name
                }
            }
            _ => return Err("File connections need an SSH or FTP session.".into()),
        };
        if username.len() > 256 {
            return Err("SFTP username must be at most 256 bytes.".into());
        }
        if let Settings::Ssh {
            identity_file: Some(path),
            ..
        } = &session.settings
        {
            if path.len() > 8192 {
                return Err("SFTP identity path exceeds 8192 bytes.".into());
            }
        }
        if username.is_empty() {
            return Err("Set a username in the SSH session before opening SFTP.".into());
        }
        let message = if matches!(session.settings, Settings::File { .. }) {
            "Opening this computer's files…"
        } else if matches!(session.settings, Settings::S3 { .. }) {
            "Connecting to S3…"
        } else if files_only {
            "Connecting FTP…"
        } else {
            "Connecting SFTP…"
        };
        let (shared, forward_commands, forward_receiver, incoming_receiver) =
            Self::shared(username, session.host.clone(), message, credentials);
        Self::launch(
            shared,
            files_only,
            forward_commands,
            move |owner, receiver| async move {
                if files_only {
                    drop((forward_receiver, incoming_receiver));
                    match &session.settings {
                        Settings::File { folder } => {
                            local_run(folder.clone(), owner, receiver).await
                        }
                        Settings::S3 { .. } => s3::run(session, owner, receiver, log).await,
                        _ => ftp::run(session, owner, receiver, log).await,
                    }
                } else {
                    run(
                        session,
                        known_hosts,
                        owner,
                        receiver,
                        forward_receiver,
                        incoming_receiver,
                        as_root,
                    )
                    .await
                }
            },
        )
    }
    /// Files on a Windows computer reached by RDP, through the LinXTerm file helper running
    /// there. `link` is the helper session that has just said hello on the tab's channel. Like
    /// FTP, it has files only: no tunnels, monitoring or following a terminal.
    pub fn connect_channel(host: &str, username: &str, link: linxterm_files::Link) -> Result<Self> {
        if host.is_empty() || host.len() > 255 || username.len() > 256 {
            return Err("Name the RDP host and user for the file helper.".into());
        }
        let (shared, forward_commands, forward_receiver, incoming_receiver) = Self::shared(
            username.to_string(),
            host.to_string(),
            "Connecting to the file helper…",
            None,
        );
        Self::launch(
            shared,
            true,
            forward_commands,
            move |owner, receiver| async move {
                drop((forward_receiver, incoming_receiver));
                channel_run(link, owner, receiver).await
            },
        )
    }
    /// Files on a Windows computer's shares (SMB), signed in as the account given, through
    /// LinXTerm's file share bridge, `program`: a separate program speaking SFTP on its standard
    /// input and output. The password reaches it on standard input, never its command line.
    /// Like FTP, it has files only.
    pub fn connect_smb(target: ShareTarget, program: PathBuf) -> Result<Self> {
        if target.host.is_empty() || target.host.len() > 255 || target.port == 0 {
            return Err("Name the remote computer and the port for its file shares.".into());
        }
        if target.username.is_empty() || target.username.len() > 256 || target.password.len() > 1024
        {
            return Err(
                "Enter the account and password for the remote computer's file shares.".into(),
            );
        }
        if target
            .username
            .chars()
            .chain(target.host.chars())
            .chain(target.share.iter().flat_map(|s| s.chars()))
            .any(char::is_control)
        {
            return Err(
                "The computer, account and share cannot contain control characters.".into(),
            );
        }
        let (shared, forward_commands, forward_receiver, incoming_receiver) = Self::shared(
            target.username.clone(),
            target.host.clone(),
            "Connecting to the remote computer's file shares…",
            None,
        );
        Self::launch(
            shared,
            true,
            forward_commands,
            move |owner, receiver| async move {
                drop((forward_receiver, incoming_receiver));
                let (stream, mut child) = shares::start(&program, &target).await?;
                let result = stream_run(
                    stream,
                    std::future::pending::<String>(),
                    "LinXTerm's file share bridge",
                    "Connected to the remote computer's file shares.",
                    owner,
                    receiver,
                )
                .await;
                let _ = child.kill().await;
                result
            },
        )
    }
    #[allow(clippy::type_complexity)]
    fn shared(
        username: String,
        host: String,
        message: &str,
        credentials: Option<Arc<crate::credentials::Cache>>,
    ) -> (
        Arc<Shared>,
        mpsc::UnboundedSender<forward::Command>,
        mpsc::UnboundedReceiver<forward::Command>,
        mpsc::UnboundedReceiver<forward::Incoming>,
    ) {
        let (forward_commands, forward_receiver) = mpsc::unbounded_channel();
        let (forward_incoming, incoming_receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            forward_incoming,
            inner: Mutex::new(Inner {
                snapshot: Snapshot {
                    folder_view: None,
                    monitoring: Default::default(),
                    follow_folder: false,
                    terminal_folder: None,
                    folder_status: "Folder following is off.".into(),
                    phase: "connecting".into(),
                    message: message.into(),
                    path: String::new(),
                    home: String::new(),
                    entries: vec![],
                    challenge: None,
                    conflict: None,
                    job: Job::default(),
                    last_transfer: None,
                    last_edit: None,
                    recent_edits: Vec::new(),
                    recent_removals: Vec::new(),
                    forwards: vec![],
                    username,
                    host,
                    replace_supported: false,
                    typing_supported: false,
                    controls_supported: false,
                    monitor_supported: false,
                    as_root: false,
                    by_scp: false,
                },
                response: None,
                transfer_response: None,
                texts: Vec::new(),
                trees: Vec::new(),
                disk_scans: Vec::new(),
                controls_answer: None,
                folder_sequence: 0,
                folder_host: None,
                host_key: None,
            }),
            stop: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            direct_upload: AtomicBool::new(false),
            whole_files: AtomicBool::new(false),
            wake: Notify::new(),
            credentials,
            monitor_generation: AtomicU64::new(0),
            monitor_changed: Notify::new(),
        });
        (
            shared,
            forward_commands,
            forward_receiver,
            incoming_receiver,
        )
    }
    fn launch<F, Work>(
        shared: Arc<Shared>,
        files_only: bool,
        forward_commands: mpsc::UnboundedSender<forward::Command>,
        work: F,
    ) -> Result<Self>
    where
        F: FnOnce(Arc<Shared>, mpsc::Receiver<Operation>) -> Work + Send + 'static,
        Work: std::future::Future<Output = Result<()>>,
    {
        let (commands, receiver) = mpsc::channel(1);
        let owner = shared.clone();
        let worker = std::thread::Builder::new()
            .name("linxterm-sftp".into())
            .spawn(move || {
                let result = crate::contained(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|runtime| runtime.block_on(work(owner.clone(), receiver)))
                });
                owner.update(|s| {
                    s.challenge = None;
                    s.conflict = None;
                    s.monitoring.active = false;
                    s.monitoring.sample = None;
                    s.monitoring.phase = "disconnected".into();
                    for forward in &mut s.forwards {
                        forward.state = "stopped".into();
                        forward.active_connections = 0;
                        if forward.error.is_empty() {
                            forward.error = "The connection ended.".into();
                        }
                    }
                    s.phase = if owner.stop.load(Ordering::SeqCst) {
                        "disconnected"
                    } else {
                        "error"
                    }
                    .into();
                    s.message = result.err().unwrap_or_else(|| "Disconnected.".into());
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            files_only,
            shared,
            commands,
            forward_commands,
            worker: Some(worker),
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.inner.lock().unwrap().snapshot.clone()
    }
    /// The current or last job alone, without copying the listing.
    pub fn job(&self) -> Job {
        self.shared.inner.lock().unwrap().snapshot.job.clone()
    }
    fn monitors(&self) -> bool {
        self.shared.inner.lock().unwrap().snapshot.monitor_supported
    }
    pub fn monitoring_enabled(&self) -> bool {
        self.shared
            .inner
            .lock()
            .unwrap()
            .snapshot
            .monitoring
            .enabled
    }
    /// The server's host key as this connection checked it, "type base64".
    pub fn host_key(&self) -> Option<String> {
        self.shared.inner.lock().unwrap().host_key.clone()
    }
    pub fn services(&self) -> serde_json::Value {
        let inner = self.shared.inner.lock().unwrap();
        let s = &inner.snapshot;
        serde_json::json!({"ok":true,"monitoring":s.monitoring,"follow_folder":s.follow_folder,"terminal_folder":s.terminal_folder,"folder_status":s.folder_status})
    }
    pub fn set_follow_folder(&self, enabled: bool) {
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.snapshot.follow_folder != enabled {
            inner.snapshot.follow_folder = enabled;
            inner.folder_sequence = 0;
            inner.snapshot.folder_status = if enabled {
                "Waiting for a shell folder report (OSC 7)."
            } else {
                "Folder following is off."
            }
            .into();
        }
    }
    /// Follows the first shell authority, avoiding a nested SSH host's directory reports.
    /// Busy transfers finish first. Each failed path is tried once per report.
    pub fn observe_directory(&self, report: Option<crate::directory::Report>) {
        let Some(report) = report else {
            return;
        };
        {
            let mut inner = self.shared.inner.lock().unwrap();
            if inner
                .folder_host
                .as_ref()
                .is_some_and(|host| host != &report.host)
            {
                if inner.snapshot.follow_folder {
                    inner.snapshot.folder_status =
                        "Folder report belongs to another host; not followed.".into();
                }
                return;
            }
            inner.folder_host.get_or_insert(report.host.clone());
            inner.snapshot.terminal_folder = Some(report.path.clone());
            if !inner.snapshot.follow_folder
                || inner.snapshot.phase != "ready"
                || inner.folder_sequence == report.sequence
            {
                return;
            }
            inner.folder_sequence = report.sequence;
            inner.snapshot.folder_status = "Following shell folder reports.".into();
            if inner.snapshot.path == report.path {
                return;
            }
        }
        if let Err(error) = self.submit(Operation::List { path: report.path }) {
            self.shared.update(|s| s.folder_status = error);
        }
    }
    /// Session-owned services use the same authentication, trust and cancellation as files.
    /// Adapters must mark hidden GUI tabs inactive. MCP callers explicitly enable collection.
    pub fn set_monitoring(&self, enabled: bool, active: bool) {
        // A connection for files only has no system to read, unless it is the file helper in a
        // Windows remote desktop, which says what its computer is doing.
        if self.files_only && !self.monitors() {
            return;
        }
        let mut inner = self.shared.inner.lock().unwrap();
        let m = &mut inner.snapshot.monitoring;
        if m.enabled == enabled && m.active == active {
            return;
        }
        m.enabled = enabled;
        m.active = active;
        m.sample = None;
        m.phase = if !enabled {
            "off"
        } else if !active {
            "paused"
        } else {
            "waiting"
        }
        .into();
        self.shared
            .monitor_generation
            .fetch_add(1, Ordering::SeqCst);
        self.shared.monitor_changed.notify_one();
    }
    /// Whether each sample reads the system's processes too: only while a window shows them, as it
    /// is many small reads.
    pub fn set_processes(&self, wanted: bool) {
        if self.files_only && !self.monitors() {
            return;
        }
        self.shared
            .inner
            .lock()
            .unwrap()
            .snapshot
            .monitoring
            .processes = wanted;
    }
    /// Process names each sample adds up whether or not a window shows the processes, for a
    /// report that follows them; at most [`crate::monitoring::MOST_FOLLOWED`].
    pub fn set_followed(&self, names: Vec<String>) {
        if self.files_only && !self.monitors() {
            return;
        }
        let mut names = names;
        names.truncate(crate::monitoring::MOST_FOLLOWED);
        self.shared.inner.lock().unwrap().snapshot.monitoring.follow = names;
    }
    pub fn respond(&self, id: u64, value: String) -> Result<()> {
        if value.len() > 8192 {
            return Err("Sign-in response is too long.".into());
        }
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.snapshot.challenge.as_ref().is_none_or(|c| c.id != id) {
            return Err("This sign-in request is no longer active.".into());
        }
        inner
            .response
            .take()
            .ok_or("This sign-in request was already answered.")?
            .send(Zeroizing::new(value))
            .map_err(|_| "Sign-in ended.".into())
    }
    pub fn resolve_conflict(&self, id: u64, choice: ConflictChoice, apply_all: bool) -> Result<()> {
        let mut inner = self.shared.inner.lock().unwrap();
        let c = inner
            .snapshot
            .conflict
            .as_ref()
            .filter(|c| c.id == id)
            .ok_or("This file conflict is no longer active.")?;
        if choice == ConflictChoice::Replace && !c.can_replace {
            return Err("This destination cannot be replaced safely.".into());
        }
        inner
            .transfer_response
            .take()
            .ok_or("This conflict was already answered.")?
            .send((choice, apply_all))
            .map_err(|_| "The transfer ended.".into())
    }
    pub fn submit(&self, op: Operation) -> Result<u64> {
        op.validate()?;
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.snapshot.phase != "ready" {
            return Err("Wait for the current SFTP operation or reconnect.".into());
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let name = op.name().to_string();
        self.commands
            .try_send(op)
            .map_err(|_| "SFTP is busy or disconnected.".to_string())?;
        inner.snapshot.phase = "busy".into();
        inner.snapshot.job = Job {
            id,
            operation: name,
            state: "running".into(),
            transferred_text: "0".into(),
            message: "Working…".into(),
            ..Job::default()
        };
        Ok(id)
    }
    /// Types text in the remote desktop through its file helper and waits until it is typed, so
    /// that what is typed before and after keeps its order. Waits for a running panel job first.
    pub fn type_text(&self, text: &str, wait: std::time::Duration) -> Result<()> {
        let until = std::time::Instant::now() + wait;
        let id = loop {
            match self.submit(Operation::TypeText {
                text: text.to_string(),
            }) {
                Ok(id) => break id,
                Err(e)
                    if e.starts_with("Wait for the current")
                        && std::time::Instant::now() < until =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                Err(e) => return Err(e),
            }
        };
        loop {
            {
                let job = &self.shared.inner.lock().unwrap().snapshot.job;
                if job.id != id || job.state != "running" {
                    return if job.id == id && job.state == "complete" {
                        Ok(())
                    } else {
                        Err(job.message.clone())
                    };
                }
            }
            if std::time::Instant::now() >= until {
                return Err("The file helper did not finish typing in time.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    /// Asks the file helper in the remote desktop for its controls (`read`), or to act on one, and
    /// waits for the answer: the tree as JSON, or nothing for an action. Waits for a running panel
    /// job first, as typing does.
    pub fn controls(&self, read: bool, request: &str, wait: std::time::Duration) -> Result<String> {
        let until = std::time::Instant::now() + wait;
        let id = loop {
            match self.submit(Operation::Controls {
                read,
                request: request.to_string(),
            }) {
                Ok(id) => break id,
                Err(e)
                    if e.starts_with("Wait for the current")
                        && std::time::Instant::now() < until =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                Err(e) => return Err(e),
            }
        };
        loop {
            {
                let mut inner = self.shared.inner.lock().unwrap();
                let job = &inner.snapshot.job;
                if job.id != id || job.state != "running" {
                    if job.id != id || job.state != "complete" {
                        return Err(job.message.clone());
                    }
                    return Ok(match inner.controls_answer.take() {
                        Some((of, text)) if of == id => text,
                        _ => String::new(),
                    });
                }
            }
            if std::time::Instant::now() >= until {
                return Err("The file helper did not answer in time.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    /// Starts a forward beside any file job; poll `forwards` for its state and real port.
    pub fn add_forward(&self, spec: ForwardSpec) -> Result<u64> {
        if self.files_only {
            return Err("Tunnels need an SSH connection.".into());
        }
        spec.validate()?;
        let (kind, bind, port, target, _) = spec.parts();
        let mut inner = self.shared.inner.lock().unwrap();
        let s = &mut inner.snapshot;
        if !["ready", "busy"].contains(&s.phase.as_str()) {
            return Err("Connect the file connection before starting a tunnel.".into());
        }
        if s.forwards.len() >= MAX_FORWARDS {
            return Err("Stop a tunnel first (limit: 16 per connection).".into());
        }
        // Local and dynamic listen here, remote on the server, so they cannot clash.
        let same_side = |other: &Forward| (other.kind == "remote") == (kind == "remote");
        if port != 0
            && s.forwards
                .iter()
                .any(|f| same_side(f) && f.port == port && f.state != "failed")
        {
            return Err(format!("A tunnel already uses port {port}."));
        }
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        s.forwards.push(Forward {
            id,
            kind: kind.into(),
            bind: bind.into(),
            port,
            target: target.map_or(String::new(), |(host, port)| format!("{host}:{port}")),
            external: spec.external(),
            state: "starting".into(),
            ..Forward::default()
        });
        let sent = self
            .forward_commands
            .send(forward::Command::Add(id, spec))
            .map_err(|_| "The connection ended.".to_string());
        if sent.is_err() {
            s.forwards.retain(|f| f.id != id);
        }
        sent.map(|_| id)
    }
    /// Removes a forward from the list at once; its listener and connections then close.
    pub fn remove_forward(&self, id: u64) -> Result<()> {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            let s = &mut inner.snapshot;
            if !s.forwards.iter().any(|f| f.id == id) {
                return Err("This tunnel no longer exists.".into());
            }
            s.forwards.retain(|f| f.id != id);
            if !["ready", "busy"].contains(&s.phase.as_str()) {
                return Ok(());
            }
        }
        self.forward_commands
            .send(forward::Command::Remove(id))
            .map_err(|_| "The connection ended.".to_string())
    }
    /// The text opened by a finished read_text job, while it is kept.
    pub fn remote_text(&self, job: u64) -> Option<Arc<RemoteText>> {
        let inner = self.shared.inner.lock().unwrap();
        inner.texts.iter().find(|text| text.job_id == job).cloned()
    }
    /// Lets go of one opened text, or of all of them.
    pub fn release_text(&self, job: Option<u64>) {
        let texts = &mut self.shared.inner.lock().unwrap().texts;
        match job {
            Some(job) => texts.retain(|text| text.job_id != job),
            None => texts.clear(),
        }
    }
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        self.shared.wake.notify_waiters();
    }
    pub fn disconnect(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_waiters();
    }
    /// Ends the connection without waiting for its worker, which may still be looking up or
    /// reaching a host that does not answer; for callers that must not block, such as a window.
    pub fn close_in_background(self) {
        self.disconnect();
        std::thread::spawn(move || drop(self));
    }
}
impl Drop for SftpConnection {
    fn drop(&mut self) {
        self.disconnect();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// How many edit results and opened texts are kept, for that many editor tabs to open at once.
const MOST_EDIT_RESULTS: usize = 16;
const MOST_REMOVAL_RESULTS: usize = 8;
const MOST_OPEN_TEXTS: usize = 8;

/// A delete preview or delete that ended is kept among the last few, for the panel that asked.
fn keep_removal(s: &mut Snapshot) {
    if matches!(
        s.job.operation.as_str(),
        "remove_preview" | "remove_tree" | "attributes_preview" | "set_attributes"
    ) {
        let mut ended = s.job.clone();
        ended.not_copied_items.clear();
        s.recent_removals.push(ended);
        if s.recent_removals.len() > MOST_REMOVAL_RESULTS {
            s.recent_removals.remove(0);
        }
    }
}

/// What a person is told when a job failed: the SFTP library's own words for its channel going away
/// ("sender dropped", which a 20-second network drop showed) become what happened.
fn said(error: String) -> String {
    if error == "sender dropped"
        || error.starts_with("SendError:")
        || error.starts_with("RecvError:")
    {
        CONNECTION_ENDED.into()
    } else {
        error
    }
}

/// A batch of files that stopped partway says how far it got, before why: a
/// connection that went away mid-batch reported only its reason, not that the rest were not copied.
fn stopped_batch(job: &Job, reason: String, cancelled: bool) -> String {
    let copying = matches!(
        job.operation.as_str(),
        "upload_batch" | "download_batch" | "download_folder"
    );
    if cancelled || !job.batch || !copying || job.item_count == 0 {
        return reason;
    }
    let left = job
        .item_count
        .saturating_sub(job.completed.saturating_add(job.skipped));
    let verb = if job.operation.starts_with("upload") {
        "uploaded"
    } else {
        "downloaded"
    };
    let skipped = if job.skipped > 0 {
        format!(", {} skipped", job.skipped)
    } else {
        String::new()
    };
    format!(
        "Stopped after {} of {} items were {verb}{skipped}; {left} {} not. {reason}",
        job.completed,
        job.item_count,
        if left == 1 { "was" } else { "were" }
    )
}

/// Records how a job ended, whichever kind of connection ran it.
fn finish_job(shared: &Shared, outcome: Result<()>) {
    let cancelled = shared.cancel.load(Ordering::SeqCst) || shared.stop.load(Ordering::SeqCst);
    shared.update(|s| {
        s.phase = "ready".into();
        s.job.state = if outcome.is_ok() {
            "complete"
        } else if cancelled {
            "cancelled"
        } else {
            "error"
        }
        .into();
        let job = s.job.clone();
        s.job.message = outcome
            .err()
            .map(|e| stopped_batch(&job, said(e), cancelled))
            .unwrap_or_else(|| {
                // A batch, a disk scan and a server's own copy say what they did.
                if s.job.batch || matches!(s.job.operation.as_str(), "disk_usage" | "server_copy") {
                    s.job.message.clone()
                } else {
                    "Complete.".into()
                }
            });
        s.message = s.job.message.clone();
        if matches!(s.job.operation.as_str(), "read_text" | "write_text") {
            let result = EditResult {
                job_id: s.job.id,
                state: s.job.state.clone(),
                message: s.job.message.clone(),
                edit: s.job.edit.clone(),
            };
            s.recent_edits.push(result.clone());
            if s.recent_edits.len() > MOST_EDIT_RESULTS {
                s.recent_edits.remove(0);
            }
            s.last_edit = Some(result);
        }
        keep_removal(s);
        if [
            "upload",
            "upload_batch",
            "download",
            "download_folder",
            "download_batch",
        ]
        .contains(&s.job.operation.as_str())
        {
            s.last_transfer = Some(s.job.clone());
        }
    });
}

async fn run(
    session: Session,
    known_hosts: Option<PathBuf>,
    shared: Arc<Shared>,
    mut commands: mpsc::Receiver<Operation>,
    forward_commands: mpsc::UnboundedReceiver<forward::Command>,
    forward_incoming: mpsc::UnboundedReceiver<forward::Incoming>,
    as_root: bool,
) -> Result<()> {
    let (handle, gateway) = transport::connect(&session, known_hosts, shared.clone()).await?;
    let handle = Arc::new(handle);
    // Ends with this runtime, which also closes every listener and open tunnel connection.
    tokio::spawn(forward::manage(
        handle.clone(),
        shared.clone(),
        forward_commands,
        forward_incoming,
    ));
    let result=async {
        let config=russh_sftp::client::Config{request_timeout_secs:15,max_packet_len:262144,max_concurrent_reads:1,max_concurrent_writes:1,..Default::default()};
        let mut by_scp=false;
        let raw=if as_root {
            let (who,host)={let inner=shared.inner.lock().unwrap();(inner.snapshot.username.clone(),inner.snapshot.host.clone())};
            RawSftpSession::new_with_config(sudo::open(&handle,&shared,&who,&host).await?.into_stream(),config)
        }else{
            let mut channel=bounded(&shared,handle.channel_open_session()).await?;
            if subsystem(&shared,&mut channel).await? {
                RawSftpSession::new_with_config(channel.into_stream(),config)
            }else{
                // No SFTP here: an SFTP server inside LinXTerm does the work with scp and shell commands.
                let _=channel.close().await;
                shared.update(|s|s.message="This server has no SFTP; connecting with SCP…".into());
                let files=scp::Scp::start(handle.clone()).await?;
                let (ours,theirs)=tokio::io::duplex(1<<20);
                russh_sftp::server::run(theirs,files).await;
                by_scp=true;
                shared.whole_files.store(true,Ordering::SeqCst);
                RawSftpSession::new_with_config(ours,config)
            }
        };
        let version=match bounded(&shared,raw.init()).await {
            Ok(version)=>version,
            Err(error) if as_root=>return Err(sudo::start_failed(&error)),
            Err(error)=>return Err(error),
        };
        if version.version!=3 {return Err("This server does not offer SFTP version 3.".into());}
        let replace=version.extensions.get("posix-rename@openssh.com").is_some_and(|v|v=="1");
        let home=canonical(&raw,&shared,".").await?;
        shared.update(|s|{s.home=home.clone();s.replace_supported=replace;s.as_root=as_root;s.by_scp=by_scp;});
        list(&raw,&shared,&home).await?;
        shared.update(|s|{s.phase="ready".into();s.message=if by_scp {"Connected with SCP: this server has no SFTP. Transfers cannot resume, and system monitoring is off.".into()} else {"SFTP connected.".into()};});
        let mut baseline=crate::monitoring::Baseline::default();
        // A system without /proc is asked once what it is, and then sampled by one command.
        let mut system=crate::monitoring_other::System::Proc;
        let mut probed=false;
        let mut by_command=monitor::ByCommand::default();
        let mut generation=u64::MAX;
        let mut next_sample=std::time::Instant::now();
        loop {
            let current=shared.monitor_generation.load(Ordering::SeqCst);
            if current!=generation {generation=current;baseline=Default::default();next_sample=std::time::Instant::now();}
            // A transfer cancellation does not tear down this connection.
            let op=tokio::select! { biased;
                _=async {loop {let wake=shared.wake.notified();tokio::pin!(wake);wake.as_mut().enable();if shared.stop.load(Ordering::SeqCst){break;}wake.await;}}=>break,
                op=commands.recv()=>match op{Some(v)=>v,None=>break},
                _=shared.monitor_changed.notified()=>continue,
                _=tokio::time::sleep(Duration::from_millis(250))=>{
                    if handle.is_closed(){return Err(CONNECTION_ENDED.into());}
                    // Monitoring reads the system through SFTP, which a server reached by SCP lacks.
                    let enabled=!by_scp && {let inner=shared.inner.lock().unwrap();let m=&inner.snapshot.monitoring;m.enabled && m.active && inner.snapshot.phase=="ready"};
                    if enabled && std::time::Instant::now()>=next_sample {
                        shared.cancel.store(false,Ordering::SeqCst);
                        let result=tokio::select! {
                            _=shared.monitor_changed.notified()=>None,
                            result=tokio::time::timeout(Duration::from_secs(if probed && system==crate::monitoring_other::System::Proc {8} else {25}),async {
                                let (processes,follow)={let inner=shared.inner.lock().unwrap();(inner.snapshot.monitoring.processes,inner.snapshot.monitoring.follow.clone())};
                                baseline.follow=follow;
                                if matches!(system,crate::monitoring_other::System::Bsd|crate::monitoring_other::System::Windows) {
                                    return monitor::collect_by_command(&handle,&shared,&mut baseline,&mut by_command,system,processes).await;
                                }
                                // A disposable subsystem on this authenticated SSH owner ensures
                                // cancellation also releases handles for unfinished open requests.
                                let channel=bounded(&shared,handle.channel_open_session()).await?;
                                bounded(&shared,channel.request_subsystem(true,"sftp")).await?;
                                let metrics=RawSftpSession::new(channel.into_stream());
                                let version=bounded(&shared,metrics.init()).await?;
                                let statvfs=version.extensions.get("statvfs@openssh.com").is_some_and(|v|v=="2");
                                let sample=monitor::collect(&metrics,&shared,&mut baseline,statvfs,processes).await;
                                if !probed && sample.memory.is_none() && sample.load.is_none() {
                                    probed=true;
                                    system=monitor::identify(&handle,&shared).await;
                                    if matches!(system,crate::monitoring_other::System::Bsd|crate::monitoring_other::System::Windows) {
                                        baseline=Default::default();
                                        return monitor::collect_by_command(&handle,&shared,&mut baseline,&mut by_command,system,processes).await;
                                    }
                                } else {probed=true;}
                                Ok::<_,String>(sample)
                            })=>Some(result),
                        };
                        shared.update(|s| {
                            if shared.monitor_generation.load(Ordering::SeqCst)==generation {
                                let m=&mut s.monitoring;
                                match result {
                                    Some(Ok(Ok(sample)))=>{m.phase=if sample.errors.is_empty(){"ready"}else{"partial"}.into();m.sequence+=1;m.sample=Some(sample);},
                                    Some(Ok(Err(_)))=>{m.phase="unavailable".into();m.sample=None;baseline=Default::default();},
                                    Some(Err(_))=>{m.phase="timeout".into();m.sample=None;baseline=Default::default();},
                                    None=>(),
                                }
                            }
                        });
                        // Windows takes a second or two to answer, so it is asked less often.
                        next_sample=std::time::Instant::now()+Duration::from_secs(if system==crate::monitoring_other::System::Windows {6} else {3});
                    }
                    continue;
                },
            };
            let outcome = match op {
                Operation::FetchRemote { url, folder, name } if !as_root => {
                    fetch::run(&handle, &raw, &shared, &url, &folder, &name).await
                }
                Operation::ServerCopy { sources, destination, to } if !as_root => {
                    server_copy::run(&handle, &raw, &shared, &sources, &destination, to.as_ref()).await
                }
                Operation::DiskUsage { path } if !as_root => {
                    let current = shared.inner.lock().unwrap().snapshot.path.clone();
                    match resolve(&current, &path) {
                        Ok(path) => disk::run(&handle, &shared, &path).await,
                        Err(error) => Err(error),
                    }
                }
                other => perform(&raw, &shared, replace, other).await,
            };
            finish_job(&shared, outcome);
        }
        let _=raw.close_session();Ok(())
    }.await;
    let _ = tokio::time::timeout(
        Duration::from_millis(250),
        handle.disconnect(
            russh::Disconnect::ByApplication,
            "LinXTerm SFTP closed",
            "en",
        ),
    )
    .await;
    if let Some(gateway) = gateway {
        let _ = tokio::time::timeout(
            Duration::from_millis(250),
            gateway.disconnect(
                russh::Disconnect::ByApplication,
                "LinXTerm SFTP closed",
                "en",
            ),
        )
        .await;
    }
    result
}
/// Asks for the SFTP subsystem and waits for the answer: false when the server has none.
async fn subsystem(
    shared: &Shared,
    channel: &mut russh::Channel<russh::client::Msg>,
) -> Result<bool> {
    bounded(shared, channel.request_subsystem(true, "sftp")).await?;
    let answer = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            match channel.wait().await {
                Some(russh::ChannelMsg::Success) => return true,
                Some(russh::ChannelMsg::Failure)
                | Some(russh::ChannelMsg::Close)
                | Some(russh::ChannelMsg::Eof)
                | None => return false,
                Some(_) => {}
            }
        }
    })
    .await;
    answer.map_err(|_| "The server did not answer the request for SFTP.".to_string())
}
/// The file helper's session: the same file jobs as an SSH connection, over the RDP channel.
async fn channel_run(
    link: linxterm_files::Link,
    shared: Arc<Shared>,
    commands: mpsc::Receiver<Operation>,
) -> Result<()> {
    let ended = async {
        link.ended().await;
        link.reason()
            .unwrap_or_else(|| "The file helper ended.".into())
    };
    let result = stream_run(
        link.stream(),
        ended,
        "The file helper",
        "Connected through the LinXTerm file helper.",
        shared,
        commands,
    )
    .await;
    // Tells the helper to finish, which it does by ending.
    link.close();
    result
}
/// This computer's own files, through the same SFTP server the file helper uses.
async fn local_run(
    folder: String,
    shared: Arc<Shared>,
    commands: mpsc::Receiver<Operation>,
) -> Result<()> {
    let files = if folder.is_empty() {
        linxterm_files::server::Files::for_user()
    } else {
        let path = std::path::Path::new(&folder);
        if !path.is_dir() {
            return Err(format!("{folder} is not a folder on this computer."));
        }
        linxterm_files::server::Files::new(path)
    };
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    russh_sftp::server::run(theirs, files).await;
    stream_run(
        ours,
        std::future::pending::<String>(),
        "The file browser",
        "Showing this computer's files.",
        shared,
        commands,
    )
    .await
}
/// SFTP over any byte stream: the file helper's channel, or an SFTP server inside LinXTerm
/// that serves another protocol's files. `ended` finishes if the far end goes away.
async fn stream_run<S>(
    stream: S,
    ended: impl std::future::Future<Output = String>,
    what: &str,
    connected: &str,
    shared: Arc<Shared>,
    mut commands: mpsc::Receiver<Operation>,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    tokio::pin!(ended);
    async {
        let raw = RawSftpSession::new_with_config(
            stream,
            russh_sftp::client::Config {
                request_timeout_secs: 15,
                max_packet_len: 262144,
                max_concurrent_reads: 1,
                max_concurrent_writes: 1,
                ..Default::default()
            },
        );
        let version = bounded(&shared, raw.init()).await?;
        if version.version != 3 {
            return Err(format!("{what} does not offer SFTP version 3."));
        }
        let replace = version
            .extensions
            .get("posix-rename@openssh.com")
            .is_some_and(|v| v == "1");
        let typing = version
            .extensions
            .get(linxterm_files::TYPE_EXTENSION)
            .is_some_and(|v| v == "1");
        let controls = [
            linxterm_files::CONTROLS_EXTENSION,
            linxterm_files::CONTROL_ACT_EXTENSION,
        ]
        .iter()
        .all(|name| version.extensions.get(*name).is_some_and(|v| v == "1"));
        let monitors = version
            .extensions
            .get(linxterm_files::MONITOR_EXTENSION)
            .is_some_and(|v| v == "1");
        let home = canonical(&raw, &shared, ".").await?;
        shared.update(|s| {
            s.home = home.clone();
            s.replace_supported = replace;
            s.typing_supported = typing;
            s.controls_supported = controls;
            s.monitor_supported = monitors;
        });
        list(&raw, &shared, &home).await?;
        shared.update(|s| {
            s.phase = "ready".into();
            s.message = connected.into();
        });
        // The helper says what its computer is doing, where an SSH connection reads /proc.
        let mut baseline = crate::monitoring::Baseline::default();
        let mut by_command = monitor::ByCommand::default();
        let mut generation = u64::MAX;
        let mut next_sample = std::time::Instant::now();
        loop {
            let current = shared.monitor_generation.load(Ordering::SeqCst);
            if current != generation {
                generation = current;
                baseline = Default::default();
                by_command = Default::default();
                next_sample = std::time::Instant::now();
            }
            let op = tokio::select! { biased;
                _ = async {
                    loop {
                        let wake = shared.wake.notified();
                        tokio::pin!(wake);
                        wake.as_mut().enable();
                        if shared.stop.load(Ordering::SeqCst) {
                            break;
                        }
                        wake.await;
                    }
                } => break,
                reason = &mut ended => return Err(reason),
                op = commands.recv() => match op {
                    Some(v) => v,
                    None => break,
                },
                _ = shared.monitor_changed.notified(), if monitors => continue,
                _ = tokio::time::sleep(Duration::from_millis(250)), if monitors => {
                    let (enabled, processes) = {
                        let inner = shared.inner.lock().unwrap();
                        let m = &inner.snapshot.monitoring;
                        baseline.follow = m.follow.clone();
                        (m.enabled && m.active && inner.snapshot.phase == "ready", m.processes)
                    };
                    if enabled && std::time::Instant::now() >= next_sample {
                        let result = tokio::time::timeout(
                            Duration::from_secs(12),
                            monitor::collect_helper(&raw, &shared, &mut baseline, &mut by_command, processes),
                        )
                        .await;
                        shared.update(|s| {
                            if shared.monitor_generation.load(Ordering::SeqCst) == generation {
                                let m = &mut s.monitoring;
                                match result {
                                    Ok(Ok(sample)) => {
                                        m.phase = if sample.errors.is_empty() { "ready" } else { "partial" }.into();
                                        m.sequence += 1;
                                        m.sample = Some(sample);
                                    }
                                    Ok(Err(_)) => {
                                        m.phase = "unavailable".into();
                                        m.sample = None;
                                    }
                                    Err(_) => {
                                        m.phase = "timeout".into();
                                        m.sample = None;
                                    }
                                }
                            }
                        });
                        next_sample = std::time::Instant::now() + Duration::from_secs(3);
                    }
                    continue;
                }
            };
            let outcome = perform(&raw, &shared, replace, op).await;
            finish_job(&shared, outcome);
        }
        let _ = raw.close_session();
        Ok(())
    }
    .await
}
async fn canonical(raw: &RawSftpSession, shared: &Shared, path: &str) -> Result<String> {
    let result = bounded(shared, raw.realpath(path)).await?;
    let value = result
        .files
        .first()
        .ok_or("The server returned no path.")?
        .filename
        .clone();
    valid_path(&value)?;
    Ok(value)
}
async fn list(raw: &RawSftpSession, shared: &Shared, path: &str) -> Result<()> {
    list_into(raw, shared, path, false).await
}
async fn list_into(
    raw: &RawSftpSession,
    shared: &Shared,
    path: &str,
    folders_only: bool,
) -> Result<()> {
    let path = canonical(raw, shared, path).await?;
    let handle = bounded(shared, raw.opendir(path.clone())).await?.handle;
    let result=async {
        let mut entries=vec![];let mut listing_bytes=0;let most_bytes=crate::listing::most_bytes(4*1024*1024);
        loop {
            let page=tokio::select! {_=shared.cancelled()=>return Err("Operation cancelled.".into()),page=raw.readdir(handle.clone())=>page};
            match page {
                Err(russh_sftp::client::error::Error::Status(s)) if s.status_code==StatusCode::Eof=>break,
                Err(error)=>return Err(error.to_string()),
                Ok(page)=>{
                    if page.files.is_empty(){break;}
                    for item in page.files {
                        if item.filename=="." || item.filename==".." {continue;}
                        if item.filename.is_empty() || item.filename.contains('/') || item.filename.contains('\0') || item.filename.len()>8192 {return Err("The server returned an invalid filename.".into());}
                        if entries.len()>=crate::listing::most(){return Err(crate::listing::too_many());}
                        listing_bytes+=item.filename.len()+128;
                        if listing_bytes>most_bytes{return Err(crate::listing::too_many());}
                        let mode=item.attrs.permissions.unwrap_or(0);
                        let fields:Vec<_>=item.longname.split_whitespace().take(4).collect();
                        let unix_names=fields.len()==4 && fields[0].len()>=10 && fields[0].bytes().take(10).all(|b|b"-dlbcpsrwxstST?".contains(&b)) && fields[1].bytes().all(|b|b.is_ascii_digit());
                        let owner=if unix_names && fields[2].len()<=256{Some(fields[2].to_string())}else{item.attrs.uid.map(|id|id.to_string())};
                        let group=if unix_names && fields[3].len()<=256{Some(fields[3].to_string())}else{item.attrs.gid.map(|id|id.to_string())};
                        listing_bytes+=owner.as_ref().map_or(0,String::len)+group.as_ref().map_or(0,String::len);
                        if listing_bytes>most_bytes{return Err(crate::listing::too_many());}
                        entries.push(Entry{name:item.filename,kind:match mode&0xf000{0x4000=>"directory",0xa000=>"link",0x8000=>"file",_=>"other"}.into(),size:item.attrs.size,modified:item.attrs.mtime,permissions:permission_text(mode),owner,group,uid:item.attrs.uid,gid:item.attrs.gid});
                    }
                }
            }
        }
        entries.sort_by_key(|a|(a.kind!="directory",a.name.to_lowercase()));
        if folders_only {
            shared.update(|s| s.folder_view = Some(FolderView::of(path, &entries)));
        } else {
            shared.update(|s| {
                s.path = path;
                s.entries = entries;
            });
        }
        Ok(())
    }.await;
    let _ = tokio::time::timeout(Duration::from_millis(250), raw.close(handle)).await;
    result
}
async fn perform(
    raw: &RawSftpSession,
    shared: &Shared,
    replace: bool,
    op: Operation,
) -> Result<()> {
    let current = shared.inner.lock().unwrap().snapshot.path.clone();
    match op {
        Operation::FetchRemote { .. } => {
            Err("Only an SSH connection, not browsing as root, can fetch a file itself.".into())
        }
        Operation::DiskUsage { .. } => {
            Err("Only an SSH connection, not browsing as root, can measure disk use.".into())
        }
        Operation::ServerCopy { .. } => {
            Err("Only an SSH connection, not browsing as root, can copy on the server.".into())
        }
        Operation::List { path } => list(raw, shared, &resolve(&current, &path)?).await,
        Operation::ListFolders { path } => {
            list_into(raw, shared, &resolve(&current, &path)?, true).await
        }
        Operation::Tree { path } => compare::tree(raw, shared, resolve(&current, &path)?).await,
        Operation::Upload {
            local,
            remote,
            overwrite,
        } => {
            transfer::upload(
                raw,
                shared,
                replace,
                local,
                resolve(&current, &remote)?,
                overwrite,
                true,
            )
            .await
        }
        Operation::UploadBatch {
            locals,
            remote,
            conflicts,
            follow_links,
        } => {
            batch::upload_batch(
                raw,
                shared,
                replace,
                locals,
                resolve(&current, &remote)?,
                conflicts,
                follow_links,
            )
            .await
        }
        Operation::Download {
            remote,
            local,
            overwrite,
        } => transfer::download(raw, shared, resolve(&current, &remote)?, local, overwrite).await,
        Operation::DownloadFolder {
            remote,
            local,
            conflicts,
            follow_links,
        } => {
            folder::download_folder(
                raw,
                shared,
                resolve(&current, &remote)?,
                local,
                conflicts,
                follow_links,
            )
            .await
        }
        Operation::DownloadBatch {
            remotes,
            local,
            conflicts,
            follow_links,
        } => {
            let remotes = resolve_all(&current, &remotes)?;
            folder::download_batch(raw, shared, remotes, local, conflicts, follow_links).await
        }
        Operation::RemovePreview { paths } => {
            let paths = resolve_all(&current, &paths)?;
            remove::preview(raw, shared, paths).await
        }
        Operation::RemoveTree { paths, confirm } => {
            let paths = resolve_all(&current, &paths)?;
            remove::remove_tree(raw, shared, paths, confirm).await
        }
        Operation::AttributesPreview { paths, recursive } => {
            let paths = resolve_all(&current, &paths)?;
            attributes::preview(raw, shared, paths, recursive).await
        }
        Operation::SetAttributes {
            paths,
            recursive,
            mode,
            owner,
            group,
            files,
            folders,
            confirm,
        } => {
            let paths = resolve_all(&current, &paths)?;
            let change = attributes::Change {
                mode,
                uid: owner,
                gid: group,
                files,
                folders,
            };
            attributes::apply(raw, shared, paths, recursive, change, confirm).await
        }
        Operation::ReadText { path, encoding } => {
            edit::read_text(raw, shared, resolve(&current, &path)?, encoding).await
        }
        Operation::WriteText {
            path,
            text,
            line_ending,
            bom,
            encoding,
            version,
            force,
        } => {
            let save = edit::Save {
                path: resolve(&current, &path)?,
                text,
                line_ending,
                bom,
                encoding,
                version,
                force,
            };
            edit::write_text(raw, shared, replace, save).await
        }
        Operation::TypeText { text } => {
            if !shared.inner.lock().unwrap().snapshot.typing_supported {
                return Err("This file connection cannot type: start the LinXTerm file helper in the remote desktop.".into());
            }
            let mut data = (text.len() as u32).to_be_bytes().to_vec();
            data.extend_from_slice(text.as_bytes());
            match bounded(shared, raw.extended(linxterm_files::TYPE_EXTENSION, data)).await? {
                russh_sftp::protocol::Packet::Status(s) if s.status_code == StatusCode::Ok => {
                    Ok(())
                }
                russh_sftp::protocol::Packet::Status(s) => Err(s.error_message),
                _ => Err("The file helper answered typing oddly.".into()),
            }
        }
        Operation::Controls { read, request } => {
            if !shared.inner.lock().unwrap().snapshot.controls_supported {
                return Err("This file connection cannot read controls: they are read by the LinXTerm file helper in a Windows remote desktop.".into());
            }
            let mut data = (request.len() as u32).to_be_bytes().to_vec();
            data.extend_from_slice(request.as_bytes());
            let name = if read {
                linxterm_files::CONTROLS_EXTENSION
            } else {
                linxterm_files::CONTROL_ACT_EXTENSION
            };
            match bounded(shared, raw.extended(name, data)).await? {
                russh_sftp::protocol::Packet::ExtendedReply(reply) => {
                    let text = reply
                        .data
                        .get(4..)
                        .filter(|_| {
                            reply.data.get(..4).is_some_and(|l| {
                                u32::from_be_bytes([l[0], l[1], l[2], l[3]]) as usize
                                    == reply.data.len() - 4
                            })
                        })
                        .and_then(|bytes| String::from_utf8(bytes.to_vec()).ok())
                        .ok_or("The file helper answered the controls oddly.")?;
                    let mut inner = shared.inner.lock().unwrap();
                    let job = inner.snapshot.job.id;
                    inner.controls_answer = Some((job, text));
                    Ok(())
                }
                russh_sftp::protocol::Packet::Status(s) if s.status_code == StatusCode::Ok => {
                    Ok(())
                }
                russh_sftp::protocol::Packet::Status(s) => Err(s.error_message),
                _ => Err("The file helper answered the controls oddly.".into()),
            }
        }
        Operation::Mkdir { path } => bounded(
            shared,
            raw.mkdir(
                resolve(&current, &path)?,
                FileAttributes {
                    permissions: Some(0o755),
                    ..FileAttributes::empty()
                },
            ),
        )
        .await
        .map(|_| ()),
        Operation::Rename { path, destination } => bounded(
            shared,
            raw.rename(resolve(&current, &path)?, resolve(&current, &destination)?),
        )
        .await
        .map(|_| ()),
        Operation::Remove { path, directory } => {
            let path = resolve(&current, &path)?;
            if directory {
                bounded(shared, raw.rmdir(path)).await.map(|_| ())
            } else {
                bounded(shared, raw.remove(path)).await.map(|_| ())
            }
        }
    }
}

/// A connection's state with one bounded page of its folder: at most `limit` entries and 64 KiB.
pub fn snapshot_page(mut snapshot: Snapshot, offset: usize, limit: usize) -> serde_json::Value {
    let total = snapshot.entries.len();
    let mut bytes = 0;
    let mut page = vec![];
    for entry in snapshot.entries.into_iter().skip(offset).take(limit) {
        let size = serde_json::to_vec(&entry).map(|v| v.len()).unwrap_or(0);
        if bytes + size > 65536 {
            break;
        }
        bytes += size;
        page.push(entry);
    }
    let next = (offset + page.len()).min(total);
    snapshot.entries = page;
    let mut result = serde_json::to_value(snapshot).unwrap_or_default();
    result["total_entries"] = serde_json::json!(total);
    result["next_offset"] = if next < total {
        serde_json::json!(next)
    } else {
        serde_json::Value::Null
    };
    result
}

/// One page of opened text, cut on character boundaries; `offset` and `limit` are bytes.
pub fn text_page(
    text: &RemoteText,
    offset: usize,
    limit: usize,
) -> std::result::Result<serde_json::Value, String> {
    let total = text.text.len();
    if offset > total || !text.text.is_char_boundary(offset) {
        return Err("offset is not on a character boundary.".into());
    }
    let mut end = (offset + limit).min(total);
    while !text.text.is_char_boundary(end) {
        end -= 1;
    }
    if end == offset && offset < total {
        return Err("limit is too small for the next character.".into());
    }
    Ok(
        serde_json::json!({"path":text.path,"version":text.version,"size":text.size,
        "line_ending":text.line_ending,"mixed_line_endings":text.mixed_line_endings,"bom":text.bom,
        "encoding":text.encoding,"guessed_encoding":text.guessed_encoding,"total_bytes":total,
        "text":&text.text[offset..end],"next_offset":if end<total {serde_json::json!(end)} else {serde_json::Value::Null}}),
    )
}

impl Operation {
    /// Why an agent may not ask for this one: it is a person's choice, or belongs to a tool with
    /// checks of its own. Every place that takes an operation from an agent asks this first.
    pub fn refused_to_agents(&self) -> Option<&'static str> {
        match self {
            Operation::FetchRemote { .. } => {
                Some("Only a person starts a fetch on a connected system.")
            }
            Operation::ServerCopy { .. } => Some(
                "Only a person starts a copy made by the server itself. Download and upload instead.",
            ),
            Operation::TypeText { .. } | Operation::Controls { .. } => {
                Some("Use the desktop tools to type or to work a control.")
            }
            _ => None,
        }
    }
    /// Whether this changes the remote computer. Listing, reading and downloading do not.
    pub fn changes_remote(&self) -> bool {
        !matches!(
            self,
            Operation::List { .. }
                | Operation::ListFolders { .. }
                | Operation::Tree { .. }
                | Operation::DiskUsage { .. }
                | Operation::ReadText { .. }
                | Operation::Download { .. }
                | Operation::DownloadFolder { .. }
                | Operation::DownloadBatch { .. }
                | Operation::RemovePreview { .. }
                | Operation::AttributesPreview { .. }
        )
    }
}
