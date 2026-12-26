//! An SFTP version 3 server over the signed-in user's own files, with that user's rights.
//!
//! On Windows, paths look like Windows OpenSSH's: `/C:/Users/me`, and `/` lists the drives.
//! Elsewhere they are the system's own paths. Links are reported as what they point to.
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, Status,
    StatusCode, Version,
};
use russh_sftp::server::{Handler, StatusReply};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// Open files and folders a client may hold at once.
pub const MOST_HANDLES: usize = 256;
/// Largest read answered at once.
pub const MOST_READ: u32 = 256 * 1024;
const PAGE: usize = 128;

enum Opened {
    /// The file, and whether it was opened to be changed: only then is there anything to bring to
    /// the disk, and Windows refuses to for a file opened to be read.
    File(std::fs::File, bool),
    Folder(Vec<File>),
}

pub struct Files {
    home: String,
    handles: HashMap<SftpHandle, Opened>,
    next: u64,
    /// Started when the controls are first asked for.
    #[cfg(windows)]
    automation: Option<std::sync::Arc<crate::controls::Automation>>,
}

fn failure(error: std::io::Error) -> StatusReply {
    let code = match error.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    };
    code.with_message(error.to_string())
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

/// `/a/./b/../c` as `/a/c`, relative paths taken from `home`.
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

/// The local path for a normalized remote path; `None` is Windows's list of drives.
#[cfg(windows)]
pub fn local(remote: &str) -> Result<Option<PathBuf>, StatusReply> {
    let mut parts = remote
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty());
    let Some(drive) = parts.next() else {
        return Ok(None);
    };
    let bytes = drive.as_bytes();
    if bytes.len() != 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return Err(StatusCode::NoSuchFile.with_message("Paths start with a drive, such as /C:/."));
    }
    let mut path = PathBuf::from(format!("{}\\", drive.to_ascii_uppercase()));
    for part in parts {
        path.push(part);
    }
    Ok(Some(path))
}
#[cfg(not(windows))]
pub fn local(remote: &str) -> Result<Option<PathBuf>, StatusReply> {
    Ok(Some(PathBuf::from(remote)))
}

/// A local path as the client sees it.
#[cfg(windows)]
pub fn remote(path: &std::path::Path) -> String {
    format!("/{}", path.to_string_lossy().replace('\\', "/"))
}
#[cfg(not(windows))]
pub fn remote(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(windows)]
fn drives() -> Vec<File> {
    let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| {
            let mut attrs = FileAttributes::empty();
            attrs.set_dir(true);
            attrs.permissions = Some(attrs.permissions.unwrap_or(0) | 0o755);
            File::new(format!("{}:", (b'A' + i) as char), attrs)
        })
        .collect()
}
#[cfg(not(windows))]
fn drives() -> Vec<File> {
    Vec::new()
}

fn folder_attributes() -> FileAttributes {
    let mut attrs = FileAttributes::empty();
    attrs.set_dir(true);
    attrs.permissions = Some(attrs.permissions.unwrap_or(0) | 0o755);
    attrs
}

