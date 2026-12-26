//! Files on an SSH server that has no SFTP subsystem: an
//! SFTP server inside LinXTerm answers the file panel, and does its work over the same SSH connection
//! with `scp` for the contents of files and a few POSIX shell commands (`ls`, `mkdir`, `mv`, `rm`,
//! `chmod`, `touch`) for the rest. Every command runs under `sh -c`, whatever the account's own shell,
//! and every path reaches it quoted and absolute, so that nothing in a name is read as an option or
//! by the shell.
//!
//! What SCP cannot do: resume a transfer part-way, append, or read a file other than from its start
//! onwards. A file being sent is held in a private temporary file here until it is complete, and
//! then sent in one piece, because SCP announces a file's size before its contents.
use super::ftp_wire::parse_unix_list;
use super::transport::Verifier;
use russh::ChannelMsg;
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, Status,
    StatusCode, Version,
};
use russh_sftp::server::{Handler, StatusReply};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;
use std::time::Duration;

type Ssh = Arc<russh::client::Handle<Verifier>>;
type Answer<T> = std::result::Result<T, StatusReply>;

/// Open files and folders the file panel may hold at once.
const MOST_HANDLES: usize = 64;
/// Largest read answered at once.
const MOST_READ: usize = 256 * 1024;
/// Largest output of one command: a folder of some tens of thousands of entries.
const MOST_OUTPUT: usize = 16 << 20;
const PAGE: usize = 128;
const COMMAND_TIME: Duration = Duration::from_secs(60);

pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A script for POSIX `sh`, passed through whichever shell the account logs in with.
fn sh(script: &str) -> String {
    format!("sh -c {}", quote(script))
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

/// What a failed command said, as an SFTP status.
fn refusal(errors: &[u8], fallback: &str) -> StatusReply {
    let text: String = String::from_utf8_lossy(errors)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect();
    let lower = text.to_ascii_lowercase();
    let code = if lower.contains("no such file") || lower.contains("not found") {
        StatusCode::NoSuchFile
    } else if lower.contains("permission denied") || lower.contains("not permitted") {
        StatusCode::PermissionDenied
    } else {
        StatusCode::Failure
    };
    code.with_message(if text.is_empty() {
        fallback.to_string()
    } else {
        text
    })
}

struct Output {
    status: Option<u32>,
    out: Vec<u8>,
    err: Vec<u8>,
}

/// Runs one shell script on the server and gathers what it prints.
async fn command(ssh: &Ssh, script: &str) -> Answer<Output> {
    let run = async {
        let mut channel = ssh
            .channel_open_session()
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        channel
            .exec(true, sh(script))
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        let _ = channel.eof().await;
        let mut output = Output {
            status: None,
            out: Vec::new(),
            err: Vec::new(),
        };
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => {
                    if output.out.len() + data.len() > MOST_OUTPUT {
                        return Err(StatusCode::Failure
                            .with_message("The server's answer was too long to show."));
                    }
                    output.out.extend_from_slice(&data);
                }
                ChannelMsg::ExtendedData { data, .. } if output.err.len() < 8192 => {
                    output.err.extend_from_slice(&data)
                }
                ChannelMsg::ExitStatus { exit_status } => output.status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok(output)
    };
    tokio::time::timeout(COMMAND_TIME, run)
        .await
        .unwrap_or_else(|_| Err(StatusCode::Failure.with_message("The server did not answer.")))
}

/// Runs a script that must succeed.
async fn must(ssh: &Ssh, script: &str, fallback: &str) -> Answer<Output> {
    let output = command(ssh, script).await?;
    if output.status == Some(0) {
        Ok(output)
    } else {
        Err(refusal(&output.err, fallback))
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `-rwxr-x---` and the like as a mode with its file type.
fn mode(permissions: &str, kind: &str) -> u32 {
    let kind_bits = match kind {
        "directory" => 0o040000,
        "link" => 0o120000,
        "file" => 0o100000,
        _ => 0,
    };
    let chars: Vec<char> = permissions.chars().skip(1).take(9).collect();
    let mut bits = 0u32;
    for (i, c) in chars.iter().enumerate() {
        let bit = 1 << (8 - i);
        if !matches!(c, '-' | 'S' | 'T') {
            bits |= bit;
        }
    }
    let special = |i: usize, set: u32| match chars.get(i) {
        Some('s' | 'S' | 't' | 'T') => set,
        _ => 0,
    };
    kind_bits | bits | special(2, 0o4000) | special(5, 0o2000) | special(8, 0o1000)
}

/// One line of `ls -ln` as a name and its details.
fn listed(line: &str, at: u64) -> Option<File> {
    let entry = parse_unix_list(line, at)?;
    let mut attrs = FileAttributes::empty();
    attrs.size = entry.size;
    attrs.mtime = entry.modified;
    attrs.atime = entry.modified;
    attrs.permissions = Some(mode(&entry.permissions, &entry.kind));
    attrs.uid = entry.owner.as_deref().and_then(|v| v.parse().ok());
    attrs.gid = entry.group.as_deref().and_then(|v| v.parse().ok());
    Some(File::new(entry.name, attrs))
}

/// Days since 1970 as a calendar date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// A time for POSIX `touch -t`, in UTC.
fn touch_time(seconds: u32) -> String {
    let seconds = i64::from(seconds);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    format!(
        "{year:04}{month:02}{day:02}{:02}{:02}.{:02}",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The folder a path is in, and its own name; `/` has none.
fn split(path: &str) -> Option<(String, String)> {
    let trimmed = path.trim_end_matches('/');
    let (parent, name) = trimmed.rsplit_once('/')?;
    if name.is_empty() {
        return None;
    }
    Some((
        if parent.is_empty() { "/" } else { parent }.to_string(),
        name.to_string(),
    ))
}

fn folder_attributes() -> FileAttributes {
    let mut attrs = FileAttributes::empty();
    attrs.permissions = Some(0o040755);
    attrs
}

/// A file being read from `scp -f`, from its start onwards.
struct Reading {
    channel: russh::Channel<russh::client::Msg>,
    size: u64,
    at: u64,
    pending: Vec<u8>,
    attrs: FileAttributes,
}

/// A file being written, held here until it is closed and sent whole with `scp -t`.
struct Writing {
    path: String,
    file: std::fs::File,
    local: std::path::PathBuf,
    mode: u32,
    mtime: Option<u32>,
}

enum Opened {
    Folder(Vec<File>),
    Reading(Box<Reading>),
    Writing(Writing),
}

pub(super) struct Scp {
    ssh: Ssh,
    home: String,
    handles: HashMap<SftpHandle, Opened>,
    next: u64,
}

/// What the other end of an SCP exchange says after each step: 0 for yes, or 1 or 2 and a line.
async fn acknowledged(
    channel: &mut russh::Channel<russh::client::Msg>,
    pending: &mut Vec<u8>,
) -> Answer<()> {
    loop {
        if let Some(&first) = pending.first() {
            if first == 0 {
                pending.remove(0);
                return Ok(());
            }
            if let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).skip(1).collect();
                return Err(refusal(&line, "SCP refused the file."));
            }
        }
        no_longer_than_a_line(pending)?;
        more(channel, pending).await?;
    }
}

/// A line still not ended after 64 KiB is not SCP, and is not gathered any further.
fn no_longer_than_a_line(pending: &[u8]) -> Answer<()> {
    if pending.len() > 64 * 1024 {
        return Err(StatusCode::Failure
            .with_message("The server's scp answered in a way that was not understood."));
    }
    Ok(())
}

/// Waits for the next piece of what the server sends.
async fn more(
    channel: &mut russh::Channel<russh::client::Msg>,
    pending: &mut Vec<u8>,
) -> Answer<()> {
    loop {
        let message = tokio::time::timeout(COMMAND_TIME, channel.wait())
            .await
            .map_err(|_| StatusCode::Failure.with_message("The server stopped sending."))?;
        match message {
            Some(ChannelMsg::Data { data }) => {
                pending.extend_from_slice(&data);
                return Ok(());
            }
            Some(ChannelMsg::ExtendedData { data, .. }) => {
                return Err(refusal(&data, "SCP stopped."));
            }
            Some(ChannelMsg::Close) | Some(ChannelMsg::Eof) | None => {
                return Err(StatusCode::ConnectionLost.with_message("SCP ended early."))
            }
            Some(_) => {}
        }
    }
}

async fn send(channel: &russh::Channel<russh::client::Msg>, data: &[u8]) -> Answer<()> {
    channel
        .data(data)
        .await
        .map_err(|e| StatusCode::ConnectionLost.with_message(e.to_string()))
}

/// `C0644 1234 name`: the mode and size of the file `scp -f` is about to send.
fn header(line: &str) -> Option<(u32, u64)> {
    let rest = line.strip_prefix('C')?;
    let mut words = rest.splitn(3, ' ');
    let mode = u32::from_str_radix(words.next()?, 8).ok()?;
    let size = words.next()?.parse().ok()?;
    words.next()?;
    Some((mode, size))
}

impl Scp {
    /// Starts from the account's own login folder.
    pub(super) async fn start(ssh: Ssh) -> std::result::Result<Self, String> {
        let output = command(&ssh, "pwd").await.map_err(|_| {
            "The server would not run commands, so neither SFTP nor SCP is available.".to_string()
        })?;
        if output.status != Some(0) {
            return Err(
                "This server has no SFTP, and runs no shell commands for SCP either.".to_string(),
            );
        }
        let probe = command(
            &ssh,
            "command -v scp >/dev/null 2>&1 && command -v ls >/dev/null 2>&1",
        )
        .await
        .map_err(|_| "The server did not answer.".to_string())?;
        if probe.status != Some(0) {
            return Err("This server has no SFTP, and no scp program either.".to_string());
        }
        let home = String::from_utf8_lossy(&output.out).trim().to_string();
        Ok(Self {
            ssh,
            home: if home.starts_with('/') {
                linxterm_files::server::normalize(&home, "/")
            } else {
                "/".into()
            },
            handles: HashMap::new(),
            next: 0,
        })
    }
    fn path(&self, path: &str) -> Answer<String> {
        if path.contains('\0') || path.contains('\n') || path.len() > 8192 {
            return Err(
                StatusCode::BadMessage.with_message("A path cannot hold a line break or NUL here.")
            );
        }
        Ok(linxterm_files::server::normalize(path, &self.home))
    }
    fn keep(&mut self, opened: Opened) -> Answer<SftpHandle> {
        if self.handles.len() >= MOST_HANDLES {
            return Err(StatusCode::Failure.with_message("Too many open files."));
        }
        self.next += 1;
        let handle = SftpHandle::from(self.next.to_string());
        self.handles.insert(handle.clone(), opened);
        Ok(handle)
    }
    async fn attributes(&self, path: &str) -> Answer<FileAttributes> {
        let path = self.path(path)?;
        let Some((parent, name)) = split(&path) else {
            return Ok(folder_attributes());
        };
        let output = must(
            &self.ssh,
            &format!(
                "cd -- {} && TZ=UTC0 LC_ALL=C ls -ldnL -- {}",
                quote(&parent),
                quote(&name)
            ),
            "No such file.",
        )
        .await?;
        String::from_utf8_lossy(&output.out)
            .lines()
            .find_map(|line| listed(line, now()))
            .map(|file| file.attrs)
            .ok_or_else(|| {
                StatusCode::Failure.with_message("The server's listing was not understood.")
            })
    }
    async fn exists(&self, path: &str) -> Answer<bool> {
        let output = command(&self.ssh, &format!("[ -e {0} ] || [ -h {0} ]", quote(path))).await?;
        Ok(output.status == Some(0))
    }
    async fn rename_to(&self, from: &str, to: &str, replace: bool) -> Answer<()> {
        let (from, to) = (self.path(from)?, self.path(to)?);
        let script = if replace {
            format!("mv -f -- {} {}", quote(&from), quote(&to))
        } else {
            format!(
                "if [ -e {1} ] || [ -h {1} ]; then echo 'The destination already exists.' >&2; exit 17; fi; mv -- {0} {1}",
                quote(&from),
                quote(&to)
            )
        };
        must(&self.ssh, &script, "The name could not be changed.")
            .await
            .map(|_| ())
    }
    async fn apply(&self, path: &str, attrs: &FileAttributes) -> Answer<()> {
        let path = self.path(path)?;
        match attrs.size {
            None => {}
            Some(0) => {
                must(
                    &self.ssh,
                    &format!(": > {}", quote(&path)),
                    "The file could not be emptied.",
                )
                .await?;
            }
            Some(_) => {
                return Err(
                    StatusCode::OpUnsupported.with_message("SCP cannot change a file's length.")
                )
            }
        }
        if let Some(mtime) = attrs.mtime {
            must(
                &self.ssh,
                &format!(
                    "TZ=UTC0 touch -c -t {} -- {}",
                    touch_time(mtime),
                    quote(&path)
                ),
                "The file's time could not be set.",
            )
            .await?;
        }
        if let Some(permissions) = attrs.permissions {
            must(
                &self.ssh,
                &format!("chmod {:o} -- {}", permissions & 0o7777, quote(&path)),
                "The permissions could not be changed.",
            )
            .await?;
        }
        Ok(())
    }
    async fn open_reading(&self, path: &str) -> Answer<Reading> {
        let mut channel = self
            .ssh
            .channel_open_session()
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        channel
            .exec(true, sh(&format!("scp -f {}", quote(path))))
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        send(&channel, &[0]).await?;
        let mut pending = Vec::new();
        let line = loop {
            if let Some(&first) = pending.first() {
                if let Some(end) = pending.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = pending.drain(..=end).collect();
                    if first == 1 || first == 2 {
                        return Err(refusal(&line[1..], "SCP refused the file."));
                    }
                    break String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
                }
            }
            no_longer_than_a_line(&pending)?;
            more(&mut channel, &mut pending).await?;
        };
        let Some((mode, size)) = header(&line) else {
            return Err(StatusCode::Failure.with_message(if line.starts_with('D') {
                "That is a folder, not a file.".to_string()
            } else {
                "The server's scp answered in a way that was not understood.".to_string()
            }));
        };
        send(&channel, &[0]).await?;
        let mut attrs = FileAttributes::empty();
        attrs.size = Some(size);
        attrs.permissions = Some(0o100000 | (mode & 0o7777));
        Ok(Reading {
            channel,
            size,
            at: 0,
            pending,
            attrs,
        })
    }
    async fn upload(&self, writing: &mut Writing) -> Answer<()> {
        let size = writing
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        writing
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        let Some((_, name)) = split(&writing.path) else {
            return Err(StatusCode::Failure.with_message("A file needs a name."));
        };
        let mut channel = self
            .ssh
            .channel_open_session()
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        let preserve = writing.mtime.is_some();
        channel
            .exec(
                true,
                sh(&format!(
                    "scp {} {}",
                    if preserve { "-pt" } else { "-t" },
                    quote(&writing.path)
                )),
            )
            .await
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        let mut pending = Vec::new();
        acknowledged(&mut channel, &mut pending).await?;
        if let Some(mtime) = writing.mtime {
            send(&channel, format!("T{mtime} 0 {mtime} 0\n").as_bytes()).await?;
            acknowledged(&mut channel, &mut pending).await?;
        }
        // The name in the header is the file's own; scp writes to the path it was given.
        let shown: String = name
            .chars()
            .map(|c| if c == '\n' { '_' } else { c })
            .collect();
        send(
            &channel,
            format!("C{:04o} {size} {shown}\n", writing.mode & 0o7777).as_bytes(),
        )
        .await?;
        acknowledged(&mut channel, &mut pending).await?;
        let mut buffer = vec![0u8; 64 * 1024];
        let mut left = size;
        while left > 0 {
            let count = std::io::Read::read(&mut writing.file, &mut buffer)
                .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
            if count == 0 {
                return Err(StatusCode::Failure.with_message("The file being sent got shorter."));
            }
            let count = count.min(left as usize);
            send(&channel, &buffer[..count]).await?;
            left -= count as u64;
        }
        send(&channel, &[0]).await?;
        acknowledged(&mut channel, &mut pending).await?;
        let _ = channel.eof().await;
        let _ = channel.close().await;
        Ok(())
    }
}

impl Handler for Scp {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported.with_message("SCP cannot do this.")
    }

    async fn init(&mut self, version: u32, _: HashMap<String, String>) -> Answer<Version> {
        if version < 3 {
            return Err(StatusCode::OpUnsupported.with_message("SFTP version 3 is required."));
        }
        let mut answer = Version::new();
        answer
            .extensions
            .insert("posix-rename@openssh.com".into(), "1".into());
        Ok(answer)
    }

    async fn realpath(&mut self, id: u32, path: String) -> Answer<Name> {
        Ok(Name {
            id,
            files: vec![File::dummy(self.path(&path)?)],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Answer<Attrs> {
        Ok(Attrs {
            id,
            attrs: self.attributes(&path).await?,
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Answer<Attrs> {
        self.stat(id, path).await
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Answer<Attrs> {
        let attrs = match self.handles.get_mut(&handle) {
            Some(Opened::Reading(reading)) => reading.attrs.clone(),
            Some(Opened::Writing(writing)) => {
                let mut attrs = FileAttributes::empty();
                attrs.size = writing.file.metadata().ok().map(|m| m.len());
                attrs.permissions = Some(0o100000 | (writing.mode & 0o7777));
                attrs
            }
            Some(Opened::Folder(_)) => folder_attributes(),
            None => return Err(StatusCode::Failure.with_message("No such handle.")),
        };
        Ok(Attrs { id, attrs })
    }

    async fn setstat(&mut self, id: u32, path: String, attrs: FileAttributes) -> Answer<Status> {
        self.apply(&path, &attrs).await?;
        Ok(ok(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
        attrs: FileAttributes,
    ) -> Answer<Status> {
        match self.handles.get_mut(&handle) {
            // Kept for when the file is sent.
            Some(Opened::Writing(writing)) => {
                if attrs.size.is_some() {
                    return Err(StatusCode::OpUnsupported
                        .with_message("SCP cannot change a file's length."));
                }
                if let Some(mode) = attrs.permissions {
                    writing.mode = mode;
                }
                if attrs.mtime.is_some() {
                    writing.mtime = attrs.mtime;
                }
                Ok(ok(id))
            }
            _ => Err(StatusCode::OpUnsupported
                .with_message("SCP can change a file only while it is being written.")),
        }
    }

    async fn opendir(&mut self, id: u32, path: String) -> Answer<Handle> {
        let path = self.path(&path)?;
        let output = command(
            &self.ssh,
            &format!(
                "[ -d {0} ] || {{ echo 'Not a folder, or no such file.' >&2; exit 20; }}; TZ=UTC0 LC_ALL=C ls -lanL -- {0}",
                quote(&path)
            ),
        )
        .await?;
        // A link that leads nowhere makes ls complain and fail, but it still lists the rest.
        if output.status != Some(0) && (output.status == Some(20) || output.out.is_empty()) {
            return Err(refusal(&output.err, "The folder could not be listed."));
        }
        let at = now();
        let entries = String::from_utf8_lossy(&output.out)
            .lines()
            .filter_map(|line| listed(line, at))
            .collect();
        let handle = self.keep(Opened::Folder(entries))?;
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Answer<Name> {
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
        attrs: FileAttributes,
    ) -> Answer<Handle> {
        let path = self.path(&filename)?;
        let writing = pflags.contains(OpenFlags::WRITE) || pflags.contains(OpenFlags::APPEND);
        let opened = if writing {
            if pflags.contains(OpenFlags::READ) || pflags.contains(OpenFlags::APPEND) {
                return Err(StatusCode::OpUnsupported.with_message(
                    "SCP writes a whole file; it cannot add to or change part of one.",
                ));
            }
            let exists = self.exists(&path).await?;
            if pflags.contains(OpenFlags::EXCLUDE) && exists {
                return Err(StatusCode::Failure.with_message("The file already exists."));
            }
            if exists && !pflags.contains(OpenFlags::TRUNCATE) {
                return Err(StatusCode::OpUnsupported
                    .with_message("SCP replaces a whole file; it cannot change part of one."));
            }
            if !exists && !pflags.contains(OpenFlags::CREATE) {
                return Err(StatusCode::NoSuchFile.with_message("No such file."));
            }
            let mut random = [0u8; 12];
            getrandom::fill(&mut random)
                .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
            let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
            let local = std::env::temp_dir().join(format!("linxterm-scp-{name}.part"));
            let mut options = std::fs::OpenOptions::new();
            options.read(true).write(true).create_new(true);
            // Only this account may read what is being sent.
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let file = options
                .open(&local)
                .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
            Opened::Writing(Writing {
                path,
                file,
                local,
                mode: attrs.permissions.unwrap_or(0o644),
                mtime: None,
            })
        } else {
            Opened::Reading(Box::new(self.open_reading(&path).await?))
        };
        let handle = self.keep(opened)?;
        Ok(Handle { id, handle })
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Answer<Data> {
        let Some(Opened::Reading(reading)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        if offset < reading.at {
            return Err(StatusCode::OpUnsupported
                .with_message("SCP reads a file only from its start onwards."));
        }
        if offset >= reading.size {
            return Err(StatusCode::Eof.into());
        }
        let wanted = (len as usize).min(MOST_READ);
        // Skips forward to the offset asked for, then gathers what was asked.
        loop {
            let skip = (offset - reading.at).min(reading.pending.len() as u64) as usize;
            reading.pending.drain(..skip);
            reading.at += skip as u64;
            let left = (reading.size - reading.at) as usize;
            if reading.at == offset && reading.pending.len() >= wanted.min(left) {
                break;
            }
            more(&mut reading.channel, &mut reading.pending).await?;
        }
        let left = (reading.size - reading.at) as usize;
        let count = wanted.min(left).min(reading.pending.len());
        let data: Vec<u8> = reading.pending.drain(..count).collect();
        reading.at += count as u64;
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Answer<Status> {
        let Some(Opened::Writing(writing)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        writing
            .file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| writing.file.write_all(&data))
            .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?;
        Ok(ok(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Answer<Status> {
        match self.handles.remove(&handle) {
            Some(Opened::Folder(_)) => Ok(ok(id)),
            Some(Opened::Reading(mut reading)) => {
                // A file read to its end is acknowledged, as scp expects; otherwise it is dropped.
                if reading.at == reading.size {
                    if reading.pending.is_empty() {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(5),
                            more(&mut reading.channel, &mut reading.pending),
                        )
                        .await;
                    }
                    let _ = send(&reading.channel, &[0]).await;
                    let _ = reading.channel.eof().await;
                }
                let _ = reading.channel.close().await;
                Ok(ok(id))
            }
            Some(Opened::Writing(mut writing)) => {
                let sent = self.upload(&mut writing).await;
                drop(writing.file);
                let _ = std::fs::remove_file(&writing.local);
                sent.map(|_| ok(id))
            }
            None => Err(StatusCode::Failure.with_message("No such handle.")),
        }
    }

    async fn remove(&mut self, id: u32, filename: String) -> Answer<Status> {
        let path = self.path(&filename)?;
        must(
            &self.ssh,
            &format!(
                "if [ -d {0} ] && [ ! -h {0} ]; then echo 'That is a folder.' >&2; exit 21; fi; rm -- {0}",
                quote(&path)
            ),
            "The file could not be deleted.",
        )
        .await?;
        Ok(ok(id))
    }

    async fn mkdir(&mut self, id: u32, path: String, _: FileAttributes) -> Answer<Status> {
        let path = self.path(&path)?;
        must(
            &self.ssh,
            &format!("mkdir -- {}", quote(&path)),
            "The folder could not be made.",
        )
        .await?;
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Answer<Status> {
        let path = self.path(&path)?;
        must(
            &self.ssh,
            &format!("rmdir -- {}", quote(&path)),
            "The folder could not be deleted.",
        )
        .await?;
        Ok(ok(id))
    }

    async fn rename(&mut self, id: u32, oldpath: String, newpath: String) -> Answer<Status> {
        self.rename_to(&oldpath, &newpath, false).await?;
        Ok(ok(id))
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Answer<Packet> {
        if request != "posix-rename@openssh.com" {
            return Err(self.unimplemented());
        }
        let text = |at: &mut usize| -> Option<String> {
            let length = u32::from_be_bytes(data.get(*at..*at + 4)?.try_into().ok()?) as usize;
            let value = data.get(*at + 4..*at + 4 + length)?;
            *at += 4 + length;
            String::from_utf8(value.to_vec()).ok()
        };
        let mut at = 0;
        let (Some(from), Some(to)) = (text(&mut at), text(&mut at)) else {
            return Err(StatusCode::BadMessage.with_message("A rename needs two paths."));
        };
        self.rename_to(&from, &to, true).await?;
        Ok(Packet::Status(ok(id)))
    }
}
