//! Terminals over a plain TCP connection: Telnet, Rlogin and Rsh, without any external client.
//!
//! None of these encrypts anything, so whatever is typed, including a password at a login prompt,
//! can be read on the network. They exist for equipment that offers nothing else, and each says so
//! when it starts. Nothing here stores or sends a password: signing in happens in the terminal.
use crate::{Session, Settings};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HANG_UP_CHECK: Duration = Duration::from_millis(200);
const TERMINAL_TYPE: &str = "xterm-256color";

/// One protocol's framing, kept apart from sockets so that it can be tested byte by byte.
pub trait Protocol: Send {
    /// Sent as soon as the connection is up.
    fn greeting(&mut self) -> Vec<u8>;
    /// Splits what arrived into what the terminal shows and what must be answered.
    fn feed(&mut self, bytes: &[u8]) -> Fed;
    /// What typed input becomes on the wire.
    fn encode(&self, bytes: &[u8]) -> Vec<u8>;
    /// What to send for a new terminal size, if the far side has asked to know.
    fn resize(&mut self, rows: u16, cols: u16) -> Vec<u8>;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fed {
    pub data: Vec<u8>,
    pub reply: Vec<u8>,
}

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const BINARY: u8 = 0;
const ECHO: u8 = 1;
const SGA: u8 = 3;
const TTYPE: u8 = 24;
const NAWS: u8 = 31;
const NEW_ENVIRON: u8 = 39;
/// Longer subnegotiations are not ones this client takes part in, and are dropped.
const MOST_SUBNEGOTIATION: usize = 4096;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TelnetState {
    #[default]
    Data,
    AfterCr,
    Command,
    Option(u8),
    Sub,
    SubCommand,
}

/// RFC 854 and its options, answering only what it asked for or supports, so negotiation cannot loop.
pub struct Telnet {
    state: TelnetState,
    we: [bool; 256],
    they: [bool; 256],
    asked_we: [bool; 256],
    asked_they: [bool; 256],
    sub: Vec<u8>,
    sub_overflowed: bool,
    size: (u16, u16),
    username: String,
}

impl Telnet {
    pub fn new(username: &str, rows: u16, cols: u16) -> Self {
        Self {
            state: TelnetState::Data,
            we: [false; 256],
            they: [false; 256],
            asked_we: [false; 256],
            asked_they: [false; 256],
            sub: Vec::new(),
            sub_overflowed: false,
            size: (rows, cols),
            username: username.to_string(),
        }
    }
    fn accepts_from_them(option: u8) -> bool {
        matches!(option, ECHO | SGA | BINARY)
    }
    fn accepts_from_us(&self, option: u8) -> bool {
        matches!(option, SGA | NAWS | TTYPE | BINARY)
            || (option == NEW_ENVIRON && !self.username.is_empty())
    }
    fn window_size(&self) -> Vec<u8> {
        let mut reply = vec![IAC, SB, NAWS];
        let (rows, cols) = self.size;
        for byte in [cols >> 8, cols & 255, rows >> 8, rows & 255] {
            let byte = byte as u8;
            reply.push(byte);
            if byte == IAC {
                reply.push(IAC);
            }
        }
        reply.extend_from_slice(&[IAC, SE]);
        reply
    }
    fn negotiate(&mut self, verb: u8, option: u8, reply: &mut Vec<u8>) {
        let slot = option as usize;
        match verb {
            WILL => {
                if Self::accepts_from_them(option) {
                    if !self.they[slot] {
                        self.they[slot] = true;
                        if !std::mem::take(&mut self.asked_they[slot]) {
                            reply.extend_from_slice(&[IAC, DO, option]);
                        }
                    }
                } else {
                    reply.extend_from_slice(&[IAC, DONT, option]);
                }
            }
            WONT => {
                self.asked_they[slot] = false;
                if self.they[slot] {
                    self.they[slot] = false;
                    reply.extend_from_slice(&[IAC, DONT, option]);
                }
            }
            DO => {
                if self.accepts_from_us(option) {
                    if !self.we[slot] {
                        self.we[slot] = true;
                        if !std::mem::take(&mut self.asked_we[slot]) {
                            reply.extend_from_slice(&[IAC, WILL, option]);
                        }
                    }
                    if option == NAWS {
                        reply.extend(self.window_size());
                    }
                } else {
                    reply.extend_from_slice(&[IAC, WONT, option]);
                }
            }
            DONT => {
                self.asked_we[slot] = false;
                if self.we[slot] {
                    self.we[slot] = false;
                    reply.extend_from_slice(&[IAC, WONT, option]);
                }
            }
            _ => {}
        }
    }
    fn subnegotiation(&mut self, reply: &mut Vec<u8>) {
        let sub = std::mem::take(&mut self.sub);
        if std::mem::take(&mut self.sub_overflowed) {
            return;
        }
        match sub.as_slice() {
            [TTYPE, 1] if self.we[TTYPE as usize] => {
                reply.extend_from_slice(&[IAC, SB, TTYPE, 0]);
                reply.extend_from_slice(TERMINAL_TYPE.to_ascii_uppercase().as_bytes());
                reply.extend_from_slice(&[IAC, SE]);
            }
            [NEW_ENVIRON, 1, ..] if self.we[NEW_ENVIRON as usize] => {
                // IS, VAR "USER", VALUE <name>. The only variable this client ever offers.
                reply.extend_from_slice(&[IAC, SB, NEW_ENVIRON, 0, 0]);
                reply.extend_from_slice(b"USER");
                reply.push(1);
                reply.extend_from_slice(self.username.as_bytes());
                reply.extend_from_slice(&[IAC, SE]);
            }
            _ => {}
        }
    }
}

impl Protocol for Telnet {
    fn greeting(&mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for option in [SGA, ECHO] {
            self.asked_they[option as usize] = true;
            bytes.extend_from_slice(&[IAC, DO, option]);
        }
        let mut offers = vec![SGA, NAWS, TTYPE];
        if !self.username.is_empty() {
            offers.push(NEW_ENVIRON);
        }
        for option in offers {
            self.asked_we[option as usize] = true;
            bytes.extend_from_slice(&[IAC, WILL, option]);
        }
        bytes
    }
    fn feed(&mut self, bytes: &[u8]) -> Fed {
        let mut fed = Fed::default();
        for &byte in bytes {
            match self.state {
                TelnetState::Data | TelnetState::AfterCr => {
                    let after_cr = self.state == TelnetState::AfterCr;
                    self.state = TelnetState::Data;
                    match byte {
                        IAC => self.state = TelnetState::Command,
                        // A bare carriage return is sent as CR NUL.
                        0 if after_cr => {}
                        b'\r' => {
                            fed.data.push(byte);
                            self.state = TelnetState::AfterCr;
                        }
                        _ => fed.data.push(byte),
                    }
                }
                TelnetState::Command => {
                    self.state = TelnetState::Data;
                    match byte {
                        IAC => fed.data.push(IAC),
                        WILL | WONT | DO | DONT => self.state = TelnetState::Option(byte),
                        SB => {
                            self.sub.clear();
                            self.sub_overflowed = false;
                            self.state = TelnetState::Sub;
                        }
                        _ => {}
                    }
                }
                TelnetState::Option(verb) => {
                    self.state = TelnetState::Data;
                    self.negotiate(verb, byte, &mut fed.reply);
                }
                TelnetState::Sub => {
                    if byte == IAC {
                        self.state = TelnetState::SubCommand;
                    } else if self.sub.len() < MOST_SUBNEGOTIATION {
                        self.sub.push(byte);
                    } else {
                        self.sub_overflowed = true;
                    }
                }
                TelnetState::SubCommand => match byte {
                    SE => {
                        self.state = TelnetState::Data;
                        self.subnegotiation(&mut fed.reply);
                    }
                    IAC => {
                        self.state = TelnetState::Sub;
                        if self.sub.len() < MOST_SUBNEGOTIATION {
                            self.sub.push(IAC);
                        }
                    }
                    _ => self.state = TelnetState::Sub,
                },
            }
        }
        fed
    }
    fn encode(&self, bytes: &[u8]) -> Vec<u8> {
        let binary = self.we[BINARY as usize];
        let mut out = Vec::with_capacity(bytes.len() + 2);
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            match byte {
                IAC => out.extend_from_slice(&[IAC, IAC]),
                // Enter is a Telnet new line, unless the two sides agreed to send plain bytes.
                b'\r' if !binary => {
                    out.extend_from_slice(b"\r\n");
                    if bytes.get(index) == Some(&b'\n') {
                        index += 1;
                    }
                }
                _ => out.push(byte),
            }
        }
        out
    }
    fn resize(&mut self, rows: u16, cols: u16) -> Vec<u8> {
        self.size = (rows, cols);
        if self.we[NAWS as usize] {
            self.window_size()
        } else {
            Vec::new()
        }
    }
}

