//! Sharing a terminal tab with another person. The host shares a tab; LinXTerm
//! listens on a port of the host's choosing with a TLS certificate made for this share alone, and
//! gives an invitation holding the address, the certificate's fingerprint and a one-time code.
//! Another LinXTerm joins with the invitation: it checks the certificate is the one named, and the
//! host checks the code. **Each guest then waits for the host's yes, in the host's window, to
//! watch or to type.** A guest sees the screen as it is when let in, then what the tab shows from
//! then on; a guest let type sends keys to the host's tab as if typed there. Five wrong codes end
//! the share. Nothing is shared until the host chooses to, and closing the tab ends it.
//!
//! The protocol is LinXTerm's own: frames of a kind byte, a 4-byte length and the bytes.
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SCHEME: &str = "linxterm-share://";
/// Wrong codes before a share ends itself.
pub const MOST_WRONG_CODES: u32 = 5;
pub const MOST_GUESTS: usize = 8;
const MOST_FRAME: usize = 1 << 20;
/// How long a guest waits for the host's answer before being turned away.
const ANSWER_WAIT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 120 });
const CODE_LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

// Guest to host.
const HELLO: u8 = 1;
const INPUT: u8 = 2;
// Host to guest.
const WELCOME: u8 = 10;
const REFUSED: u8 = 11;
const SNAPSHOT: u8 = 12;
const OUTPUT: u8 = 13;
const SIZE: u8 = 14;
const TYPING: u8 = 15;
const END: u8 = 16;
const WAITING: u8 = 17;

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 5);
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Complete frames taken from the front of what has arrived; the rest waits for more.
fn take_frames(buffer: &mut Vec<u8>) -> Result<Vec<(u8, Vec<u8>)>, String> {
    let mut frames = Vec::new();
    loop {
        if buffer.len() < 5 {
            return Ok(frames);
        }
        let len = u32::from_be_bytes([buffer[1], buffer[2], buffer[3], buffer[4]]) as usize;
        if len > MOST_FRAME {
            return Err("The other side sent a frame larger than 1 MiB.".into());
        }
        if buffer.len() < 5 + len {
            return Ok(frames);
        }
        let kind = buffer[0];
        let payload = buffer[5..5 + len].to_vec();
        buffer.drain(..5 + len);
        frames.push((kind, payload));
    }
}

fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn new_code() -> Result<String, String> {
    let mut bytes = [0u8; 10];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes
        .iter()
        .map(|b| CODE_LETTERS[usize::from(*b) % CODE_LETTERS.len()] as char)
        .collect())
}

fn quiet(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::Interrupted
    )
}

/// What an invitation names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub host: String,
    pub port: u16,
    pub fingerprint: String,
    pub code: String,
}

impl Invitation {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || {
            "That is not a LinXTerm invitation: it starts linxterm-share:// and holds an address, a fingerprint and a code.".to_string()
        };
        let rest = text.trim().strip_prefix(SCHEME).ok_or_else(bad)?;
        let mut parts = rest.trim_end_matches('/').split('/');
        let (at, fingerprint, code) = (
            parts.next().ok_or_else(bad)?,
            parts.next().ok_or_else(bad)?,
            parts.next().ok_or_else(bad)?,
        );
        if parts.next().is_some() {
            return Err(bad());
        }
        let (host, port) = at.rsplit_once(':').ok_or_else(bad)?;
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let port: u16 = port.parse().map_err(|_| bad())?;
        if host.is_empty() || port == 0 || host.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(bad());
        }
        let fingerprint = fingerprint.to_ascii_lowercase();
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let code = code.to_ascii_uppercase();
        if code.len() != 10 || !code.bytes().all(|b| CODE_LETTERS.contains(&b)) {
            return Err(bad());
        }
        Ok(Self {
            host: host.to_string(),
            port,
            fingerprint,
            code,
        })
    }
    pub fn text(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!(
            "{SCHEME}{host}:{}/{}/{}",
            self.port, self.fingerprint, self.code
        )
    }
}

/// The address another computer most likely reaches this one by: the one this computer would send
/// from towards the internet. Nothing is sent to find it.
pub fn outward_address() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_unspecified()).then_some(address)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Waiting for the host's yes.
    Asking,
    /// Let in; the screen goes next.
    Joining,
    Watching,
    Gone,
}

