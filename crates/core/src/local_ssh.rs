//! A local SSH server, started and stopped by a person: SFTP into one folder, and a shell on this
//! computer only when the person allows it, for one account with a password set in the window.
//! The host key is made once and kept in LinXTerm's data folder, so that clients can trust it.
//! No commands are run for clients (exec), and nothing is forwarded: no ports, agent or X11.
use crate::local_servers::{address, confine, note, root_of, Log, Running};
use russh::keys::{HashAlg, PrivateKey};
use russh::server::{Auth, ChannelOpenHandle, Msg, Server as _, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, Status, StatusCode,
    Version,
};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

const MOST_CLIENTS: usize = 16;
const MOST_HANDLES: usize = 64;
const MOST_READ: u32 = 256 * 1024;

/// The one account a local server accepts.
pub struct Account {
    pub user: String,
    pub password: Zeroizing<String>,
}

impl Account {
    pub fn check(&self) -> Result<(), String> {
        if self.user.is_empty()
            || self.user.len() > 32
            || !self
                .user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err(
                "Name the account in at most 32 letters, digits, dots, dashes or underscores."
                    .into(),
            );
        }
        if self.password.chars().count() < 8 {
            return Err("Use a password of at least 8 characters.".into());
        }
        Ok(())
    }
    /// Whether these are the account's, in time that does not depend on how much matches.
    pub fn accepts(&self, user: &str, password: &str) -> bool {
        use sha2::Digest;
        // Digests of equal length, compared in full, whatever was typed.
        let same = |a: &str, b: &str| {
            let (a, b) = (
                sha2::Sha256::digest(a.as_bytes()),
                sha2::Sha256::digest(b.as_bytes()),
            );
            a.iter().zip(b.iter()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
        };
        let user_ok = same(user, &self.user);
        let password_ok = same(password, &self.password);
        user_ok & password_ok
    }
}

pub struct SshOptions {
    pub account: Account,
    pub allow_write: bool,
    /// A shell on this computer, as the account running LinXTerm.
    pub shell: bool,
}

/// The server's host key, made on first use and kept at `path` (readable by this account only).
pub fn host_key(path: &Path) -> Result<PrivateKey, String> {
    if let Ok(text) = std::fs::read_to_string(path) {
        return russh::keys::decode_secret_key(&text, None)
            .map_err(|e| format!("The local SSH server's host key is damaged: {e}"));
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::fill(seed.as_mut()).map_err(|e| e.to_string())?;
    let pair = russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&seed);
    let key = PrivateKey::from(pair);
    let text = key
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let staged = path.with_extension("part");
    std::fs::write(&staged, text.as_bytes())
        .map_err(|e| format!("Cannot keep the host key: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staged, path).map_err(|e| format!("Cannot keep the host key: {e}"))?;
    Ok(key)
}

/// The fingerprint clients show, SHA256:….
pub fn fingerprint(key: &PrivateKey) -> String {
    key.public_key().fingerprint(HashAlg::Sha256).to_string()
}

struct Shared {
    root: PathBuf,
    options: SshOptions,
    log: Log,
    clients: AtomicUsize,
}

pub fn start_ssh(
    folder: &str,
    port: u16,
    everyone: bool,
    options: SshOptions,
    key: PrivateKey,
) -> Result<Running, String> {
    options.account.check()?;
    let root = root_of(folder)?;
    let listener = std::net::TcpListener::bind(address(everyone, port))
        .map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, log): (Arc<AtomicBool>, Log) = Default::default();
    let shown = fingerprint(&key);
    let shared = Arc::new(Shared {
        root,
        options,
        log: log.clone(),
        clients: AtomicUsize::new(0),
    });
    let mut methods = MethodSet::empty();
    methods.push(MethodKind::Password);
    let mut config = russh::server::Config::default();
    config.methods = methods;
    config.keys = vec![key];
    config.auth_rejection_time = Duration::from_secs(1);
    config.auth_rejection_time_initial = Some(Duration::from_millis(0));
    config.max_auth_attempts = 3;
    config.inactivity_timeout = Some(Duration::from_secs(3600));
    config.keepalive_interval = Some(Duration::from_secs(30));
    if cfg!(test) {
        // Small, so a test sees at once when nobody gives the window back.
        config.window_size = 4096;
    }
    let config = Arc::new(config);
    let halt = stop.clone();
    let worker = std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                return;
            };
            let mut server = Server { shared };
            let running = server.run_on_socket(config, &listener);
            let handle = running.handle();
            tokio::select! {
                _ = running => {}
                _ = async { while !halt.load(Ordering::SeqCst) { tokio::time::sleep(Duration::from_millis(200)).await } } => {
                    handle.shutdown("The server was stopped.".into());
                }
            }
        });
        runtime.shutdown_timeout(Duration::from_secs(2));
    });
    let mut running = Running::new(stop, worker, port, folder, log);
    running.fingerprint = Some(shown);
    Ok(running)
}

