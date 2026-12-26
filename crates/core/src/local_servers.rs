//! Small servers on this computer for moving files to a device: HTTP to fetch from, FTP, and TFTP for
//! equipment that speaks only that; SSH and Telnet are in their own modules. Each starts only when asked, serves one folder, and stops with
//! LinXTerm. Reachable from this computer alone unless a person chooses otherwise.
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub use crate::local_ftp::{start_ftp, Login};
pub use crate::local_ssh::{start_ssh, Account, SshOptions};
pub use crate::local_telnet::start_telnet;

const MOST_LOG: usize = 200;
const MOST_CLIENTS: usize = 32;
const TFTP_BLOCK: usize = 512;
const TFTP_TRIES: usize = 5;
const TFTP_WAIT: Duration = Duration::from_secs(1);
const MOST_TFTP_FILE: u64 = 65535 * TFTP_BLOCK as u64;

pub(crate) type Log = Arc<Mutex<VecDeque<String>>>;

pub(crate) fn note(log: &Log, text: String) {
    let mut lines = log.lock().unwrap();
    if lines.len() >= MOST_LOG {
        lines.pop_front();
    }
    lines.push_back(text);
}

pub struct Running {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    pub port: u16,
    pub folder: String,
    /// The host key's fingerprint, for the SSH server.
    pub fingerprint: Option<String>,
    log: Log,
}

impl Running {
    pub(crate) fn new(
        stop: Arc<AtomicBool>,
        worker: JoinHandle<()>,
        port: u16,
        folder: &str,
        log: Log,
    ) -> Self {
        Self {
            stop,
            worker: Some(worker),
            port,
            folder: folder.to_string(),
            fingerprint: None,
            log,
        }
    }
    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().iter().cloned().collect()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn address(everyone: bool, port: u16) -> SocketAddr {
    SocketAddr::new(
        IpAddr::V4(if everyone {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        }),
        port,
    )
}

pub(crate) fn root_of(folder: &str) -> Result<PathBuf, String> {
    let root = std::fs::canonicalize(folder)
        .map_err(|_| format!("{folder} is not a folder on this computer."))?;
    if !root.is_dir() {
        return Err(format!("{folder} is not a folder on this computer."));
    }
    Ok(root)
}

/// The file a request names, or nothing if it would leave the served folder by any route.
pub(crate) fn confine(root: &Path, requested: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in requested.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            other if other.contains(':') || other.contains('\0') => return None,
            other => path.push(other),
        }
    }
    // Links are followed only as far as they stay inside.
    if let Ok(real) = std::fs::canonicalize(&path) {
        return real.starts_with(root).then_some(real);
    }
    // A link to something not there yet would be made wherever it points.
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()) {
        return None;
    }
    let parent = std::fs::canonicalize(path.parent()?).ok()?;
    parent
        .starts_with(root)
        .then(|| parent.join(path.file_name().unwrap_or_default()))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn link(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn answer(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8], head: bool) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    if !head {
        let _ = stream.write_all(body);
    }
}