#[derive(Clone, Debug, Serialize)]
pub struct GuestView {
    pub id: u64,
    pub name: String,
    pub from: String,
    pub phase: Phase,
    pub can_type: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub listening: String,
    pub port: u16,
    pub fingerprint: String,
    pub guests: Vec<GuestView>,
    pub stopped: bool,
    pub wrong_codes: u32,
    pub log: Vec<String>,
}

struct Guest {
    view: GuestView,
    outgoing: SyncSender<Vec<u8>>,
}

#[derive(Default)]
struct State {
    guests: Vec<Guest>,
    next_id: u64,
    wrong: u32,
    input: Vec<Vec<u8>>,
    size: (u16, u16),
    log: Vec<String>,
}

impl State {
    fn note(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 50 {
            self.log.remove(0);
        }
    }
    fn send(&mut self, id: u64, bytes: Vec<u8>) {
        if let Some(guest) = self.guests.iter_mut().find(|g| g.view.id == id) {
            if guest.outgoing.try_send(bytes).is_err() {
                guest.view.phase = Phase::Gone;
            }
        }
    }
}

/// A tab being shared, kept by the tab's terminal.
pub struct Share {
    code: String,
    fingerprint: String,
    address: SocketAddr,
    stopped: Arc<AtomicBool>,
    state: Arc<Mutex<State>>,
}