impl Files {
    /// Relative paths start from `home`, normally the user's profile folder.
    pub fn new(home: &std::path::Path) -> Self {
        Self {
            home: normalize(&remote(home), "/"),
            handles: HashMap::new(),
            next: 0,
            #[cfg(windows)]
            automation: None,
        }
    }
    pub fn for_user() -> Self {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }));
        Self::new(&home)
    }
    fn path(&self, remote: &str) -> Result<Option<PathBuf>, StatusReply> {
        if remote.contains('\0') {
            return Err(StatusCode::BadMessage.with_message("Paths cannot contain NUL."));
        }
        local(&normalize(remote, &self.home))
    }
    fn file_path(&self, remote: &str) -> Result<PathBuf, StatusReply> {
        self.path(remote)?.ok_or_else(|| {
            StatusCode::PermissionDenied.with_message("The list of drives cannot be changed.")
        })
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
    fn attributes(&self, remote: &str) -> Result<FileAttributes, StatusReply> {
        match self.path(remote)? {
            None => Ok(folder_attributes()),
            Some(path) => std::fs::metadata(path)
                .map(|m| FileAttributes::from(&m))
                .map_err(failure),
        }
    }
    fn apply(
        &self,
        path: &std::path::Path,
        file: Option<&std::fs::File>,
        attrs: &FileAttributes,
    ) -> Result<(), StatusReply> {
        if let Some(size) = attrs.size {
            let opened;
            let file = match file {
                Some(file) => file,
                None => {
                    opened = std::fs::OpenOptions::new()
                        .write(true)
                        .open(path)
                        .map_err(failure)?;
                    &opened
                }
            };
            file.set_len(size).map_err(failure)?;
        }
        if let Some(mtime) = attrs.mtime {
            let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(u64::from(mtime));
            let times = std::fs::FileTimes::new().set_modified(modified);
            let opened;
            let file = match file {
                Some(file) => file,
                None => {
                    opened = std::fs::OpenOptions::new()
                        .write(true)
                        .open(path)
                        .map_err(failure)?;
                    &opened
                }
            };
            let _ = file.set_times(times);
        }
        if let Some(mode) = attrs.permissions {
            // Windows keeps only "read-only"; it follows the owner's write bit.
            if let Ok(metadata) = std::fs::metadata(path) {
                let mut permissions = metadata.permissions();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    permissions.set_mode(mode & 0o7777);
                }
                #[cfg(not(unix))]
                permissions.set_readonly(mode & 0o200 == 0);
                std::fs::set_permissions(path, permissions).map_err(failure)?;
            }
        }
        Ok(())
    }
    fn rename_to(&self, from: &str, to: &str, replace: bool) -> Result<(), StatusReply> {
        let from = self.file_path(from)?;
        let to = self.file_path(to)?;
        if !replace && std::fs::symlink_metadata(&to).is_ok() {
            return Err(StatusCode::Failure.with_message("The destination already exists."));
        }
        std::fs::rename(from, to).map_err(failure)
    }
}

fn string(data: &[u8], at: &mut usize) -> Option<String> {
    let length = u32::from_be_bytes(data.get(*at..*at + 4)?.try_into().ok()?) as usize;
    let text = data.get(*at + 4..*at + 4 + length)?;
    *at += 4 + length;
    String::from_utf8(text.to_vec()).ok()
}