fn http_client(mut stream: TcpStream, root: &Path, log: &Log) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let peer = stream
        .peer_addr()
        .map(|p| p.ip().to_string())
        .unwrap_or_default();
    let mut request = Vec::new();
    let mut piece = [0; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut piece) {
            Ok(0) | Err(_) => return,
            Ok(count) => request.extend_from_slice(&piece[..count]),
        }
        if request.len() > 16 * 1024 {
            answer(
                &mut stream,
                "431 Too Large",
                "text/plain",
                b"Too large",
                false,
            );
            return;
        }
    }
    let text = String::from_utf8_lossy(&request);
    let mut first = text.lines().next().unwrap_or("").split_whitespace();
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let head = method == "HEAD";
    if method != "GET" && !head {
        answer(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"Only GET and HEAD.",
            false,
        );
        return;
    }
    let plain = target.split(['?', '#']).next().unwrap_or("");
    let found = percent_decode(plain).and_then(|path| confine(root, &path));
    let Some(path) = found.filter(|p| p.exists()) else {
        note(log, format!("{peer} {method} {plain}: not found"));
        answer(
            &mut stream,
            "404 Not Found",
            "text/plain",
            b"Not found",
            head,
        );
        return;
    };
    note(log, format!("{peer} {method} {plain}"));
    if path.is_dir() {
        let mut names: Vec<(String, bool)> = std::fs::read_dir(&path)
            .map(|items| {
                items
                    .flatten()
                    .map(|i| {
                        (
                            i.file_name().to_string_lossy().into_owned(),
                            i.path().is_dir(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let base = if plain.ends_with('/') {
            plain.to_string()
        } else {
            format!("{plain}/")
        };
        let mut page = format!(
            "<!doctype html><meta charset=utf-8><title>{0}</title><h1>{0}</h1><ul>",
            html(&percent_decode(plain).unwrap_or_default())
        );
        for (name, folder) in names {
            let tail = if folder { "/" } else { "" };
            page.push_str(&format!(
                "<li><a href=\"{}{}{tail}\">{}{tail}</a></li>",
                html(&base),
                link(&name),
                html(&name)
            ));
        }
        answer(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            page.as_bytes(),
            head,
        );
        return;
    }
    let Ok(mut file) = std::fs::File::open(&path) else {
        answer(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            b"Cannot be read",
            head,
        );
        return;
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n");
    if !head {
        // No more than was announced, should the file grow meanwhile.
        let _ = std::io::copy(&mut (&mut file).take(size), &mut stream);
    }
}

pub fn start_http(folder: &str, port: u16, everyone: bool) -> Result<Running, String> {
    let root = root_of(folder)?;
    let listener = TcpListener::bind(address(everyone, port))
        .map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, log): (Arc<AtomicBool>, Log) = Default::default();
    let (halt, journal, base) = (stop.clone(), log.clone(), root);
    let worker = std::thread::spawn(move || {
        let clients = Arc::new(AtomicUsize::new(0));
        while !halt.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if clients.load(Ordering::SeqCst) >= MOST_CLIENTS {
                        continue;
                    }
                    let _ = stream.set_nonblocking(false);
                    clients.fetch_add(1, Ordering::SeqCst);
                    let (count, journal, base) = (clients.clone(), journal.clone(), base.clone());
                    std::thread::spawn(move || {
                        http_client(stream, &base, &journal);
                        count.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Err(error) => {
                    std::thread::sleep(crate::reach::pause_after(&error, Duration::from_millis(30)))
                }
            }
        }
    });
    Ok(Running {
        stop,
        worker: Some(worker),
        port,
        folder: folder.to_string(),
        fingerprint: None,
        log,
    })
}

fn tftp_error(socket: &UdpSocket, code: u8, text: &str) {
    let mut packet = vec![0, 5, 0, code];
    packet.extend_from_slice(text.as_bytes());
    packet.push(0);
    let _ = socket.send(&packet);
}

fn tftp_send(socket: &UdpSocket, path: &Path, halt: &AtomicBool) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|_| "cannot be read".to_string())?;
    if file.metadata().map(|m| m.len()).unwrap_or(0) > MOST_TFTP_FILE {
        tftp_error(socket, 3, "File too large for TFTP");
        return Err("too large".into());
    }
    let mut block: u16 = 1;
    let mut data = vec![0u8; TFTP_BLOCK];
    loop {
        let mut filled = 0;
        while filled < TFTP_BLOCK {
            match file.read(&mut data[filled..]).map_err(|e| e.to_string())? {
                0 => break,
                count => filled += count,
            }
        }
        let mut packet = vec![0, 3];
        packet.extend_from_slice(&block.to_be_bytes());
        packet.extend_from_slice(&data[..filled]);
        let mut acknowledged = false;
        'tries: for _ in 0..TFTP_TRIES {
            if halt.load(Ordering::SeqCst) {
                return Err("stopped".into());
            }
            socket.send(&packet).map_err(|e| e.to_string())?;
            let mut reply = [0u8; 516];
            let until = std::time::Instant::now() + TFTP_WAIT;
            while std::time::Instant::now() < until {
                match socket.recv(&mut reply) {
                    Ok(4..)
                        if reply[1] == 4 && u16::from_be_bytes([reply[2], reply[3]]) == block =>
                    {
                        acknowledged = true;
                        break 'tries;
                    }
                    Ok(_) if reply[1] == 5 => return Err("the device refused".into()),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        if !acknowledged {
            return Err("the device stopped answering".into());
        }
        if filled < TFTP_BLOCK {
            return Ok(());
        }
        block = block.wrapping_add(1);
    }
}

fn tftp_receive(socket: &UdpSocket, path: &Path, halt: &AtomicBool) -> Result<(), String> {
    if path.exists() {
        tftp_error(socket, 6, "File already exists");
        return Err("already there".into());
    }
    let partial = path.with_extension("linxterm-part");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&partial)
        .map_err(|e| e.to_string())?;
    let outcome = (|| -> Result<(), String> {
        let mut expected: u16 = 1;
        let mut ack: [u8; 4] = [0, 4, 0, 0];
        let mut total: u64 = 0;
        'file: loop {
            socket.send(&ack).map_err(|e| e.to_string())?;
            let mut packet = [0u8; 516];
            for _ in 0..TFTP_TRIES * 2 {
                if halt.load(Ordering::SeqCst) {
                    return Err("stopped".into());
                }
                match socket.recv(&mut packet) {
                    Ok(size @ 4..)
                        if packet[1] == 3
                            && u16::from_be_bytes([packet[2], packet[3]]) == expected =>
                    {
                        total += (size - 4) as u64;
                        if total > 4 * 1024 * 1024 * 1024 {
                            tftp_error(socket, 3, "Too large");
                            return Err("too large".into());
                        }
                        file.write_all(&packet[4..size])
                            .map_err(|e| e.to_string())?;
                        ack = [0, 4, packet[2], packet[3]];
                        if size - 4 < TFTP_BLOCK {
                            socket.send(&ack).map_err(|e| e.to_string())?;
                            return Ok(());
                        }
                        expected = expected.wrapping_add(1);
                        continue 'file;
                    }
                    Ok(_) if packet[1] == 5 => return Err("the device refused".into()),
                    Ok(_) => {}
                    Err(_) => {
                        socket.send(&ack).map_err(|e| e.to_string())?;
                    }
                }
            }
            return Err("the device stopped answering".into());
        }
    })();
    drop(file);
    match outcome {
        Ok(()) => std::fs::rename(&partial, path).map_err(|e| e.to_string()),
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

fn tftp_request(
    data: &[u8],
    peer: SocketAddr,
    root: &Path,
    allow_write: bool,
    halt: &AtomicBool,
    log: &Log,
) {
    let Ok(socket) = UdpSocket::bind(SocketAddr::new(address(false, 0).ip(), 0))
        .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
    else {
        return;
    };
    let socket = if peer.ip().is_loopback() {
        socket
    } else {
        match UdpSocket::bind(("0.0.0.0", 0)) {
            Ok(wide) => wide,
            Err(_) => return,
        }
    };
    if socket.connect(peer).is_err()
        || socket
            .set_read_timeout(Some(Duration::from_millis(250)))
            .is_err()
    {
        return;
    }
    let opcode = data[1];
    let mut fields = data[2..].split(|b| *b == 0);
    let name = String::from_utf8_lossy(fields.next().unwrap_or_default()).into_owned();
    let Some(path) = confine(root, &name) else {
        tftp_error(&socket, 2, "Outside the served folder");
        note(log, format!("{} refused: {name}", peer.ip()));
        return;
    };
    let outcome = if opcode == 1 {
        if path.is_file() {
            tftp_send(&socket, &path, halt)
        } else {
            tftp_error(&socket, 1, "File not found");
            Err("not found".into())
        }
    } else if allow_write {
        tftp_receive(&socket, &path, halt)
    } else {
        tftp_error(&socket, 2, "This server does not accept files");
        Err("writing is off".into())
    };
    let what = if opcode == 1 { "read" } else { "write" };
    note(
        log,
        match outcome {
            Ok(()) => format!("{} {what} {name}", peer.ip()),
            Err(error) => format!("{} {what} {name}: {error}", peer.ip()),
        },
    );
}

pub fn start_tftp(
    folder: &str,
    port: u16,
    everyone: bool,
    allow_write: bool,
) -> Result<Running, String> {
    let root = root_of(folder)?;
    let socket = UdpSocket::bind(address(everyone, port))
        .map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| e.to_string())?;
    let port = socket.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, log): (Arc<AtomicBool>, Log) = Default::default();
    let (halt, journal, base) = (stop.clone(), log.clone(), root);
    let worker = std::thread::spawn(move || {
        let busy = Arc::new(AtomicUsize::new(0));
        let mut packet = [0u8; 600];
        while !halt.load(Ordering::SeqCst) {
            let Ok((size, peer)) = socket.recv_from(&mut packet) else {
                continue;
            };
            if size < 4
                || packet[0] != 0
                || !matches!(packet[1], 1 | 2)
                || busy.load(Ordering::SeqCst) >= MOST_CLIENTS
            {
                continue;
            }
            busy.fetch_add(1, Ordering::SeqCst);
            let data = packet[..size].to_vec();
            let (count, halt, journal, base) =
                (busy.clone(), halt.clone(), journal.clone(), base.clone());
            std::thread::spawn(move || {
                tftp_request(&data, peer, &base, allow_write, &halt, &journal);
                count.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(Running {
        stop,
        worker: Some(worker),
        port,
        folder: folder.to_string(),
        fingerprint: None,
        log,
    })
}