impl Share {
    /// Listens on `bind` (an address of this computer, or 0.0.0.0 for all) and `port` (0 for any
    /// free one) for guests of a screen `size` (rows, columns).
    pub fn start(bind: IpAddr, port: u16, size: (u16, u16)) -> Result<Arc<Self>, String> {
        let made = rcgen::generate_simple_self_signed(vec!["linxterm-share".to_string()])
            .map_err(|e| e.to_string())?;
        let der = made.cert.der().clone();
        let fingerprint = fingerprint(der.as_ref());
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
        let config = Arc::new(
            rustls::ServerConfig::builder_with_provider(crate::web_fetch::tls_provider())
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|e| e.to_string())?
                .with_no_client_auth()
                .with_single_cert(vec![der], key)
                .map_err(|e| e.to_string())?,
        );
        let listener = TcpListener::bind((bind, port))
            .map_err(|e| format!("Port {port} could not be used for sharing: {e}"))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let share = Arc::new(Self {
            code: new_code()?,
            fingerprint,
            address,
            stopped: Arc::new(AtomicBool::new(false)),
            state: Arc::new(Mutex::new(State {
                size,
                ..State::default()
            })),
        });
        let accepting = share.clone();
        std::thread::spawn(move || accepting.accept(listener, config));
        Ok(share)
    }

    fn accept(self: Arc<Self>, listener: TcpListener, config: Arc<rustls::ServerConfig>) {
        while !self.stopped.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, from)) => {
                    let share = self.clone();
                    let config = config.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = share.serve(stream, from, config) {
                            share.lock().note(format!("{from}: {e}"));
                        }
                    });
                }
                Err(e) => {
                    std::thread::sleep(crate::reach::pause_after(&e, Duration::from_millis(100)))
                }
            }
        }
        self.stopped.store(true, Ordering::Release);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn serve(
        &self,
        stream: TcpStream,
        from: SocketAddr,
        config: Arc<rustls::ServerConfig>,
    ) -> Result<(), String> {
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        let connection = rustls::ServerConnection::new(config).map_err(|e| e.to_string())?;
        let mut tls = rustls::StreamOwned::new(connection, stream);
        while tls.conn.is_handshaking() {
            tls.conn
                .complete_io(&mut tls.sock)
                .map_err(|e| format!("the secure connection failed: {e}"))?;
        }
        tls.sock
            .set_read_timeout(Some(Duration::from_millis(50)))
            .map_err(|e| e.to_string())?;
        let mut buffer = Vec::new();
        let started = Instant::now();
        // The guest's greeting: the code and a name to show the host.
        let (code, name) = loop {
            if started.elapsed() > Duration::from_secs(30) || self.stopped.load(Ordering::Acquire) {
                return Err("no greeting came".into());
            }
            let mut chunk = [0u8; 4096];
            match tls.read(&mut chunk) {
                Ok(0) => return Err("the guest left before greeting".into()),
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                Err(e) if quiet(&e) => continue,
                Err(e) => return Err(e.to_string()),
            }
            if let Some((HELLO, payload)) = take_frames(&mut buffer)?.into_iter().next() {
                let hello: serde_json::Value = serde_json::from_slice(&payload)
                    .map_err(|_| "an unreadable greeting".to_string())?;
                let code = hello["code"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_uppercase();
                let name: String = hello["name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(60)
                    .collect();
                break (
                    code,
                    if name.trim().is_empty() {
                        "A guest".to_string()
                    } else {
                        name
                    },
                );
            }
        };
        let (id, outgoing) = {
            let mut state = self.lock();
            if !same(code.as_bytes(), self.code.as_bytes()) {
                state.wrong += 1;
                let wrong = state.wrong;
                state.note(format!(
                    "{from} gave a wrong code ({wrong} of {MOST_WRONG_CODES})."
                ));
                if wrong >= MOST_WRONG_CODES {
                    state.note("Sharing ended after too many wrong codes.".into());
                    self.stopped.store(true, Ordering::Release);
                }
                drop(state);
                turn_away(&mut tls, b"The code is not this share's.");
                return Ok(());
            }
            if state
                .guests
                .iter()
                .filter(|g| g.view.phase != Phase::Gone)
                .count()
                >= MOST_GUESTS
            {
                drop(state);
                turn_away(&mut tls, b"This tab has as many guests as it takes.");
                return Ok(());
            }
            state.next_id += 1;
            let id = state.next_id;
            let (outgoing, queue) = mpsc::sync_channel::<Vec<u8>>(1024);
            state.guests.push(Guest {
                view: GuestView {
                    id,
                    name: name.clone(),
                    from: from.ip().to_string(),
                    phase: Phase::Asking,
                    can_type: false,
                },
                outgoing,
            });
            state.note(format!("{name} ({}) asks to join.", from.ip()));
            (id, queue)
        };
        let _ = tls.write_all(&frame(WAITING, b"The host is asked to let you in."));
        let _ = tls.flush();
        let result = self.carry(&mut tls, id, outgoing, buffer);
        let mut state = self.lock();
        if let Some(guest) = state.guests.iter_mut().find(|g| g.view.id == id) {
            guest.view.phase = Phase::Gone;
        }
        state.note(format!("{name} left."));
        drop(state);
        let _ = tls.flush();
        tls.conn.send_close_notify();
        let _ = tls.conn.complete_io(&mut tls.sock);
        result
    }

    fn carry(
        &self,
        tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
        id: u64,
        outgoing: Receiver<Vec<u8>>,
        mut buffer: Vec<u8>,
    ) -> Result<(), String> {
        let asked = Instant::now();
        loop {
            let phase = self
                .lock()
                .guests
                .iter()
                .find(|g| g.view.id == id)
                .map(|g| g.view.phase)
                .unwrap_or(Phase::Gone);
            // What is queued for the guest goes first, so a refusal or ending reaches it.
            let mut wrote = false;
            loop {
                match outgoing.try_recv() {
                    Ok(bytes) => {
                        tls.write_all(&bytes).map_err(|e| e.to_string())?;
                        wrote = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(()),
                }
            }
            if wrote {
                tls.flush().map_err(|e| e.to_string())?;
            }
            if self.stopped.load(Ordering::Acquire) {
                let _ = tls.write_all(&frame(END, b"The host stopped sharing."));
                return Ok(());
            }
            if phase == Phase::Gone {
                return Ok(());
            }
            if phase == Phase::Asking && asked.elapsed() > ANSWER_WAIT {
                let _ = tls.write_all(&frame(REFUSED, b"The host did not answer."));
                return Ok(());
            }
            let mut chunk = [0u8; 4096];
            match tls.read(&mut chunk) {
                Ok(0) => return Ok(()),
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                Err(e) if quiet(&e) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e.to_string()),
            }
            for (kind, payload) in take_frames(&mut buffer)? {
                if kind != INPUT {
                    continue;
                }
                let mut state = self.lock();
                let allowed = state
                    .guests
                    .iter()
                    .any(|g| g.view.id == id && g.view.phase == Phase::Watching && g.view.can_type);
                if allowed && !payload.is_empty() {
                    state.input.push(payload);
                }
            }
        }
    }

    pub fn invitation(&self, host: &str) -> String {
        Invitation {
            host: host.to_string(),
            port: self.address.port(),
            fingerprint: self.fingerprint.clone(),
            code: self.code.clone(),
        }
        .text()
    }
    pub fn port(&self) -> u16 {
        self.address.port()
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub fn status(&self) -> Status {
        let state = self.lock();
        Status {
            listening: self.address.ip().to_string(),
            port: self.address.port(),
            fingerprint: self.fingerprint.clone(),
            guests: state
                .guests
                .iter()
                .filter(|g| g.view.phase != Phase::Gone)
                .map(|g| g.view.clone())
                .collect(),
            stopped: self.is_stopped(),
            wrong_codes: state.wrong,
            log: state.log.clone(),
        }
    }
    /// The host's yes: the guest watches, and types if `can_type`.
    pub fn admit(&self, id: u64, can_type: bool) -> Result<(), String> {
        let mut state = self.lock();
        let size = state.size;
        let guest = state
            .guests
            .iter_mut()
            .find(|g| g.view.id == id && g.view.phase == Phase::Asking)
            .ok_or("That guest is not waiting.")?;
        guest.view.phase = Phase::Joining;
        guest.view.can_type = can_type;
        let name = guest.view.name.clone();
        let welcome =
            serde_json::json!({"rows": size.0, "cols": size.1, "can_type": can_type}).to_string();
        state.send(id, frame(WELCOME, welcome.as_bytes()));
        state.note(format!(
            "{name} was let in to {}.",
            if can_type { "type" } else { "watch" }
        ));
        Ok(())
    }
    /// The host's no, or sending a guest away.
    pub fn refuse(&self, id: u64) -> Result<(), String> {
        let mut state = self.lock();
        let guest = state
            .guests
            .iter_mut()
            .find(|g| g.view.id == id && g.view.phase != Phase::Gone)
            .ok_or("That guest has gone.")?;
        let message: &[u8] = if guest.view.phase == Phase::Asking {
            b"The host did not let you in."
        } else {
            b"The host ended your place in this tab."
        };
        let _ = guest.outgoing.try_send(frame(REFUSED, message));
        guest.view.phase = Phase::Gone;
        Ok(())
    }
    pub fn set_typing(&self, id: u64, can_type: bool) -> Result<(), String> {
        let mut state = self.lock();
        let guest = state
            .guests
            .iter_mut()
            .find(|g| g.view.id == id && matches!(g.view.phase, Phase::Joining | Phase::Watching))
            .ok_or("That guest is not in the tab.")?;
        guest.view.can_type = can_type;
        state.send(id, frame(TYPING, &[u8::from(can_type)]));
        Ok(())
    }
    /// What the tab shows, as it arrives from its connection.
    pub fn output(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut state = self.lock();
        let watching: Vec<u64> = state
            .guests
            .iter()
            .filter(|g| g.view.phase == Phase::Watching)
            .map(|g| g.view.id)
            .collect();
        for id in watching {
            state.send(id, frame(OUTPUT, bytes));
        }
    }
    /// Called by the tab before it takes new output: a guest just let in gets the screen as it is
    /// (`screen`, in escape sequences), every guest a new size, and the tab gets what guests typed.
    pub fn pump(&self, size: (u16, u16), screen: impl FnOnce() -> Vec<u8>) -> Vec<Vec<u8>> {
        let mut state = self.lock();
        if state.size != size {
            state.size = size;
            let message = serde_json::json!({"rows": size.0, "cols": size.1}).to_string();
            let ids: Vec<u64> = state
                .guests
                .iter()
                .filter(|g| matches!(g.view.phase, Phase::Joining | Phase::Watching))
                .map(|g| g.view.id)
                .collect();
            for id in ids {
                state.send(id, frame(SIZE, message.as_bytes()));
            }
        }
        let joining: Vec<u64> = state
            .guests
            .iter()
            .filter(|g| g.view.phase == Phase::Joining)
            .map(|g| g.view.id)
            .collect();
        if !joining.is_empty() {
            let screen = screen();
            for id in joining {
                state.send(id, frame(SNAPSHOT, &screen));
                if let Some(guest) = state
                    .guests
                    .iter_mut()
                    .find(|g| g.view.id == id && g.view.phase == Phase::Joining)
                {
                    guest.view.phase = Phase::Watching;
                }
            }
        }
        state
            .guests
            .retain(|g| g.view.phase != Phase::Gone || g.outgoing.try_send(Vec::new()).is_ok());
        std::mem::take(&mut state.input)
    }
}

/// Says no and closes, so that the words arrive before the connection ends.
fn turn_away(tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>, words: &[u8]) {
    let _ = tls.write_all(&frame(REFUSED, words));
    let _ = tls.flush();
    tls.conn.send_close_notify();
    let _ = tls.conn.complete_io(&mut tls.sock);
}

/// The guest's side checks that the certificate is the one the invitation names, and no other.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if same(
            fingerprint(end_entity.as_ref()).as_bytes(),
            self.fingerprint.as_bytes(),
        ) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "the certificate is not the one the invitation names".into(),
            ))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// What a guest hears from the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Waiting(String),
    Welcome {
        rows: u16,
        cols: u16,
        can_type: bool,
    },
    Refused(String),
    Screen(Vec<u8>),
    Output(Vec<u8>),
    Size {
        rows: u16,
        cols: u16,
    },
    Typing(bool),
    End(String),
}

