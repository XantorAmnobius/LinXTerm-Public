//! X11 on this computer: finding an X server, starting one that is installed, and a display for
//! SSH's X11 forwarding. LinXTerm bundles no X server: on Windows it uses VcXsrv, Xming or
//! Cygwin/X when installed (X410 is started by the person), on Linux the desktop's own display.
//!
//! An X server LinXTerm starts gets a cookie of LinXTerm's making, so nothing without it may draw
//! or read keys. SSH on Windows has no xauth to learn that cookie, so forwarded programs reach the
//! X server through a display proxy on this computer's loopback address, which puts the cookie
//! in. Any program on this computer may use that display while it runs, as with an X server whose
//! access control is off; nothing from the network can.
use serde::Serialize;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const COOKIE_NAME: &[u8] = b"MIT-MAGIC-COOKIE-1";
const MOST_CONNECTIONS: usize = 64;

/// An X server this computer has, or the desktop's own display.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    /// vcxsrv, xming, cygwin, x410 or system.
    pub kind: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<PathBuf>,
    /// Whether LinXTerm can start it; X410 and the system's display start by themselves.
    pub startable: bool,
    /// The system's display, as DISPLAY names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

/// The X servers this computer has, the best first.
pub fn detect() -> Vec<Found> {
    let mut found = Vec::new();
    if cfg!(windows) {
        let program_files = |var: &str| std::env::var_os(var).map(PathBuf::from);
        let mut candidates: Vec<(&str, &str, PathBuf)> = Vec::new();
        for base in [
            program_files("ProgramFiles"),
            program_files("ProgramFiles(x86)"),
        ]
        .into_iter()
        .flatten()
        {
            candidates.push(("vcxsrv", "VcXsrv", base.join("VcXsrv").join("vcxsrv.exe")));
            candidates.push(("xming", "Xming", base.join("Xming").join("Xming.exe")));
        }
        for root in ["C:\\cygwin64", "C:\\cygwin"] {
            candidates.push((
                "cygwin",
                "Cygwin/X",
                Path::new(root).join("bin").join("XWin.exe"),
            ));
        }
        for (kind, name, program) in candidates {
            if program.is_file() && !found.iter().any(|f: &Found| f.kind == kind) {
                found.push(Found {
                    kind: kind.into(),
                    name: name.into(),
                    program: Some(program),
                    startable: true,
                    display: None,
                });
            }
        }
        if let Some(apps) = std::env::var_os("LOCALAPPDATA")
            .map(|a| PathBuf::from(a).join("Microsoft").join("WindowsApps"))
        {
            let program = apps.join("X410.exe");
            if program.exists() {
                found.push(Found {
                    kind: "x410".into(),
                    name: "X410".into(),
                    program: Some(program),
                    startable: false,
                    display: Some("127.0.0.1:0.0".into()),
                });
            }
        }
    } else if let Some(display) = std::env::var("DISPLAY")
        .ok()
        .filter(|d| parse_display(d).is_some())
    {
        found.push(Found {
            kind: "system".into(),
            name: "This desktop's X display".into(),
            program: None,
            startable: false,
            display: Some(display),
        });
    }
    found
}

/// Display numbers run from 0 to below this, as in OpenSSH. Windows keeps blocks of a hundred ports for itself,
/// chosen anew at each start, and they can hold all of the first sixty-four.
const DISPLAYS: u32 = 1000;

/// Where a display is: a host for TCP (none for this computer's socket) and the display number.
pub fn parse_display(display: &str) -> Option<(Option<String>, u32)> {
    let (host, rest) = display.rsplit_once(':')?;
    let number: u32 = rest.split('.').next()?.parse().ok()?;
    if number >= DISPLAYS {
        return None;
    }
    let host = host.trim_start_matches('[').trim_end_matches(']');
    Some((
        (!host.is_empty() && host != "unix").then(|| host.to_string()),
        number,
    ))
}