/// RFC 1282. The window size is sent without waiting for the server's urgent byte, which an
/// ordinary read cannot see; rlogind reads the size from the stream either way.
pub struct Rlogin {
    local_user: String,
    remote_user: String,
    acknowledged: bool,
    size: (u16, u16),
}

impl Rlogin {
    pub fn new(local_user: &str, remote_user: &str, rows: u16, cols: u16) -> Self {
        Self {
            local_user: local_user.to_string(),
            remote_user: remote_user.to_string(),
            acknowledged: false,
            size: (rows, cols),
        }
    }
    fn window_size(&self) -> Vec<u8> {
        let (rows, cols) = self.size;
        let mut bytes = vec![0xff, 0xff, b's', b's'];
        bytes.extend_from_slice(&rows.to_be_bytes());
        bytes.extend_from_slice(&cols.to_be_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }
}

impl Protocol for Rlogin {
    fn greeting(&mut self) -> Vec<u8> {
        let mut bytes = vec![0];
        bytes.extend_from_slice(self.local_user.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(self.remote_user.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(format!("{TERMINAL_TYPE}/38400").as_bytes());
        bytes.push(0);
        bytes
    }
    fn feed(&mut self, bytes: &[u8]) -> Fed {
        let mut fed = Fed::default();
        let mut rest = bytes;
        if !self.acknowledged {
            let Some((&first, tail)) = bytes.split_first() else {
                return fed;
            };
            self.acknowledged = true;
            // A refusal arrives as text instead of the zero byte, and should be seen.
            if first == 0 {
                rest = tail;
                fed.reply = self.window_size();
            }
        }
        fed.data.extend_from_slice(rest);
        fed
    }
    fn encode(&self, bytes: &[u8]) -> Vec<u8> {
        bytes.to_vec()
    }
    fn resize(&mut self, rows: u16, cols: u16) -> Vec<u8> {
        self.size = (rows, cols);
        if self.acknowledged {
            self.window_size()
        } else {
            Vec::new()
        }
    }
}

/// One command with no terminal on the far side, so line endings are this side's job.
pub struct Rsh {
    local_user: String,
    remote_user: String,
    command: String,
    acknowledged: bool,
}

impl Rsh {
    pub fn new(local_user: &str, remote_user: &str, command: &str) -> Self {
        Self {
            local_user: local_user.to_string(),
            remote_user: remote_user.to_string(),
            command: command.to_string(),
            acknowledged: false,
        }
    }
}

impl Protocol for Rsh {
    fn greeting(&mut self) -> Vec<u8> {
        // The empty port asks for errors on this same connection.
        let mut bytes = b"\0".to_vec();
        for part in [&self.local_user, &self.remote_user, &self.command] {
            bytes.extend_from_slice(part.as_bytes());
            bytes.push(0);
        }
        bytes
    }
    fn feed(&mut self, bytes: &[u8]) -> Fed {
        let mut fed = Fed::default();
        let mut rest = bytes;
        if !self.acknowledged {
            let Some((&first, tail)) = bytes.split_first() else {
                return fed;
            };
            self.acknowledged = true;
            // Anything else is a one-byte error marker followed by the reason.
            if first <= 1 {
                rest = tail;
            }
        }
        for &byte in rest {
            if byte == b'\n' {
                fed.data.push(b'\r');
            }
            fed.data.push(byte);
        }
        fed
    }
    fn encode(&self, bytes: &[u8]) -> Vec<u8> {
        bytes
            .iter()
            .map(|&b| if b == b'\r' { b'\n' } else { b })
            .collect()
    }
    fn resize(&mut self, _rows: u16, _cols: u16) -> Vec<u8> {
        Vec::new()
    }
}

/// The person on this computer, as Rlogin and Rsh report them to the server.
fn local_user() -> String {
    ["USER", "USERNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|name| !name.is_empty() && !name.chars().any(char::is_control))
        .unwrap_or_else(|| "linxterm".into())
}

/// What a session asks for, or nothing if it is not one of these.
pub struct Plan {
    pub name: &'static str,
    pub reserved_port: bool,
    pub protocol: Box<dyn Protocol>,
    /// Telnet only: reached through this SOCKS or HTTP proxy, which needs no password.
    pub proxy: Option<crate::proxy::Proxy>,
}

pub fn plan(session: &Session, rows: u16, cols: u16) -> Option<Plan> {
    let local = local_user();
    match &session.settings {
        Settings::Telnet { username, proxy } => Some(Plan {
            name: "Telnet",
            reserved_port: false,
            protocol: Box::new(Telnet::new(username, rows, cols)),
            proxy: proxy.clone(),
        }),
        Settings::Rlogin { username } => Some(Plan {
            name: "Rlogin",
            reserved_port: true,
            proxy: None,
            protocol: Box::new(Rlogin::new(
                &local,
                if username.is_empty() {
                    &local
                } else {
                    username
                },
                rows,
                cols,
            )),
        }),
        Settings::Rsh { username, command } => Some(Plan {
            name: "Rsh",
            reserved_port: true,
            proxy: None,
            protocol: Box::new(Rsh::new(
                &local,
                if username.is_empty() {
                    &local
                } else {
                    username
                },
                command,
            )),
        }),
        _ => None,
    }
}

/// What the terminal keeps of a connection that may still be starting on its own thread.
#[derive(Default)]
pub struct Link {
    closed: AtomicBool,
    stream: Mutex<Option<TcpStream>>,
    size: Mutex<Option<(u16, u16)>>,
    /// A size the far side has not been told yet.
    resized: AtomicBool,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Link")
    }
}

impl Link {
    /// Only notes the size: the thread that reads the connection sends it. The window calls this,
    /// and a far side that has stopped taking a long paste would hold it up otherwise. A size set
    /// while still connecting is applied when the connection is up.
    pub fn resize(&self, rows: u16, cols: u16) {
        if let Ok(mut size) = self.size.lock() {
            *size = Some((rows, cols));
            self.resized.store(true, Ordering::SeqCst);
        }
    }
    pub fn set_wire(&self, wire: &Wire) {
        if let Ok(size) = self.size.lock() {
            if let Some((rows, cols)) = *size {
                let _ = wire.set_size(rows, cols);
            }
            self.resized.store(false, Ordering::SeqCst);
        }
    }
    /// Tells the far side a new size, unless something is being sent just now: it is tried again.
    fn send_size(&self, wire: &Wire) -> std::io::Result<()> {
        if !self.resized.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let size = self.size.lock().ok().and_then(|size| *size);
        if let Some((rows, cols)) = size {
            if !wire.try_resize(rows, cols)? {
                self.resized.store(true, Ordering::SeqCst);
            }
        }
        Ok(())
    }
    pub fn hang_up(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Ok(stream) = self.stream.lock() {
            if let Some(stream) = stream.as_ref() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
    /// A hang-up that came while connecting still has to end what the connection became.
    pub fn attach(&self, stream: &TcpStream) {
        if let (Ok(mut slot), Ok(clone)) = (self.stream.lock(), stream.try_clone()) {
            *slot = Some(clone);
        }
        if self.is_closed() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// Answers and typed input both go out here, whole, so one cannot land inside the other's frame.
pub struct Wire {
    stream: Mutex<TcpStream>,
    protocol: Mutex<Box<dyn Protocol>>,
}

impl Wire {
    pub fn new(stream: TcpStream, protocol: Box<dyn Protocol>) -> Self {
        Self {
            stream: Mutex::new(stream),
            protocol: Mutex::new(protocol),
        }
    }
    fn raw(&self, bytes: &[u8]) -> std::io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.stream
            .lock()
            .map_err(|_| std::io::Error::other("connection lock poisoned"))?
            .write_all(bytes)
    }
    pub fn greet(&self) -> std::io::Result<()> {
        let greeting = self
            .protocol
            .lock()
            .map_err(|_| std::io::Error::other("protocol lock poisoned"))?
            .greeting();
        self.raw(&greeting)
    }
    pub fn feed(&self, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
        let fed = self
            .protocol
            .lock()
            .map_err(|_| std::io::Error::other("protocol lock poisoned"))?
            .feed(bytes);
        self.raw(&fed.reply)?;
        Ok(fed.data)
    }
    /// Sends a new size, or false when typed input is still going out: waiting for that would stop
    /// the reading, which the far side may need before it takes any more.
    fn try_resize(&self, rows: u16, cols: u16) -> std::io::Result<bool> {
        let mut stream = match self.stream.try_lock() {
            Ok(stream) => stream,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(false),
            Err(_) => return Err(std::io::Error::other("connection lock poisoned")),
        };
        let bytes = self
            .protocol
            .lock()
            .map_err(|_| std::io::Error::other("protocol lock poisoned"))?
            .resize(rows, cols);
        stream.write_all(&bytes)?;
        Ok(true)
    }
    /// Before the greeting there is nothing to tell the far side yet, only a size to remember.
    fn set_size(&self, rows: u16, cols: u16) -> std::io::Result<()> {
        self.protocol
            .lock()
            .map_err(|_| std::io::Error::other("protocol lock poisoned"))?
            .resize(rows, cols);
        Ok(())
    }
}

/// `write_input` writes through this, on the writer thread.
pub struct WireWriter(pub Arc<Wire>);

impl Write for WireWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let encoded = self
            .0
            .protocol
            .lock()
            .map_err(|_| std::io::Error::other("protocol lock poisoned"))?
            .encode(bytes);
        self.0.raw(&encoded)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Rlogin and Rsh servers expect a source port below 1024, as old proof of a trusted client. That
/// needs privileges on Linux, so without them an ordinary port is tried and the server decides.
fn open_from_reserved_port(address: SocketAddr) -> std::io::Result<TcpStream> {
    use socket2::{Domain, Socket, Type};
    let domain = if address.is_ipv4() {
        Domain::IPV4
    } else {
        Domain::IPV6
    };
    for port in (512..1024).rev() {
        let socket = Socket::new(domain, Type::STREAM, None)?;
        let local: SocketAddr = if address.is_ipv4() {
            ([0, 0, 0, 0], port).into()
        } else {
            (std::net::Ipv6Addr::UNSPECIFIED, port).into()
        };
        match socket.bind(&local.into()) {
            Ok(()) => match socket.connect_timeout(&address.into(), CONNECT_TIMEOUT) {
                Ok(()) => return Ok(socket.into()),
                // The last connection from this port to this server can still be winding down.
                Err(error) if port_is_taken(&error) => continue,
                Err(error) => return Err(error),
            },
            Err(error) if port_is_taken(&error) => continue,
            Err(_) => break,
        }
    }
    TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
}

fn port_is_taken(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::AddrNotAvailable
    )
}

/// These protocols have no keepalive of their own, so the system sends TCP's: a firewall then goes
/// on knowing a quiet connection, and one that is gone ends instead of looking frozen.
fn keep_alive(stream: &TcpStream) {
    let every = std::time::Duration::from_secs(crate::options::STANDARD_KEEPALIVE.into());
    let choice = socket2::TcpKeepalive::new()
        .with_time(every)
        .with_interval(every);
    let _ = socket2::SockRef::from(stream).set_tcp_keepalive(&choice);
}

pub fn connect(host: &str, port: u16, reserved_port: bool) -> Result<TcpStream, String> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|error| format!("{host} could not be found: {error}"))?
        .collect();
    let mut last = format!("{host} has no address");
    for address in addresses {
        let attempt = if reserved_port {
            open_from_reserved_port(address)
        } else {
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        };
        match attempt {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                keep_alive(&stream);
                return Ok(stream);
            }
            Err(error) => last = error.to_string(),
        }
    }
    Err(last)
}

/// Opens a connection to `host:port` through a proxy that needs no password, for a terminal's own thread.
pub fn connect_through(
    proxy: &crate::proxy::Proxy,
    host: &str,
    port: u16,
) -> Result<TcpStream, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let stream = runtime.block_on(async {
        tokio::time::timeout(
            CONNECT_TIMEOUT,
            crate::proxy::connect(proxy, host, port, None),
        )
        .await
        .map_err(|_| {
            format!(
                "The proxy {}:{} did not answer in time.",
                proxy.host, proxy.port
            )
        })?
    })?;
    let stream = stream.into_std().map_err(|error| error.to_string())?;
    stream
        .set_nonblocking(false)
        .map_err(|error| error.to_string())?;
    let _ = stream.set_nodelay(true);
    keep_alive(&stream);
    Ok(stream)
}

/// Reads until the connection ends, handing the terminal only what is meant for it.
pub fn read_all(
    mut stream: TcpStream,
    wire: &Wire,
    link: &Link,
    mut deliver: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    // Shutting a socket down does not wake a read already blocked on Windows, so it wakes itself.
    stream
        .set_read_timeout(Some(HANG_UP_CHECK))
        .map_err(|error| error.to_string())?;
    let mut bytes = [0_u8; 16384];
    loop {
        if link.is_closed() {
            return Ok(());
        }
        link.send_size(wire).map_err(|error| error.to_string())?;
        match stream.read(&mut bytes) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                let data = wire.feed(&bytes[..n]).map_err(|error| error.to_string())?;
                if !data.is_empty() {
                    deliver(data);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
}
