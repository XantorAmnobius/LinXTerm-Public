//! A local Telnet server, started and stopped by a person: a login prompt for one account with a
//! password set in the window, then a shell on this computer. Telnet is not encrypted, so the
//! window says so and it listens on this computer alone unless the person chooses otherwise.
use crate::local_servers::{address, note, Log, Running};
use crate::local_ssh::{spawn_shell, Account};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MOST_CLIENTS: usize = 8;
const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const ECHO: u8 = 1;
const SGA: u8 = 3;
const NAWS: u8 = 31;
/// The longest Telnet command waited for: LinXTerm asks only for a window size, which is nine bytes.
const MOST_PENDING: usize = 8 * 1024;

pub fn start_telnet(port: u16, everyone: bool, account: Account) -> Result<Running, String> {
    account.check()?;
    let listener = TcpListener::bind(address(everyone, port))
        .map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, log): (Arc<AtomicBool>, Log) = Default::default();
    let (halt, journal) = (stop.clone(), log.clone());
    let account = Arc::new(account);
    let worker = std::thread::spawn(move || {
        let clients = Arc::new(AtomicUsize::new(0));
        while !halt.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    if clients.load(Ordering::SeqCst) >= MOST_CLIENTS {
                        let _ = stream.write_all(b"Too many connections.\r\n");
                        continue;
                    }
                    let _ = stream.set_nonblocking(false);
                    clients.fetch_add(1, Ordering::SeqCst);
                    let (count, journal, account, halt) = (
                        clients.clone(),
                        journal.clone(),
                        account.clone(),
                        halt.clone(),
                    );
                    std::thread::spawn(move || {
                        if let Err(error) =
                            serve(stream, &peer.to_string(), &account, &journal, &halt)
                        {
                            note(&journal, format!("Telnet: {peer}: {error}"));
                        }
                        count.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
    Ok(Running::new(stop, worker, port, "", log))
}

/// Reads what the client types, taking Telnet's commands out: a window size it reports is kept.
struct Reader {
    stream: TcpStream,
    size: Arc<Mutex<Option<(u16, u16)>>>,
    pending: Vec<u8>,
    /// The last byte typed was a carriage return, whose NUL or line feed can come in the next read.
    returned: bool,
    /// Typed after the line being read, for the next line or the shell.
    left: std::collections::VecDeque<u8>,
}

impl Reader {
    /// The next bytes the person typed, without Telnet commands; none when the connection ends.
    fn next(&mut self) -> std::io::Result<Vec<u8>> {
        let mut buffer = [0u8; 4096];
        loop {
            let n = self.stream.read(&mut buffer)?;
            if n == 0 {
                return Ok(Vec::new());
            }
            self.pending.extend_from_slice(&buffer[..n]);
            let mut typed = Vec::new();
            let mut at = 0;
            while at < self.pending.len() {
                let b = self.pending[at];
                if b != IAC {
                    // A carriage return arrives as CR NUL or CR LF; the shell wants the CR.
                    if !(std::mem::take(&mut self.returned) && matches!(b, 0 | b'\n')) {
                        self.returned = b == b'\r';
                        typed.push(b);
                    }
                    at += 1;
                    continue;
                }
                let Some(&command) = self.pending.get(at + 1) else {
                    break;
                };
                match command {
                    IAC => {
                        typed.push(IAC);
                        at += 2;
                    }
                    DO | DONT | WILL | WONT => {
                        if at + 2 >= self.pending.len() {
                            break;
                        }
                        at += 3;
                    }
                    SB => {
                        let Some(end) = self.pending[at..].windows(2).position(|w| w == [IAC, SE])
                        else {
                            break;
                        };
                        let body = &self.pending[at + 2..at + end];
                        if body.first() == Some(&NAWS) && body.len() >= 5 {
                            let cols = u16::from_be_bytes([body[1], body[2]]);
                            let rows = u16::from_be_bytes([body[3], body[4]]);
                            *self.size.lock().unwrap() =
                                Some((rows.clamp(2, 250), cols.clamp(10, 400)));
                        }
                        at += end + 2;
                    }
                    _ => at += 2,
                }
            }
            self.pending.drain(..at);
            if self.pending.len() > MOST_PENDING {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "It sent a Telnet command that does not end.",
                ));
            }
            if !typed.is_empty() {
                return Ok(typed);
            }
        }
    }
    /// A line, shown as typed unless it is a password.
    fn line(&mut self, out: &mut TcpStream, shown: bool) -> std::io::Result<Option<String>> {
        let mut line = Vec::new();
        loop {
            if self.left.is_empty() {
                let typed = self.next()?;
                if typed.is_empty() {
                    return Ok(None);
                }
                self.left.extend(typed);
            }
            while let Some(b) = self.left.pop_front() {
                match b {
                    0 => {}
                    b'\r' | b'\n' => {
                        if line.is_empty() && b == b'\n' {
                            continue;
                        }
                        out.write_all(b"\r\n")?;
                        return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
                    }
                    8 | 127 => {
                        // Taken back whether shown or not; only a shown line is rubbed out.
                        let removed = line.pop().is_some();
                        if removed && shown {
                            out.write_all(b"\x08 \x08")?;
                        }
                    }
                    b if line.len() < 256 => {
                        line.push(b);
                        if shown {
                            out.write_all(&[b])?;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn serve(
    mut stream: TcpStream,
    peer: &str,
    account: &Account,
    log: &Log,
    halt: &Arc<AtomicBool>,
) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(io)?;
    // LinXTerm echoes and the client sends characters as typed, and says its window size.
    stream
        .write_all(&[IAC, WILL, ECHO, IAC, WILL, SGA, IAC, DO, NAWS])
        .map_err(io)?;
    stream
        .write_all(b"\r\nLinXTerm Telnet server on this computer. Telnet is not encrypted.\r\n\r\n")
        .map_err(io)?;
    let size = Arc::new(Mutex::new(None));
    let mut reader = Reader {
        stream: stream.try_clone().map_err(io)?,
        size: size.clone(),
        pending: Vec::new(),
        returned: false,
        left: Default::default(),
    };
    let mut signed_in = false;
    for _ in 0..3 {
        stream.write_all(b"login: ").map_err(io)?;
        let Some(user) = reader.line(&mut stream, true).map_err(io)? else {
            return Ok(());
        };
        stream.write_all(b"Password: ").map_err(io)?;
        let Some(password) = reader.line(&mut stream, false).map_err(io)? else {
            return Ok(());
        };
        let password = zeroize::Zeroizing::new(password);
        if account.accepts(user.trim(), &password) {
            signed_in = true;
            note(
                log,
                format!("Telnet: {} signed in from {peer}", user.trim()),
            );
            break;
        }
        note(log, format!("Telnet: a wrong name or password from {peer}"));
        std::thread::sleep(Duration::from_secs(1));
        stream.write_all(b"Login incorrect\r\n\r\n").map_err(io)?;
    }
    if !signed_in {
        return Ok(());
    }
    stream.set_read_timeout(None).map_err(io)?;
    let (rows, cols) = size.lock().unwrap().unwrap_or((24, 80));
    let (mut shell, mut output, mut child) = spawn_shell(rows, cols)?;
    // The shell's output to the client, with any 255 byte doubled as Telnet wants.
    let mut writer = stream.try_clone().map_err(io)?;
    let pump = std::thread::spawn(move || {
        let mut bytes = [0u8; 16384];
        while let Ok(n) = output.read(&mut bytes) {
            if n == 0 {
                break;
            }
            let mut out = Vec::with_capacity(n);
            for &b in &bytes[..n] {
                out.push(b);
                if b == IAC {
                    out.push(IAC);
                }
            }
            if writer.write_all(&out).is_err() {
                break;
            }
        }
    });
    let ended = Arc::new(AtomicBool::new(false));
    let waiter = {
        let (ended, stream) = (ended.clone(), stream.try_clone().map_err(io)?);
        std::thread::spawn(move || {
            let _ = child.wait();
            ended.store(true, Ordering::SeqCst);
            let _ = stream.shutdown(std::net::Shutdown::Both);
        })
    };
    // What was typed after the password goes to the shell.
    let early: Vec<u8> = reader
        .left
        .drain(..)
        .filter(|b| *b != 0 && *b != b'\n')
        .collect();
    if !early.is_empty() {
        let _ = shell.input.write_all(&early);
    }
    let mut last = (rows, cols);
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .map_err(io)?;
    reader
        .stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .map_err(io)?;
    while !ended.load(Ordering::SeqCst) && !halt.load(Ordering::SeqCst) {
        match reader.next() {
            Ok(typed) if typed.is_empty() => break,
            Ok(typed) => {
                if shell
                    .input
                    .write_all(&typed)
                    .and_then(|_| shell.input.flush())
                    .is_err()
                {
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
        if let Some(now) = *size.lock().unwrap() {
            if now != last {
                last = now;
                let _ = shell.master.resize(portable_pty::PtySize {
                    rows: now.0,
                    cols: now.1,
                    pixel_width: 0,
                    pixel_height: 0,
                });
            }
        }
    }
    drop(shell);
    let _ = stream.shutdown(std::net::Shutdown::Both);
    let _ = waiter.join();
    let _ = pump.join();
    note(log, format!("Telnet: {peer} signed out"));
    Ok(())
}