pub fn new_cookie() -> Result<[u8; 16], String> {
    let mut cookie = [0u8; 16];
    getrandom::fill(&mut cookie).map_err(|e| e.to_string())?;
    Ok(cookie)
}

pub(crate) fn hostname() -> String {
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        if !name.trim().is_empty() {
            return name.trim().to_string();
        }
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "localhost".into())
}

/// An Xauthority file holding one cookie for `display`, for this computer's socket and for
/// 127.0.0.1, readable by this account alone on Linux.
pub fn write_authority(path: &Path, display: u32, cookie: &[u8; 16]) -> Result<(), String> {
    let mut bytes = Vec::new();
    let number = display.to_string();
    let host = hostname();
    // Any address too (FamilyWild), for clients that name this computer another way.
    for (family, address) in [
        (256u16, host.as_bytes()),
        (0u16, &[127u8, 0, 0, 1][..]),
        (65535u16, &[][..]),
    ] {
        bytes.extend_from_slice(&family.to_be_bytes());
        for field in [address, number.as_bytes(), COOKIE_NAME, &cookie[..]] {
            bytes.extend_from_slice(&(field.len() as u16).to_be_bytes());
            bytes.extend_from_slice(field);
        }
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, &bytes).map_err(|e| format!("Cannot write the X cookie: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A display number from `from` whose TCP port is free on this computer.
pub fn free_display(from: u32) -> Option<u32> {
    (from..DISPLAYS).find(|n| TcpListener::bind((Ipv4Addr::LOCALHOST, 6000 + *n as u16)).is_ok())
}

/// The arguments that start an installed X server on `display` with LinXTerm's cookie file.
pub fn server_arguments(
    kind: &str,
    display: u32,
    authority: &Path,
    query: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut args = vec![format!(":{display}")];
    match query {
        // XDMCP: the X server asks the host for a login, in a window of its own.
        Some(host) => args.extend(["-query".into(), host.into(), "-once".into()]),
        None => args.extend(["-multiwindow".into(), "-clipboard".into()]),
    }
    match kind {
        "vcxsrv" => args.push("-wgl".into()),
        "xming" => {}
        "cygwin" => args.extend(["-listen".into(), "tcp".into()]),
        _ => return Err("LinXTerm cannot start this X server; start it yourself.".into()),
    }
    if query.is_none() {
        args.extend(["-auth".into(), authority.to_string_lossy().into_owned()]);
    }
    Ok(args)
}

/// The program on PATH, if there is one.
fn on_path(name: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe")]
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|folder| names.iter().map(move |n| folder.join(n)))
        .find(|p| p.is_file())
}

/// A display number from `from` that no X server holds here, by lock file, socket or TCP port.
fn unused_display(from: u32) -> Option<u32> {
    (from..DISPLAYS).find(|n| {
        !Path::new(&format!("/tmp/.X{n}-lock")).exists()
            && !Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
            && TcpListener::bind((Ipv4Addr::LOCALHOST, 6000 + *n as u16)).is_ok()
    })
}

/// The arguments of a nested X server on Linux asking `host` for a login.
pub fn nested_xdmcp_arguments(display: u32, host: &str, port: u16) -> Vec<String> {
    let mut args = vec![format!(":{display}")];
    // Before -query: the X server finds the host's address with the port set at that moment.
    if port != 177 {
        args.extend(["-port".into(), port.to_string()]);
    }
    args.extend([
        "-query".into(),
        host.into(),
        "-once".into(),
        "-listen".into(),
        "tcp".into(),
        "-screen".into(),
        "1280x800".into(),
    ]);
    args
}

/// The X server, and its arguments, for an XDMCP session to `host`: an installed one on
/// Windows, Xephyr or Xnest on Linux, on a display no other X server holds.
pub fn xdmcp_command(host: &str, port: u16) -> Result<(String, Vec<String>), String> {
    if host.is_empty()
        || host.starts_with('-')
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Give the host to ask for a login.".into());
    }
    if cfg!(windows) {
        let found = detect().into_iter().find(|f| f.startable).ok_or(
            "XDMCP needs an X server on this computer: install VcXsrv, Xming or Cygwin/X, and LinXTerm starts it for the session.",
        )?;
        let display = unused_display(0).ok_or("No X display number is free.")?;
        let mut args = server_arguments(&found.kind, display, Path::new(""), Some(host))?;
        // Before -query: the X server finds the host's address with the port set at that moment.
        if port != 177 {
            args.splice(1..1, ["-port".to_string(), port.to_string()]);
        }
        let program = found.program.ok_or("The X server's program is missing.")?;
        return Ok((program.to_string_lossy().into_owned(), args));
    }
    let program = on_path("Xephyr").or_else(|| on_path("Xnest")).ok_or(
        "XDMCP needs a nested X server: install Xephyr (the package xserver-xephyr) or Xnest.",
    )?;
    let display = unused_display(1).ok_or("No X display number is free.")?;
    Ok((
        program.to_string_lossy().into_owned(),
        nested_xdmcp_arguments(display, host, port),
    ))
}

/// The key VNC servers obscure a stored password with, as TigerVNC's vncpasswd does.
const VNC_OBSCURING_KEY: [u8; 8] = [23, 82, 107, 6, 35, 78, 88, 7];

/// A VNC password file's eight bytes for `password` (its first eight characters count).
pub fn vnc_password_file(password: &[u8]) -> [u8; 8] {
    let mut block = [0u8; 16];
    for (slot, byte) in block.iter_mut().zip(password.iter().take(8)) {
        *slot = *byte;
    }
    let obscured = crate::vnc::wire::vnc_response(&VNC_OBSCURING_KEY, &block);
    let mut out = [0u8; 8];
    out.copy_from_slice(&obscured[..8]);
    out
}

/// Xvnc, an X server whose screen LinXTerm draws in a tab with its own VNC view: the system's on
/// Linux, and Cygwin's on Windows (its tigervnc-server package).
pub fn xvnc() -> Option<PathBuf> {
    if cfg!(windows) {
        ["C:\\cygwin64", "C:\\cygwin"]
            .iter()
            .map(|root| Path::new(root).join("bin").join("Xvnc.exe"))
            .find(|p| p.is_file())
            .or_else(|| on_path("Xvnc"))
    } else {
        on_path("Xvnc")
    }
}

/// A Windows path as Cygwin's programs read it: C:\\Users\\a becomes /cygdrive/c/Users/a. Other
/// paths are left as they are.
pub fn cygwin_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        format!(
            "/cygdrive/{}/{}",
            (bytes[0] as char).to_ascii_lowercase(),
            text[3..].replace('\\', "/")
        )
    } else {
        text.into_owned()
    }
}