struct Server {
    shared: Arc<Shared>,
}

impl russh::server::Server for Server {
    type Handler = Client;
    fn new_client(&mut self, peer: Option<SocketAddr>) -> Client {
        let count = self.shared.clients.fetch_add(1, Ordering::SeqCst) + 1;
        Client {
            shared: self.shared.clone(),
            peer: peer.map(|p| p.to_string()).unwrap_or_default(),
            over: count > MOST_CLIENTS,
            channels: HashMap::new(),
            sizes: HashMap::new(),
            shells: HashMap::new(),
        }
    }
}

/// A shell on this computer for one channel: its terminal, and the input to it.
pub(crate) struct Shell {
    pub(crate) master: Box<dyn portable_pty::MasterPty + Send>,
    pub(crate) input: Box<dyn Write + Send>,
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.killer.kill();
    }
}

struct Client {
    shared: Arc<Shared>,
    peer: String,
    over: bool,
    channels: HashMap<ChannelId, Channel<Msg>>,
    sizes: HashMap<ChannelId, (u16, u16)>,
    shells: HashMap<ChannelId, Shell>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shared.clients.fetch_sub(1, Ordering::SeqCst);
    }
}

impl russh::server::Handler for Client {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if self.over {
            note(
                &self.shared.log,
                format!("SSH: refused {}: too many connections", self.peer),
            );
            return Ok(Auth::reject());
        }
        if self.shared.options.account.accepts(user, password) {
            note(
                &self.shared.log,
                format!("SSH: {user} signed in from {}", self.peer),
            );
            Ok(Auth::Accept)
        } else {
            note(
                &self.shared.log,
                format!("SSH: a wrong name or password from {}", self.peer),
            );
            Ok(Auth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.shells.contains_key(&channel) {
            // The shell sees the end of its input as Ctrl-D would; it ends by itself.
            if let Some(shell) = self.shells.get_mut(&channel) {
                let _ = shell.input.write_all(&[4]);
            }
            return Ok(());
        }
        session.close(channel)?;
        Ok(())
    }

    async fn channel_close(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.shells.remove(&channel);
        self.channels.remove(&channel);
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        match (name, self.channels.remove(&channel)) {
            ("sftp", Some(open)) => {
                session.channel_success(channel)?;
                note(
                    &self.shared.log,
                    format!("SSH: SFTP opened from {}", self.peer),
                );
                russh_sftp::server::run(
                    open.into_stream(),
                    Files {
                        shared: self.shared.clone(),
                        handles: HashMap::new(),
                        next: 1,
                    },
                )
                .await;
            }
            _ => session.channel_failure(channel)?,
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        cols: u32,
        rows: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.sizes.insert(
            channel,
            (rows.clamp(2, 250) as u16, cols.clamp(10, 400) as u16),
        );
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if !self.shared.options.shell || self.shells.contains_key(&channel) {
            note(
                &self.shared.log,
                format!("SSH: refused a shell to {}: shells are off", self.peer),
            );
            session.channel_failure(channel)?;
            return Ok(());
        }
        let (rows, cols) = self.sizes.get(&channel).copied().unwrap_or((24, 80));
        match spawn_shell(rows, cols) {
            Ok((shell, mut output, mut child)) => {
                // The shell gets its input through `data` below. A channel that is kept but never
                // read would stop taking input once its window is used up.
                self.channels.remove(&channel);
                session.channel_success(channel)?;
                note(&self.shared.log, format!("SSH: a shell for {}", self.peer));
                let handle = session.handle();
                let (sender, mut received) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
                std::thread::spawn(move || {
                    let mut bytes = [0u8; 16384];
                    while let Ok(n) = output.read(&mut bytes) {
                        if n == 0 || sender.send(bytes[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                });
                let (ended, mut status) = tokio::sync::oneshot::channel::<u32>();
                std::thread::spawn(move || {
                    let code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
                    let _ = ended.send(code);
                });
                tokio::spawn(async move {
                    let code = loop {
                        tokio::select! {
                            bytes = received.recv() => match bytes {
                                Some(bytes) => if handle.data(channel, bytes).await.is_err() { return },
                                None => break (&mut status).await.unwrap_or(1),
                            },
                            code = &mut status => {
                                // What the shell wrote last still arrives.
                                while let Ok(Some(bytes)) = tokio::time::timeout(Duration::from_millis(300), received.recv()).await {
                                    let _ = handle.data(channel, bytes).await;
                                }
                                break code.unwrap_or(1);
                            }
                        }
                    };
                    let _ = handle.exit_status_request(channel, code).await;
                    let _ = handle.eof(channel).await;
                    let _ = handle.close(channel).await;
                });
                self.shells.insert(channel, shell);
            }
            Err(error) => {
                note(
                    &self.shared.log,
                    format!("SSH: the shell did not start: {error}"),
                );
                session.channel_failure(channel)?;
            }
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        note(
            &self.shared.log,
            format!(
                "SSH: refused a command from {}: commands are not run",
                self.peer
            ),
        );
        session.channel_failure(channel)?;
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(shell) = self.shells.get_mut(&channel) {
            let _ = shell.input.write_all(data);
            let _ = shell.input.flush();
        }
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        cols: u32,
        rows: u32,
        _pw: u32,
        _ph: u32,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let size = (rows.clamp(2, 250) as u16, cols.clamp(10, 400) as u16);
        self.sizes.insert(channel, size);
        if let Some(shell) = self.shells.get(&channel) {
            let _ = shell.master.resize(portable_pty::PtySize {
                rows: size.0,
                cols: size.1,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        Ok(())
    }
}

type Spawned = (
    Shell,
    Box<dyn Read + Send>,
    Box<dyn portable_pty::Child + Send + Sync>,
);

/// A shell on this computer in a terminal of its own.
pub(crate) fn spawn_shell(rows: u16, cols: u16) -> Result<Spawned, String> {
    let pair = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())?;
    crate::console_job::contain_console_hosts();
    let mut command = crate::terminal::local_shell();
    command.env("TERM", "xterm-256color");
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        command.cwd(home);
    }
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| e.to_string())?;
    drop(pair.slave);
    let output = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let input = pair.master.take_writer().map_err(|e| e.to_string())?;
    let killer = child.clone_killer();
    Ok((
        Shell {
            master: pair.master,
            input,
            killer,
        },
        output,
        child,
    ))
}

enum Open {
    File(std::fs::File),
    Folder(Option<Vec<File>>),
}

/// SFTP inside the served folder: every path is taken as from the folder, and none leaves it.
struct Files {
    shared: Arc<Shared>,
    handles: HashMap<SftpHandle, Open>,
    next: u64,
}

/// A client's path made plain, from the folder: "/" is the folder itself, and ".." never climbs
/// above it.
fn plain(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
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

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

fn failed(error: std::io::Error) -> StatusCode {
    match error.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

impl Files {
    fn real(&self, path: &str) -> Result<PathBuf, StatusCode> {
        confine(&self.shared.root, &plain(path)).ok_or(StatusCode::PermissionDenied)
    }
    fn writable(&self) -> Result<(), StatusCode> {
        if self.shared.options.allow_write {
            Ok(())
        } else {
            Err(StatusCode::PermissionDenied)
        }
    }
    fn keep(&mut self, open: Open) -> Result<SftpHandle, StatusCode> {
        if self.handles.len() >= MOST_HANDLES {
            return Err(StatusCode::Failure);
        }
        let handle = SftpHandle::from(format!("h{}", self.next));
        self.next += 1;
        self.handles.insert(handle.clone(), open);
        Ok(handle)
    }
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusCode;
    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }
    async fn init(
        &mut self,
        _version: u32,
        _extensions: HashMap<String, String>,
    ) -> Result<Version, Self::Error> {
        Ok(Version::new())
    }
    async fn open(
        &mut self,
        id: u32,
        filename: String,
        flags: OpenFlags,
        _attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let path = self.real(&filename)?;
        let writes = flags.intersects(
            OpenFlags::WRITE | OpenFlags::APPEND | OpenFlags::CREATE | OpenFlags::TRUNCATE,
        );
        if writes {
            self.writable()?;
        }
        let file = std::fs::OpenOptions::new()
            .read(flags.contains(OpenFlags::READ) || !writes)
            .write(flags.contains(OpenFlags::WRITE))
            .append(flags.contains(OpenFlags::APPEND))
            .create(flags.contains(OpenFlags::CREATE) && !flags.contains(OpenFlags::EXCLUDE))
            .create_new(flags.contains(OpenFlags::CREATE) && flags.contains(OpenFlags::EXCLUDE))
            .truncate(flags.contains(OpenFlags::TRUNCATE))
            .open(&path)
            .map_err(failed)?;
        if writes {
            note(
                &self.shared.log,
                format!("SSH: writing {}", plain(&filename)),
            );
        }
        Ok(Handle {
            id,
            handle: self.keep(Open::File(file))?,
        })
    }
    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        self.handles.remove(&handle).ok_or(StatusCode::Failure)?;
        Ok(ok(id))
    }
    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let Some(Open::File(file)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure);
        };
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        let mut data = vec![0u8; len.min(MOST_READ) as usize];
        let n = file.read(&mut data).map_err(failed)?;
        if n == 0 {
            return Err(StatusCode::Eof);
        }
        data.truncate(n);
        Ok(Data { id, data })
    }
    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, Self::Error> {
        self.writable()?;
        let Some(Open::File(file)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure);
        };
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        file.write_all(&data).map_err(failed)?;
        Ok(ok(id))
    }
    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let real = self.real(&path)?;
        let meta = std::fs::symlink_metadata(&real).map_err(failed)?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }
    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let real = self.real(&path)?;
        let meta = std::fs::metadata(&real).map_err(failed)?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }
    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, Self::Error> {
        let Some(Open::File(file)) = self.handles.get(&handle) else {
            return Err(StatusCode::Failure);
        };
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&file.metadata().map_err(failed)?),
        })
    }
    async fn setstat(
        &mut self,
        id: u32,
        path: String,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        self.writable()?;
        let real = self.real(&path)?;
        if let Some(size) = attrs.size {
            std::fs::OpenOptions::new()
                .write(true)
                .open(&real)
                .and_then(|f| f.set_len(size))
                .map_err(failed)?;
        }
        if let Some(mtime) = attrs.mtime {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .open(&real)
                .map_err(failed)?;
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(u64::from(mtime)))
                .map_err(failed)?;
        }
        Ok(ok(id))
    }
    async fn fsetstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        self.writable()?;
        let Some(Open::File(file)) = self.handles.get(&handle) else {
            return Err(StatusCode::Failure);
        };
        if let Some(size) = attrs.size {
            file.set_len(size).map_err(failed)?;
        }
        if let Some(mtime) = attrs.mtime {
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(u64::from(mtime)))
                .map_err(failed)?;
        }
        Ok(ok(id))
    }
    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let real = self.real(&path)?;
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&real).map_err(failed)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Links are listed only where they stay inside the folder.
            if confine(&self.shared.root, &format!("{}/{name}", plain(&path))).is_none() {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                files.push(File::new(name, FileAttributes::from(&meta)));
            }
        }
        Ok(Handle {
            id,
            handle: self.keep(Open::Folder(Some(files)))?,
        })
    }
    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        let Some(Open::Folder(files)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure);
        };
        match files.take() {
            Some(files) => Ok(Name { id, files }),
            None => Err(StatusCode::Eof),
        }
    }
    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        self.writable()?;
        std::fs::remove_file(self.real(&filename)?).map_err(failed)?;
        note(
            &self.shared.log,
            format!("SSH: deleted {}", plain(&filename)),
        );
        Ok(ok(id))
    }
    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        self.writable()?;
        std::fs::create_dir(self.real(&path)?).map_err(failed)?;
        Ok(ok(id))
    }
    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        self.writable()?;
        if plain(&path) == "/" {
            return Err(StatusCode::PermissionDenied);
        }
        std::fs::remove_dir(self.real(&path)?).map_err(failed)?;
        Ok(ok(id))
    }
    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        Ok(Name {
            id,
            files: vec![File::dummy(plain(&path))],
        })
    }
    async fn rename(&mut self, id: u32, from: String, to: String) -> Result<Status, Self::Error> {
        self.writable()?;
        if plain(&from) == "/" {
            return Err(StatusCode::PermissionDenied);
        }
        std::fs::rename(self.real(&from)?, self.real(&to)?).map_err(failed)?;
        Ok(ok(id))
    }
}