/// The guest's connection to a shared tab.
pub struct Joined {
    tls: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    buffer: Vec<u8>,
}

impl Joined {
    /// Connects to the invitation's host, checks its certificate, and gives the code and `name`.
    pub fn connect(invitation: &Invitation, name: &str) -> Result<Self, String> {
        let provider = crate::web_fetch::tls_provider();
        let config = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| e.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned {
                fingerprint: invitation.fingerprint.clone(),
                provider,
            }))
            .with_no_client_auth();
        let stream =
            crate::reach::connect(&invitation.host, invitation.port, Duration::from_secs(10))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        let name_for_tls = ServerName::try_from("linxterm-share").map_err(|e| e.to_string())?;
        let connection = rustls::ClientConnection::new(Arc::new(config), name_for_tls)
            .map_err(|e| e.to_string())?;
        let mut tls = rustls::StreamOwned::new(connection, stream);
        while tls.conn.is_handshaking() {
            tls.conn.complete_io(&mut tls.sock).map_err(|e| {
                if e.to_string().contains("invitation names") {
                    "The computer that answered is not the one that made the invitation: its certificate is another.".to_string()
                } else {
                    format!("The secure connection failed: {e}")
                }
            })?;
        }
        let hello = serde_json::json!({"code": invitation.code, "name": name}).to_string();
        tls.write_all(&frame(HELLO, hello.as_bytes()))
            .map_err(|e| e.to_string())?;
        tls.flush().map_err(|e| e.to_string())?;
        tls.sock
            .set_read_timeout(Some(Duration::from_millis(50)))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            tls,
            buffer: Vec::new(),
        })
    }

    /// What has arrived, waiting up to about 50 ms; None when the host has closed.
    pub fn hear(&mut self) -> Result<Option<Vec<Heard>>, String> {
        let mut chunk = [0u8; 16384];
        match self.tls.read(&mut chunk) {
            Ok(0) => return Ok(None),
            Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
            Err(e) if quiet(&e) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        let text = |p: &[u8]| String::from_utf8_lossy(p).to_string();
        let mut heard = Vec::new();
        for (kind, payload) in take_frames(&mut self.buffer)? {
            heard.push(match kind {
                WAITING => Heard::Waiting(text(&payload)),
                WELCOME | SIZE => {
                    let v: serde_json::Value =
                        serde_json::from_slice(&payload).map_err(|e| e.to_string())?;
                    let rows = v["rows"].as_u64().unwrap_or(24).clamp(2, 250) as u16;
                    let cols = v["cols"].as_u64().unwrap_or(80).clamp(10, 400) as u16;
                    if kind == WELCOME {
                        Heard::Welcome {
                            rows,
                            cols,
                            can_type: v["can_type"].as_bool().unwrap_or(false),
                        }
                    } else {
                        Heard::Size { rows, cols }
                    }
                }
                REFUSED => Heard::Refused(text(&payload)),
                SNAPSHOT => Heard::Screen(payload),
                OUTPUT => Heard::Output(payload),
                TYPING => Heard::Typing(payload.first() == Some(&1)),
                END => Heard::End(text(&payload)),
                _ => continue,
            });
        }
        Ok(Some(heard))
    }

    /// Keys typed by the guest; the host drops them unless it let the guest type.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.tls
            .write_all(&frame(INPUT, bytes))
            .map_err(|e| e.to_string())?;
        self.tls.flush().map_err(|e| e.to_string())
    }

    pub fn close(mut self) {
        self.tls.conn.send_close_notify();
        let _ = self.tls.conn.complete_io(&mut self.tls.sock);
    }
}