/// An X desktop LinXTerm draws in a tab: Xvnc on a free display, its screen offered on loopback
/// alone with a password of LinXTerm's making, and X programs let in only with LinXTerm's cookie
/// (and, for an XDMCP login, the one the host's display manager arranges).
pub struct InTab {
    pub program: String,
    pub arguments: Vec<String>,
    pub display: u32,
    pub vnc_port: u16,
    pub password: zeroize::Zeroizing<String>,
    /// The X server's cookie, for LinXTerm itself.
    pub cookie: [u8; 16],
    /// The password file and the cookie file, removed with the tab.
    pub files: Vec<PathBuf>,
}

fn free_port() -> Option<u16> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .ok()?
        .local_addr()
        .ok()
        .map(|a| a.port())
}

fn new_password() -> Result<zeroize::Zeroizing<String>, String> {
    const LETTERS: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut raw = [0u8; 8];
    getrandom::fill(&mut raw).map_err(|e| e.to_string())?;
    Ok(zeroize::Zeroizing::new(
        raw.iter()
            .map(|b| LETTERS[*b as usize % LETTERS.len()] as char)
            .collect(),
    ))
}

/// The arguments of Xvnc for a desktop in a tab, asking `query` for a login when given.
pub fn in_tab_arguments(
    display: u32,
    vnc_port: u16,
    password_file: &Path,
    authority: &Path,
    query: Option<(&str, u16)>,
    size: (u32, u32),
) -> Vec<String> {
    let mut args = vec![format!(":{display}")];
    if let Some((host, port)) = query {
        // Before -query: the X server finds the host's address with the port set at that moment.
        if port != 177 {
            args.extend(["-port".into(), port.to_string()]);
        }
        args.extend(["-query".into(), host.into(), "-once".into()]);
        // The host's programs draw on this X server over TCP.
        args.extend(["-listen".into(), "tcp".into()]);
    }
    args.extend([
        "-auth".into(),
        authority.to_string_lossy().into_owned(),
        "-localhost".into(),
        "-rfbport".into(),
        vnc_port.to_string(),
        "-SecurityTypes".into(),
        "VncAuth".into(),
        "-PasswordFile".into(),
        password_file.to_string_lossy().into_owned(),
        "-geometry".into(),
        format!("{}x{}", size.0.clamp(640, 7680), size.1.clamp(480, 4320)),
        "-depth".into(),
        "24".into(),
        "-AlwaysShared=0".into(),
    ]);
    args
}