impl Handler for Files {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported.with_message("The LinXTerm file helper does not do this.")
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
        if cfg!(windows) {
            answer
                .extensions
                .insert(crate::TYPE_EXTENSION.into(), "1".into());
            answer
                .extensions
                .insert(crate::CONTROLS_EXTENSION.into(), "1".into());
            answer
                .extensions
                .insert(crate::CONTROL_ACT_EXTENSION.into(), "1".into());
            answer
                .extensions
                .insert(crate::MONITOR_EXTENSION.into(), "1".into());
        }
        Ok(answer)
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        Ok(Name {
            id,
            files: vec![File::dummy(normalize(&path, &self.home))],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        Ok(Attrs {
            id,
            attrs: self.attributes(&path)?,
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        Ok(Attrs {
            id,
            attrs: self.attributes(&path)?,
        })
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, Self::Error> {
        match self.handles.get(&handle) {
            Some(Opened::File(file, _)) => Ok(Attrs {
                id,
                attrs: FileAttributes::from(&file.metadata().map_err(failure)?),
            }),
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
        let path = self.file_path(&path)?;
        self.apply(&path, None, &attrs)?;
        Ok(ok(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
        attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        match self.handles.get(&handle) {
            Some(Opened::File(file, _)) => {
                let file = file.try_clone().map_err(failure)?;
                // The path is only needed for permissions, which need a name; files keep theirs.
                self.apply(
                    std::path::Path::new(""),
                    Some(&file),
                    &FileAttributes {
                        permissions: None,
                        ..attrs
                    },
                )?;
                Ok(ok(id))
            }
            _ => Err(StatusCode::Failure.with_message("No such file handle.")),
        }
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let entries = match self.path(&path)? {
            None => drives(),
            Some(folder) => {
                let mut entries = Vec::new();
                for entry in std::fs::read_dir(folder).map_err(failure)? {
                    let entry = entry.map_err(failure)?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    // What a link points to; a broken link still lists, with its own details.
                    let attrs = match std::fs::metadata(entry.path()).or_else(|_| entry.metadata())
                    {
                        Ok(metadata) => FileAttributes::from(&metadata),
                        Err(_) => FileAttributes::empty(),
                    };
                    entries.push(File::new(name, attrs));
                }
                entries
            }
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
        attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let path = self.file_path(&filename)?;
        let changes = pflags.contains(OpenFlags::WRITE) || pflags.contains(OpenFlags::APPEND);
        let mut options = std::fs::OpenOptions::new();
        options
            .read(pflags.contains(OpenFlags::READ))
            .write(changes)
            .append(pflags.contains(OpenFlags::APPEND));
        if pflags.contains(OpenFlags::CREATE) {
            if pflags.contains(OpenFlags::EXCLUDE) {
                options.create_new(true);
            } else {
                options.create(true);
            }
        }
        if pflags.contains(OpenFlags::TRUNCATE) {
            options.truncate(true);
        }
        let file = options.open(&path).map_err(failure)?;
        if pflags.contains(OpenFlags::CREATE) && attrs.permissions.is_some() {
            let _ = self.apply(
                &path,
                None,
                &FileAttributes {
                    size: None,
                    mtime: None,
                    ..attrs
                },
            );
        }
        let handle = self.keep(Opened::File(file, changes))?;
        Ok(Handle { id, handle })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let Some(Opened::File(file, _)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        file.seek(SeekFrom::Start(offset)).map_err(failure)?;
        let mut data = vec![0u8; len.min(MOST_READ) as usize];
        let mut filled = 0;
        while filled < data.len() {
            match file.read(&mut data[filled..]).map_err(failure)? {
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
        let Some(Opened::File(file, _)) = self.handles.get_mut(&handle) else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        file.seek(SeekFrom::Start(offset)).map_err(failure)?;
        file.write_all(&data).map_err(failure)?;
        Ok(ok(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        match self.handles.remove(&handle) {
            Some(Opened::File(file, true)) => file.sync_all().map(|_| ok(id)).map_err(failure),
            Some(Opened::File(_, false)) => Ok(ok(id)),
            Some(Opened::Folder(_)) => Ok(ok(id)),
            None => Err(StatusCode::Failure.with_message("No such handle.")),
        }
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        std::fs::remove_file(self.file_path(&filename)?).map_err(failure)?;
        Ok(ok(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _: FileAttributes,
    ) -> Result<Status, Self::Error> {
        std::fs::create_dir(self.file_path(&path)?).map_err(failure)?;
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        std::fs::remove_dir(self.file_path(&path)?).map_err(failure)?;
        Ok(ok(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: String,
        newpath: String,
    ) -> Result<Status, Self::Error> {
        self.rename_to(&oldpath, &newpath, false)?;
        Ok(ok(id))
    }

    async fn extended(
        &mut self,
        id: u32,
        request: String,
        data: Vec<u8>,
    ) -> Result<Packet, Self::Error> {
        if request == crate::TYPE_EXTENSION {
            let mut at = 0;
            let Some(text) = string(&data, &mut at) else {
                return Err(StatusCode::BadMessage.with_message("Typing needs text."));
            };
            if text.chars().count() > crate::MOST_TYPED {
                return Err(
                    StatusCode::BadMessage.with_message("Type at most 4096 characters at once.")
                );
            }
            type_text(&text).map_err(|e| StatusCode::Failure.with_message(e))?;
            return Ok(Packet::Status(ok(id)));
        }
        if request == crate::MONITOR_EXTENSION && cfg!(windows) {
            let mut at = 0;
            let processes = string(&data, &mut at)
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .is_some_and(|asked| asked["processes"] == true);
            // Off the thread that serves files: reading every process takes a moment.
            let text = tokio::task::spawn_blocking(move || crate::monitor::sample(processes))
                .await
                .map_err(|e| StatusCode::Failure.with_message(e.to_string()))?
                .into_bytes();
            let mut data = (text.len() as u32).to_be_bytes().to_vec();
            data.extend(text);
            return Ok(Packet::ExtendedReply(russh_sftp::protocol::ExtendedReply {
                id,
                data,
            }));
        }
        if request == crate::CONTROLS_EXTENSION || request == crate::CONTROL_ACT_EXTENSION {
            let mut at = 0;
            let asked = string(&data, &mut at)
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .ok_or_else(|| StatusCode::BadMessage.with_message("The request is not JSON."))?;
            return self
                .controls(id, request == crate::CONTROLS_EXTENSION, asked)
                .await;
        }
        if request != "posix-rename@openssh.com" {
            return Err(self.unimplemented());
        }
        let mut at = 0;
        let (Some(from), Some(to)) = (string(&data, &mut at), string(&data, &mut at)) else {
            return Err(StatusCode::BadMessage.with_message("A rename needs two paths."));
        };
        self.rename_to(&from, &to, true)?;
        Ok(Packet::Status(ok(id)))
    }
}

impl Files {
    /// Reads the controls of the remote desktop, or acts on one: checked first, then done on the
    /// thread that owns UI Automation, off the one that serves files.
    #[cfg(windows)]
    async fn controls(
        &mut self,
        id: u32,
        read: bool,
        asked: serde_json::Value,
    ) -> Result<Packet, StatusReply> {
        use crate::controls;
        let refused = |message: String| StatusCode::BadMessage.with_message(message);
        let failed = |message: String| StatusCode::Failure.with_message(message);
        let automation = self
            .automation
            .get_or_insert_with(|| std::sync::Arc::new(controls::Automation::start()))
            .clone();
        if read {
            let scope = controls::scope(&asked).map_err(refused)?;
            let tree = tokio::task::spawn_blocking(move || automation.read(scope))
                .await
                .map_err(|e| failed(e.to_string()))?
                .map_err(failed)?;
            let text = tree.to_string().into_bytes();
            let mut data = (text.len() as u32).to_be_bytes().to_vec();
            data.extend(text);
            return Ok(Packet::ExtendedReply(russh_sftp::protocol::ExtendedReply {
                id,
                data,
            }));
        }
        let action = controls::action(&asked).map_err(refused)?;
        tokio::task::spawn_blocking(move || automation.act(action))
            .await
            .map_err(|e| failed(e.to_string()))?
            .map_err(failed)?;
        Ok(Packet::Status(ok(id)))
    }
    #[cfg(not(windows))]
    async fn controls(
        &mut self,
        _: u32,
        _: bool,
        _: serde_json::Value,
    ) -> Result<Packet, StatusReply> {
        Err(StatusCode::OpUnsupported.with_message("Controls are read on Windows only."))
    }
}

/// Types text into the window in front, in this user's session, with Windows' Unicode input, so
/// every character arrives whatever the keyboard layout. Return, Tab and Backspace go as keys.
#[cfg(windows)]
fn type_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        VK_BACK, VK_RETURN, VK_TAB,
    };
    let key = |vk: u16, scan: u16, flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut inputs = Vec::new();
    let mut previous_cr = false;
    for c in text.chars() {
        if c == '\n' && previous_cr {
            previous_cr = false;
            continue;
        }
        previous_cr = c == '\r';
        let vk = match c {
            '\r' | '\n' => Some(VK_RETURN),
            '\t' => Some(VK_TAB),
            '\u{8}' => Some(VK_BACK),
            c if c.is_control() => {
                return Err(
                    "Control characters other than Return, Tab and Backspace are not typed.".into(),
                )
            }
            _ => None,
        };
        match vk {
            Some(vk) => {
                inputs.push(key(vk, 0, 0));
                inputs.push(key(vk, 0, KEYEVENTF_KEYUP));
            }
            None => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units).iter() {
                    inputs.push(key(0, *unit, KEYEVENTF_UNICODE));
                    inputs.push(key(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
            }
        }
    }
    for chunk in inputs.chunks(64) {
        let sent = unsafe {
            SendInput(
                chunk.len() as u32,
                chunk.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if sent as usize != chunk.len() {
            return Err("Windows did not take the typing: another program may be in front, such as a sign-in prompt.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

#[cfg(not(windows))]
fn type_text(_: &str) -> Result<(), String> {
    Err("Typing is offered on Windows only.".into())
}