/// Stops the X desktop of a tab: the X server named in the display's lock file, only if it is the
/// one started with `marker` (its password file) on its command line. An X server takes a hang-up
/// as a reset, so it is told to end.
pub fn stop_in_tab(display: u32, marker: &Path) {
    if cfg!(windows) {
        return;
    }
    let Ok(text) = std::fs::read_to_string(format!("/tmp/.X{display}-lock")) else {
        return;
    };
    let Ok(pid) = text.trim().parse::<u32>() else {
        return;
    };
    let ours = std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|line| String::from_utf8_lossy(&line).contains(marker.to_string_lossy().as_ref()))
        .unwrap_or(false);
    if ours {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Plans an X desktop in a tab in `folder`, LinXTerm's own, when Xvnc is installed.
pub fn plan_in_tab(folder: &Path, query: Option<(&str, u16)>) -> Result<Option<InTab>, String> {
    let Some(program) = xvnc() else {
        return Ok(None);
    };
    if let Some((host, _)) = query {
        if host.is_empty()
            || host.starts_with('-')
            || host.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err("Give the host to ask for a login.".into());
        }
    }
    let display = unused_display(1).ok_or("No X display number is free.")?;
    let vnc_port = free_port().ok_or("No port is free for the desktop's screen.")?;
    let password = new_password()?;
    std::fs::create_dir_all(folder).map_err(|e| format!("Cannot make LinXTerm's X folder: {e}"))?;
    let stem = format!("display-{display}-{}", std::process::id());
    let password_file = folder.join(format!("{stem}.passwd"));
    let authority = folder.join(format!("{stem}.auth"));
    let cookie = new_cookie()?;
    write_authority(&authority, display, &cookie)?;
    std::fs::write(&password_file, vnc_password_file(password.as_bytes()))
        .map_err(|e| format!("Cannot write the desktop's password file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&password_file, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    // Cygwin's Xvnc on Windows reads paths in Cygwin's form.
    let (password_arg, authority_arg) = if cfg!(windows) {
        (
            PathBuf::from(cygwin_path(&password_file)),
            PathBuf::from(cygwin_path(&authority)),
        )
    } else {
        (password_file.clone(), authority.clone())
    };
    Ok(Some(InTab {
        program: program.to_string_lossy().into_owned(),
        arguments: in_tab_arguments(
            display,
            vnc_port,
            &password_arg,
            &authority_arg,
            query,
            (1280, 800),
        ),
        display,
        vnc_port,
        password,
        cookie,
        files: vec![password_file, authority],
    }))
}

/// Where the proxy sends its connections, and with what cookie.
#[derive(Clone, Debug)]
pub struct Backend {
    /// A host and display for TCP, or none for this computer's socket.
    pub host: Option<String>,
    pub display: u32,
    pub cookie: Option<Vec<u8>>,
}

impl Backend {
    fn connect(&self) -> std::io::Result<Box<dyn Duplex>> {
        match &self.host {
            Some(host) => {
                let stream = TcpStream::connect((host.as_str(), 6000 + self.display as u16))?;
                let _ = stream.set_nodelay(true);
                Ok(Box::new(stream))
            }
            None => {
                #[cfg(unix)]
                {
                    let path = format!("/tmp/.X11-unix/X{}", self.display);
                    Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?))
                }
                #[cfg(not(unix))]
                {
                    let stream =
                        TcpStream::connect((Ipv4Addr::LOCALHOST, 6000 + self.display as u16))?;
                    let _ = stream.set_nodelay(true);
                    Ok(Box::new(stream))
                }
            }
        }
    }
}

trait Duplex: Read + Write + Send {
    fn split(&self) -> std::io::Result<Box<dyn Duplex>>;
    fn close(&self);
}
impl Duplex for TcpStream {
    fn split(&self) -> std::io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn close(&self) {
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}
#[cfg(unix)]
impl Duplex for std::os::unix::net::UnixStream {
    fn split(&self) -> std::io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn close(&self) {
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

/// A client's connection setup: its byte order, version, and the authorization it offers.
#[derive(Debug, PartialEq)]
pub struct Setup {
    pub big_endian: bool,
    pub major: u16,
    pub minor: u16,
    pub name: Vec<u8>,
    pub data: Vec<u8>,
}

fn pad(n: usize) -> usize {
    (4 - n % 4) % 4
}

pub fn read_setup(stream: &mut impl Read) -> std::io::Result<Setup> {
    let mut head = [0u8; 12];
    stream.read_exact(&mut head)?;
    let big_endian = match head[0] {
        b'B' => true,
        b'l' => false,
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "not an X11 connection",
            ))
        }
    };
    let word = |a: u8, b: u8| {
        if big_endian {
            u16::from_be_bytes([a, b])
        } else {
            u16::from_le_bytes([a, b])
        }
    };
    let (major, minor) = (word(head[2], head[3]), word(head[4], head[5]));
    let (name_len, data_len) = (
        word(head[6], head[7]) as usize,
        word(head[8], head[9]) as usize,
    );
    if name_len > 256 || data_len > 256 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "an X11 authorization too long",
        ));
    }
    let mut rest = vec![0u8; name_len + pad(name_len) + data_len + pad(data_len)];
    stream.read_exact(&mut rest)?;
    let name = rest[..name_len].to_vec();
    let start = name_len + pad(name_len);
    let data = rest[start..start + data_len].to_vec();
    Ok(Setup {
        big_endian,
        major,
        minor,
        name,
        data,
    })
}

pub fn write_setup(setup: &Setup) -> Vec<u8> {
    let word = |v: u16| {
        if setup.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let mut out = vec![if setup.big_endian { b'B' } else { b'l' }, 0];
    out.extend_from_slice(&word(setup.major));
    out.extend_from_slice(&word(setup.minor));
    out.extend_from_slice(&word(setup.name.len() as u16));
    out.extend_from_slice(&word(setup.data.len() as u16));
    out.extend_from_slice(&[0, 0]);
    for field in [&setup.name, &setup.data] {
        out.extend_from_slice(field);
        out.extend(std::iter::repeat_n(0u8, pad(field.len())));
    }
    out
}

/// The X server's refusal, as a client reads it.
fn refusal(setup: &Setup, reason: &str) -> Vec<u8> {
    let word = |v: u16| {
        if setup.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    // Its length has one byte.
    let reason = &reason.as_bytes()[..reason.len().min(240)];
    let mut out = vec![0u8, reason.len() as u8];
    out.extend_from_slice(&word(setup.major));
    out.extend_from_slice(&word(setup.minor));
    out.extend_from_slice(&word(((reason.len() + pad(reason.len())) / 4) as u16));
    out.extend_from_slice(reason);
    out.extend(std::iter::repeat_n(0u8, pad(reason.len())));
    out
}

/// The display SSH forwards to: loopback only, putting the X server's cookie into each
/// connection. With `require`, a connection must offer that cookie first.
pub struct Proxy {
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    pub display: u32,
    connections: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
}

impl Proxy {
    pub fn start(
        display: u32,
        backend: Backend,
        require: Option<[u8; 16]>,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind(SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            6000 + display as u16,
        )))
        .map_err(|e| format!("Display :{display} could not be opened: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (stop, connections, served) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
        );
        let (halt, open, count) = (stop.clone(), connections.clone(), served.clone());
        let backend = Arc::new(backend);
        let worker = std::thread::spawn(move || {
            while !halt.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        if !peer.ip().is_loopback()
                            || open.load(Ordering::SeqCst) >= MOST_CONNECTIONS
                        {
                            continue;
                        }
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_nodelay(true);
                        open.fetch_add(1, Ordering::SeqCst);
                        let (backend, open, count, halt) =
                            (backend.clone(), open.clone(), count.clone(), halt.clone());
                        std::thread::spawn(move || {
                            if relay(stream, &backend, require.as_ref(), &halt) {
                                count.fetch_add(1, Ordering::SeqCst);
                            }
                            open.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        });
        Ok(Self {
            stop,
            worker: Some(worker),
            display,
            connections,
            served,
        })
    }
    /// Programs drawing through it now, and connections it has passed on since it started.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.connections.load(Ordering::SeqCst),
            self.served.load(Ordering::SeqCst),
        )
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// One program's connection: its setup checked and given the X server's cookie, then every byte
/// both ways. Whether it reached the X server.
fn relay(
    mut client: TcpStream,
    backend: &Backend,
    require: Option<&[u8; 16]>,
    halt: &Arc<AtomicBool>,
) -> bool {
    let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(mut setup) = read_setup(&mut client) else {
        return false;
    };
    if let Some(cookie) = require {
        if setup.name != COOKIE_NAME || setup.data != cookie {
            let _ = client.write_all(&refusal(&setup, "LinXTerm: this display needs its cookie"));
            return false;
        }
    }
    let _ = client.set_read_timeout(None);
    match &backend.cookie {
        Some(cookie) => {
            setup.name = COOKIE_NAME.to_vec();
            setup.data = cookie.clone();
        }
        None => {
            setup.name.clear();
            setup.data.clear();
        }
    }
    let mut server = match backend.connect() {
        Ok(server) => server,
        Err(error) => {
            let _ = client.write_all(&refusal(
                &setup,
                &format!("LinXTerm: the X server is not there: {error}"),
            ));
            return false;
        }
    };
    if server.write_all(&write_setup(&setup)).is_err() {
        return false;
    }
    let (Ok(mut from_server), Ok(mut to_client)) = (server.split(), client.try_clone()) else {
        return false;
    };
    let closer = client.try_clone().ok();
    let down = std::thread::spawn(move || {
        let _ = std::io::copy(&mut from_server, &mut to_client);
        let _ = to_client.shutdown(std::net::Shutdown::Both);
    });
    let mut buffer = [0u8; 32768];
    loop {
        if halt.load(Ordering::SeqCst) {
            break;
        }
        match client.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if server.write_all(&buffer[..n]).is_err() {
                    break;
                }
            }
        }
    }
    server.close();
    if let Some(c) = closer {
        let _ = c.shutdown(std::net::Shutdown::Both);
    }
    let _ = down.join();
    true
}

/// The display LinXTerm's SSH terminals forward X11 to, while one is set; none leaves DISPLAY as
/// the system has it.
static FORWARDING: Mutex<Option<String>> = Mutex::new(None);

pub fn set_forwarding_display(display: Option<String>) {
    *FORWARDING.lock().unwrap() = display;
}

pub fn forwarding_display() -> Option<String> {
    FORWARDING.lock().unwrap().clone()
}
