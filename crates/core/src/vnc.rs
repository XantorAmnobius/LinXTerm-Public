//! A VNC client over TCP, on its own thread: the picture is kept here, and the window reads it.
//!
//! Classic VNC is not encrypted and its password check is weak, so the session dialog and the tab
//! both say so unless the server offered VeNCrypt with a certificate, which is then always chosen.
//! A password is held only long enough to answer the challenge.
pub mod wire;

use crate::agent_picture::{
    scaled, zoom_asked, Canvas, Notes, Overlay, Pointer, Region, Shot, DEFAULT_HEIGHT,
    DEFAULT_WIDTH,
};
use crate::{Session, Settings};
use flate2::{Decompress, FlushDecompress, Status};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, Notify};
use wire::*;
use zeroize::Zeroizing;

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const REPLY_WAIT: Duration = Duration::from_secs(30);
const MOST_ATTEMPTS_TEXT: usize = 4096;
const SECURITY_NONE: u8 = 1;
const SECURITY_VNC: u8 = 2;
const SECURITY_VENCRYPT: u8 = 19;
/// VeNCrypt with a server certificate: plain sign-in, VNC password, or none, in that order.
const VENCRYPT_X509: [u32; 3] = [262, 261, 260];

#[derive(Clone, Debug, Serialize, Default)]
pub struct Challenge {
    pub id: u64,
    pub kind: String,
    pub prompt: String,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Snapshot {
    /// connecting, password, connected, closed or failed.
    pub phase: String,
    pub message: String,
    pub width: u16,
    pub height: u16,
    /// Rises each time the picture changes.
    pub frame_serial: u64,
    pub desktop_name: String,
    pub challenge: Option<Challenge>,
    /// The connection is protected by TLS (VeNCrypt).
    pub encrypted: bool,
    /// Rises each time the desktop offers clipboard text this session accepts.
    pub clipboard_serial: u64,
}

pub enum Input {
    Key(u32, bool),
    Pointer(u8, u16, u16),
    Clipboard(String),
    /// The desktop's size, for a desktop of LinXTerm's own.
    Size(u16, u16),
}

/// What the server and this client settled on.
enum Security {
    Done,
    Tls(u32),
}

#[derive(Default)]
struct Shared {
    snapshot: Mutex<Snapshot>,
    frame: Mutex<Option<Frame>>,
    answer: Mutex<Option<oneshot::Sender<Zeroizing<String>>>>,
    stop: AtomicBool,
    wake: Notify,
    next_id: AtomicU64,
    clipboard_allowed: AtomicBool,
    clipboard: Mutex<Option<String>>,
    /// The password of a desktop LinXTerm runs itself, answered without asking.
    own_password: Mutex<Option<Zeroizing<String>>>,
    /// That desktop may still be starting, so a refused connection is tried again for a while.
    wait_for_server: AtomicBool,
    /// A desktop of LinXTerm's own, and the number of its screen once it has told it.
    own: AtomicBool,
    screen: AtomicU64,
}

impl Shared {
    fn update(&self, change: impl FnOnce(&mut Snapshot)) {
        change(&mut self.snapshot.lock().unwrap());
    }
    async fn stopped(&self) {
        loop {
            let notified = self.wake.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
    async fn ask(&self, prompt: &str) -> Result<Zeroizing<String>, String> {
        if let Some(own) = self.own_password.lock().unwrap().clone() {
            return Ok(own);
        }
        self.ask_kind("password", prompt).await
    }
    async fn ask_kind(&self, kind: &str, prompt: &str) -> Result<Zeroizing<String>, String> {
        let (tx, rx) = oneshot::channel();
        *self.answer.lock().unwrap() = Some(tx);
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.update(|s| {
            s.phase = "password".into();
            s.message = prompt.to_string();
            s.challenge = Some(Challenge {
                id,
                kind: kind.into(),
                prompt: prompt.to_string(),
            });
        });
        let result = tokio::select! {
            _ = self.stopped() => Err("Connection cancelled.".to_string()),
            answer = tokio::time::timeout(Duration::from_secs(180), rx) => match answer {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(_)) => Err("Connection cancelled.".to_string()),
                Err(_) => Err("Sign-in timed out.".to_string()),
            },
        };
        self.update(|s| {
            s.challenge = None;
            s.phase = "connecting".into();
        });
        result
    }
}

/// One VNC connection. Dropping it ends the connection and its thread.
pub struct VncConnection {
    shared: Arc<Shared>,
    input: mpsc::UnboundedSender<Input>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl VncConnection {
    pub fn connect(session: &Session) -> Result<Self, String> {
        Self::connect_with(session, None)
    }
    /// A desktop LinXTerm runs itself on this computer, such as an X desktop in a tab: its
    /// password is LinXTerm's, and the connection waits while the desktop starts.
    pub fn connect_own(session: &Session, password: Zeroizing<String>) -> Result<Self, String> {
        Self::connect_with(session, Some(password))
    }
    fn connect_with(session: &Session, own: Option<Zeroizing<String>>) -> Result<Self, String> {
        session.validate()?;
        session.routed()?;
        if !matches!(session.settings, Settings::Vnc { .. }) {
            return Err("This is not a VNC session.".into());
        }
        let shared = Arc::new(Shared::default());
        shared
            .wait_for_server
            .store(own.is_some(), Ordering::SeqCst);
        shared.own.store(own.is_some(), Ordering::SeqCst);
        *shared.own_password.lock().unwrap() = own;
        shared.clipboard_allowed.store(
            matches!(
                session.settings,
                Settings::Vnc {
                    clipboard: true,
                    ..
                }
            ),
            Ordering::SeqCst,
        );
        shared.update(|s| {
            s.phase = "connecting".into();
            s.message = format!("Connecting to {}:{}\u{2026}", session.host, session.port);
        });
        let (input, receiver) = mpsc::unbounded_channel();
        let owner = shared.clone();
        let (host, port) = (session.host.clone(), session.port);
        let proxy = match &session.settings {
            Settings::Vnc { proxy, .. } => proxy.clone(),
            _ => None,
        };
        let worker = std::thread::Builder::new()
            .name("linxterm-vnc".into())
            .spawn(move || {
                let result = crate::contained(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())
                        .and_then(|runtime| {
                            runtime.block_on(run(&host, port, proxy.as_ref(), &owner, receiver))
                        })
                });
                let stopped = owner.stop.load(Ordering::SeqCst);
                owner.update(|s| {
                    s.challenge = None;
                    match &result {
                        Ok(()) => {
                            s.phase = "closed".into();
                            s.message = "The connection was closed.".into();
                        }
                        Err(_) if stopped => {
                            s.phase = "closed".into();
                            s.message = "Disconnected.".into();
                        }
                        Err(error) => {
                            s.phase = "failed".into();
                            s.message = error.clone();
                        }
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            shared,
            input,
            worker: Some(worker),
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.snapshot.lock().unwrap().clone()
    }
    /// The whole picture, for showing or capturing.
    pub fn frame(&self) -> Option<Frame> {
        self.shared.frame.lock().unwrap().clone()
    }
    /// Copies only if the window does not already have this serial.
    pub fn with_frame<T>(&self, read: impl FnOnce(&Frame) -> T) -> Option<T> {
        self.shared.frame.lock().unwrap().as_ref().map(read)
    }
    pub fn respond(&self, id: u64, value: String) -> Result<(), String> {
        let answer = Zeroizing::new(value);
        let current = self.snapshot().challenge.map(|c| c.id);
        if current != Some(id) {
            return Err("This sign-in request is no longer active.".into());
        }
        let sender = self
            .shared
            .answer
            .lock()
            .unwrap()
            .take()
            .ok_or("This sign-in request is no longer active.")?;
        sender
            .send(answer)
            .map_err(|_| "This sign-in request is no longer active.".to_string())
    }
    /// Clipboard text the desktop offered since this was last asked.
    pub fn take_clipboard(&self) -> Option<String> {
        self.shared.clipboard.lock().unwrap().take()
    }
    /// One action from an agent, in remote pixels. `pointer` holds where the pointer last was.
    pub fn agent_action(
        &self,
        pointer: &mut (u16, u16),
        a: &serde_json::Value,
    ) -> Result<(), String> {
        let snapshot = self.snapshot();
        if snapshot.phase != "connected" {
            return Err("This VNC connection is not connected.".into());
        }
        let coordinate = |name: &str, was: u16, size: u16| -> Result<u16, String> {
            match a.get(name) {
                None => Ok(was),
                Some(value) => value
                    .as_u64()
                    .filter(|n| *n < u64::from(size))
                    .map(|n| n as u16)
                    .ok_or_else(|| format!("{name} is outside the desktop.")),
            }
        };
        let button = || match a.get("button").and_then(|b| b.as_str()).unwrap_or("left") {
            "left" => Ok(1_u8),
            "middle" => Ok(2),
            "right" => Ok(4),
            _ => Err("button must be left, middle or right.".to_string()),
        };
        let text = |name: &str| {
            a.get(name)
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{name} is required."))
        };
        let action = text("action")?;
        match action {
            "move" | "click" | "double_click" | "press" | "release" | "scroll" => {
                let x = coordinate("x", pointer.0, snapshot.width)?;
                let y = coordinate("y", pointer.1, snapshot.height)?;
                match action {
                    "move" => self.send(Input::Pointer(0, x, y))?,
                    "press" => self.send(Input::Pointer(button()?, x, y))?,
                    "release" => self.send(Input::Pointer(0, x, y))?,
                    "click" | "double_click" => {
                        let bit = button()?;
                        for _ in 0..if action == "click" { 1 } else { 2 } {
                            self.send(Input::Pointer(bit, x, y))?;
                            self.send(Input::Pointer(0, x, y))?;
                        }
                    }
                    _ => {
                        let ticks = a.get("ticks").and_then(|t| t.as_i64()).unwrap_or(-1);
                        if !(-20..=20).contains(&ticks) {
                            return Err("ticks must be from -20 to 20.".into());
                        }
                        let bit = if ticks > 0 { 8 } else { 16 };
                        for _ in 0..ticks.abs() {
                            self.send(Input::Pointer(bit, x, y))?;
                            self.send(Input::Pointer(0, x, y))?;
                        }
                    }
                }
                *pointer = (x, y);
            }
            "key" => {
                let keysym = keysym_of_named(text("key")?).ok_or("Unknown key name.")?;
                self.send(Input::Key(keysym, true))?;
                self.send(Input::Key(keysym, false))?;
            }
            "text" => {
                let typed = text("text")?;
                if typed.chars().count() > 4096 {
                    return Err("Send at most 4096 characters at a time.".into());
                }
                for character in typed.chars() {
                    for (keysym, down) in typed_char(character) {
                        self.send(Input::Key(keysym, down))?;
                    }
                }
            }
            _ => return Err("Unknown action.".into()),
        }
        Ok(())
    }
    pub fn send(&self, input: Input) -> Result<(), String> {
        self.input
            .send(input)
            .map_err(|_| "The VNC connection has ended.".to_string())
    }
}

impl Drop for VncConnection {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_waiters();
        if let Some(worker) = self.worker.take() {
            // Its reads wake on the stop above, so this does not hold up the window for long.
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = worker.join();
                let _ = done.send(());
            });
            let _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }
}

async fn read_exact<R: AsyncRead + Unpin>(
    reader: &mut R,
    shared: &Shared,
    bytes: &mut [u8],
) -> Result<(), String> {
    let read = reader.read_exact(bytes);
    tokio::select! {
        _ = shared.stopped() => Err("Disconnected.".to_string()),
        result = read => result.map(|_| ()).map_err(|error| {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                "The VNC server closed the connection.".to_string()
            } else {
                format!("The VNC connection was lost: {error}")
            }
        }),
    }
}

async fn read_u8<R: AsyncRead + Unpin>(reader: &mut R, shared: &Shared) -> Result<u8, String> {
    let mut bytes = [0_u8; 1];
    read_exact(reader, shared, &mut bytes).await?;
    Ok(bytes[0])
}

async fn read_u16<R: AsyncRead + Unpin>(reader: &mut R, shared: &Shared) -> Result<u16, String> {
    let mut bytes = [0_u8; 2];
    read_exact(reader, shared, &mut bytes).await?;
    Ok(u16::from_be_bytes(bytes))
}

async fn read_u32<R: AsyncRead + Unpin>(reader: &mut R, shared: &Shared) -> Result<u32, String> {
    let mut bytes = [0_u8; 4];
    read_exact(reader, shared, &mut bytes).await?;
    Ok(u32::from_be_bytes(bytes))
}

/// A bounded text the server chose, cleaned before anyone sees it.
async fn read_text<R: AsyncRead + Unpin>(
    reader: &mut R,
    shared: &Shared,
    length: u32,
) -> Result<String, String> {
    let mut kept = vec![0_u8; (length as usize).min(MOST_ATTEMPTS_TEXT)];
    read_exact(reader, shared, &mut kept).await?;
    let mut left = u64::from(length) - kept.len() as u64;
    let mut sink = [0_u8; 4096];
    while left > 0 {
        let take = left.min(sink.len() as u64) as usize;
        read_exact(reader, shared, &mut sink[..take]).await?;
        left -= take as u64;
    }
    Ok(String::from_utf8_lossy(&kept)
        .chars()
        .filter(|c| !c.is_control())
        .take(1024)
        .collect())
}

/// Returns whether the server wants another password.
/// The password or sign-in that follows a VeNCrypt certificate, and the server's verdict.
async fn tls_sign_in<S>(
    stream: &mut S,
    shared: &Shared,
    subtype: u32,
    minor: u8,
) -> Result<(), String>
where
    S: AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    match subtype {
        261 => {
            let mut challenge = [0_u8; 16];
            read_exact(stream, shared, &mut challenge).await?;
            let password = shared.ask("VNC password").await?;
            let answer = vnc_response(password.as_bytes(), &challenge);
            stream.write_all(&answer).await.map_err(|e| e.to_string())?;
        }
        262 => {
            let user = shared.ask_kind("username", "VNC username").await?;
            let password = shared.ask("VNC password").await?;
            let mut message = Zeroizing::new(Vec::new());
            message.extend_from_slice(&(user.len() as u32).to_be_bytes());
            message.extend_from_slice(&(password.len() as u32).to_be_bytes());
            message.extend_from_slice(user.as_bytes());
            message.extend_from_slice(password.as_bytes());
            stream
                .write_all(&message)
                .await
                .map_err(|e| e.to_string())?;
        }
        _ => {}
    }
    stream.flush().await.map_err(|e| e.to_string())?;
    let result = read_u32(stream, shared).await?;
    if result != 0 {
        let reason = if minor == 8 {
            let length = read_u32(stream, shared).await?;
            read_text(stream, shared, length).await?
        } else {
            String::new()
        };
        return Err(format!("The VNC server refused the sign-in. {reason}"));
    }
    Ok(())
}

/// Asks about a certificate the system cannot vouch for, before anything secret is sent.
async fn check_certificate(
    tls: &crate::sftp::ftp::Tls,
    shared: &Shared,
    host: &str,
    port: u16,
) -> Result<(), String> {
    use crate::sftp::ftp::{remember_certificate, remembered_certificates};
    let (fingerprint, trusted, reason) = {
        let seen = tls.seen.lock().unwrap();
        (seen.fingerprint.clone(), seen.trusted, seen.reason.clone())
    };
    let target = format!("vnc:{}:{port}", host.to_ascii_lowercase());
    let saved = remembered_certificates().certificates.get(&target).cloned();
    if trusted || saved.as_deref() == Some(fingerprint.as_str()) {
        return Ok(());
    }
    let changed = if saved.is_some() {
        "WARNING: this is not the certificate you told LinXTerm to remember. "
    } else {
        ""
    };
    let answer = shared
        .ask_kind(
            "certificate",
            &format!("{changed}This server's certificate could not be verified ({reason}). Check its fingerprint: {fingerprint}"),
        )
        .await?;
    match answer.as_str() {
        "accept_once" => Ok(()),
        "accept_always" => remember_certificate(&target, &fingerprint),
        _ => Err("The server's certificate was not accepted.".into()),
    }
}

async fn authenticate<S>(stream: &mut S, shared: &Shared, minor: u8) -> Result<Security, String>
where
    S: AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let chosen = if minor == 3 {
        let offered = read_u32(stream, shared).await?;
        match offered {
            0 => {
                let length = read_u32(stream, shared).await?;
                let reason = read_text(stream, shared, length).await?;
                return Err(format!("The VNC server refused the connection: {reason}"));
            }
            1 => SECURITY_NONE,
            2 => SECURITY_VNC,
            other => {
                return Err(format!(
                    "This VNC server uses security this client does not support ({other})."
                ))
            }
        }
    } else {
        let count = read_u8(stream, shared).await?;
        if count == 0 {
            let length = read_u32(stream, shared).await?;
            let reason = read_text(stream, shared, length).await?;
            return Err(format!("The VNC server refused the connection: {reason}"));
        }
        let mut offered = vec![0_u8; usize::from(count)];
        read_exact(stream, shared, &mut offered).await?;
        let chosen = if offered.contains(&SECURITY_VENCRYPT) {
            SECURITY_VENCRYPT
        } else if offered.contains(&SECURITY_VNC) {
            SECURITY_VNC
        } else if offered.contains(&SECURITY_NONE) {
            SECURITY_NONE
        } else {
            return Err(format!("This VNC server offers only security this client does not support ({offered:?}). Password or no security must be enabled on it."));
        };
        stream
            .write_all(&[chosen])
            .await
            .map_err(|e| e.to_string())?;
        chosen
    };
    if chosen == SECURITY_VENCRYPT {
        stream.flush().await.map_err(|e| e.to_string())?;
        let mut version = [0_u8; 2];
        tokio::time::timeout(REPLY_WAIT, read_exact(stream, shared, &mut version))
            .await
            .map_err(|_| {
                "This VNC server offered encryption and then said nothing.".to_string()
            })??;
        if (version[0], version[1]) < (0, 2) {
            return Err("This VNC server's VeNCrypt is too old for this client.".into());
        }
        stream.write_all(&[0, 2]).await.map_err(|e| e.to_string())?;
        stream.flush().await.map_err(|e| e.to_string())?;
        if read_u8(stream, shared).await? != 0 {
            return Err("This VNC server refused the VeNCrypt version.".into());
        }
        let count = read_u8(stream, shared).await?;
        let mut kinds = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            kinds.push(read_u32(stream, shared).await?);
        }
        let Some(subtype) = VENCRYPT_X509.iter().copied().find(|k| kinds.contains(k)) else {
            return Err(format!("This VNC server offers only VeNCrypt types without a certificate, or none this client can use ({kinds:?}). Enable X509Vnc, X509Plain or X509None."));
        };
        stream
            .write_all(&subtype.to_be_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stream.flush().await.map_err(|e| e.to_string())?;
        if read_u8(stream, shared).await? != 1 {
            return Err("This VNC server refused the encryption it offered.".into());
        }
        return Ok(Security::Tls(subtype));
    }
    if chosen == SECURITY_VNC {
        let mut challenge = [0_u8; 16];
        read_exact(stream, shared, &mut challenge).await?;
        let password = shared.ask("VNC password").await?;
        let answer = vnc_response(password.as_bytes(), &challenge);
        drop(password);
        stream.write_all(&answer).await.map_err(|e| e.to_string())?;
    }
    if chosen == SECURITY_VNC || minor == 8 {
        let result = read_u32(stream, shared).await?;
        if result != 0 {
            let reason = if minor == 8 {
                let length = read_u32(stream, shared).await?;
                read_text(stream, shared, length).await?
            } else {
                String::new()
            };
            return Err(if reason.is_empty() {
                "The VNC server did not accept the password.".to_string()
            } else {
                format!("The VNC server did not accept the password: {reason}")
            });
        }
    }
    Ok(Security::Done)
}

/// Inflates ZRLE data, whose zlib stream carries on from one rectangle to the next.
struct Inflater(Decompress);

impl Inflater {
    fn new() -> Self {
        Self(Decompress::new(true))
    }
    /// Stops at `limit`, since a small input can inflate to a great deal.
    fn inflate(&mut self, input: &[u8], limit: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(limit.min(1 << 20));
        let mut chunk = vec![0_u8; 64 * 1024];
        let mut consumed = 0;
        loop {
            let before_in = self.0.total_in();
            let before_out = self.0.total_out();
            let status = self
                .0
                .decompress(&input[consumed..], &mut chunk, FlushDecompress::Sync)
                .map_err(|_| "The VNC server sent damaged picture data.".to_string())?;
            consumed += (self.0.total_in() - before_in) as usize;
            let made = (self.0.total_out() - before_out) as usize;
            if out.len() + made > limit {
                return Err(
                    "The VNC server sent more picture data than a rectangle can hold.".into(),
                );
            }
            out.extend_from_slice(&chunk[..made]);
            if consumed >= input.len() && made < chunk.len() {
                return Ok(out);
            }
            if status == Status::StreamEnd || (made == 0 && self.0.total_in() == before_in) {
                return Ok(out);
            }
        }
    }
}

/// The largest a rectangle's ZRLE tiles can take once inflated: a raw tile, for each tile.
fn zrle_limit(width: u16, height: u16) -> usize {
    let tiles = usize::from(width).div_ceil(64) * usize::from(height).div_ceil(64);
    // Palette runs can take more bytes than pixels, but not without bound: each code is a pixel.
    tiles * 32 + usize::from(width) * usize::from(height) * 8
}

async fn decode_rectangle<R: AsyncRead + Unpin>(
    reader: &mut R,
    shared: &Shared,
    inflater: &mut Inflater,
    tight: &mut [Inflater; 4],
    encoding: i32,
    (x, y, width, height): (u16, u16, u16, u16),
) -> Result<(), String> {
    match encoding {
        ENCODING_RAW => {
            check(shared, x, y, width, height)?;
            let mut pixels = vec![0_u8; usize::from(width) * usize::from(height) * 4];
            read_exact(reader, shared, &mut pixels).await?;
            with_frame(shared, |frame| frame.put(x, y, width, height, &pixels));
        }
        ENCODING_COPY_RECT => {
            let (from_x, from_y) = (
                read_u16(reader, shared).await?,
                read_u16(reader, shared).await?,
            );
            check(shared, x, y, width, height)?;
            check(shared, from_x, from_y, width, height)?;
            with_frame(shared, |frame| {
                frame.copy_rect(x, y, width, height, from_x, from_y)
            });
        }
        ENCODING_RRE => {
            check(shared, x, y, width, height)?;
            let count = read_u32(reader, shared).await?;
            if u64::from(count) > u64::from(width) * u64::from(height) {
                return Err("The VNC server sent more parts than a rectangle has pixels.".into());
            }
            let mut background = [0_u8; 4];
            read_exact(reader, shared, &mut background).await?;
            with_frame(shared, |frame| frame.fill(x, y, width, height, background));
            for _ in 0..count {
                let mut part = [0_u8; 12];
                read_exact(reader, shared, &mut part).await?;
                let pixel = [part[0], part[1], part[2], part[3]];
                let at_x = u16::from_be_bytes([part[4], part[5]]);
                let at_y = u16::from_be_bytes([part[6], part[7]]);
                let part_width = u16::from_be_bytes([part[8], part[9]]);
                let part_height = u16::from_be_bytes([part[10], part[11]]);
                if u32::from(at_x) + u32::from(part_width) > u32::from(width)
                    || u32::from(at_y) + u32::from(part_height) > u32::from(height)
                {
                    return Err("The VNC server sent a part outside its rectangle.".into());
                }
                with_frame(shared, |frame| {
                    frame.fill(x + at_x, y + at_y, part_width, part_height, pixel)
                });
            }
        }
        ENCODING_HEXTILE => {
            check(shared, x, y, width, height)?;
            decode_hextile(reader, shared, x, y, width, height).await?;
        }
        ENCODING_TIGHT => {
            check(shared, x, y, width, height)?;
            let control = read_u8(reader, shared).await?;
            for (index, stream) in tight.iter_mut().enumerate() {
                if control & (1 << index) != 0 {
                    *stream = Inflater::new();
                }
            }
            match control >> 4 {
                8 => {
                    let mut raw = [0_u8; 3];
                    read_exact(reader, shared, &mut raw).await?;
                    with_frame(shared, |frame| {
                        frame.fill(x, y, width, height, tight_pixel(&raw))
                    });
                }
                kind @ 0..=7 => {
                    let filter = if kind & 4 != 0 {
                        match read_u8(reader, shared).await? {
                            0 => TightFilter::Copy,
                            1 => {
                                let count = usize::from(read_u8(reader, shared).await?) + 1;
                                let mut raw = vec![0_u8; count * 3];
                                read_exact(reader, shared, &mut raw).await?;
                                TightFilter::Palette(raw.chunks(3).map(tight_pixel).collect())
                            }
                            2 => TightFilter::Gradient,
                            other => {
                                return Err(format!(
                                    "The VNC server used an unknown Tight filter ({other})."
                                ))
                            }
                        }
                    } else {
                        TightFilter::Copy
                    };
                    let size = filter.data_size(width, height);
                    let data = if size < 12 {
                        let mut raw = vec![0_u8; size];
                        read_exact(reader, shared, &mut raw).await?;
                        raw
                    } else {
                        let mut length = 0_usize;
                        for shift in [0, 7, 14] {
                            let byte = read_u8(reader, shared).await?;
                            length |= usize::from(byte & 0x7f) << shift;
                            if byte & 0x80 == 0 {
                                break;
                            }
                        }
                        let mut compressed = vec![0_u8; length];
                        read_exact(reader, shared, &mut compressed).await?;
                        tight[usize::from(kind & 3)].inflate(&compressed, size)?
                    };
                    let mut failure = Ok(());
                    with_frame(shared, |frame| {
                        failure = tight_paint(frame, (x, y, width, height), &filter, &data)
                    });
                    failure?;
                }
                other => {
                    return Err(format!(
                        "The VNC server used a Tight format it was not offered ({other})."
                    ))
                }
            }
        }
        ENCODING_ZRLE => {
            check(shared, x, y, width, height)?;
            let length = read_u32(reader, shared).await?;
            if length > MOST_ZRLE_BYTES {
                return Err("The VNC server sent an overlong rectangle.".into());
            }
            let mut compressed = vec![0_u8; length as usize];
            read_exact(reader, shared, &mut compressed).await?;
            let inflated = inflater.inflate(&compressed, zrle_limit(width, height))?;
            let mut failure = Ok(());
            with_frame(shared, |frame| {
                failure = decode_zrle(frame, x, y, width, height, &inflated)
            });
            failure?;
        }
        other => {
            return Err(format!(
                "The VNC server used a picture encoding it was not offered ({other})."
            ))
        }
    }
    Ok(())
}

fn check(shared: &Shared, x: u16, y: u16, width: u16, height: u16) -> Result<(), String> {
    shared
        .frame
        .lock()
        .unwrap()
        .as_ref()
        .ok_or("No picture yet.")?
        .check(x, y, width, height)
}

fn with_frame(shared: &Shared, change: impl FnOnce(&mut Frame)) {
    if let Some(frame) = shared.frame.lock().unwrap().as_mut() {
        change(frame);
    }
}

async fn decode_hextile<R: AsyncRead + Unpin>(
    reader: &mut R,
    shared: &Shared,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
) -> Result<(), String> {
    let mut colours = HextileColours::default();
    let mut tile_y = 0;
    while tile_y < height {
        let tile_height = 16.min(height - tile_y);
        let mut tile_x = 0;
        while tile_x < width {
            let tile_width = 16.min(width - tile_x);
            let (at_x, at_y) = (x + tile_x, y + tile_y);
            let flags = read_u8(reader, shared).await?;
            if flags & HEXTILE_RAW != 0 {
                let mut pixels = vec![0_u8; usize::from(tile_width) * usize::from(tile_height) * 4];
                read_exact(reader, shared, &mut pixels).await?;
                with_frame(shared, |frame| {
                    frame.put(at_x, at_y, tile_width, tile_height, &pixels)
                });
            } else {
                if flags & HEXTILE_BACKGROUND != 0 {
                    read_exact(reader, shared, &mut colours.background).await?;
                }
                if flags & HEXTILE_FOREGROUND != 0 {
                    read_exact(reader, shared, &mut colours.foreground).await?;
                }
                let background = colours.background;
                with_frame(shared, |frame| {
                    frame.fill(at_x, at_y, tile_width, tile_height, background)
                });
                if flags & HEXTILE_ANY_SUBRECTS != 0 {
                    let count = usize::from(read_u8(reader, shared).await?);
                    let each = if flags & HEXTILE_COLOURED != 0 { 6 } else { 2 };
                    let mut bytes = vec![0_u8; count * each];
                    read_exact(reader, shared, &mut bytes).await?;
                    let mut failure = Ok(());
                    with_frame(shared, |frame| {
                        failure = paint_hextile_subrects(
                            frame,
                            at_x,
                            at_y,
                            tile_width,
                            tile_height,
                            flags,
                            &colours,
                            &bytes,
                        )
                    });
                    failure?;
                }
            }
            tile_x += tile_width;
        }
        tile_y += tile_height;
    }
    Ok(())
}

async fn run(
    host: &str,
    port: u16,
    proxy: Option<&crate::proxy::Proxy>,
    shared: &Shared,
    input: mpsc::UnboundedReceiver<Input>,
) -> Result<(), String> {
    let address = host.trim_start_matches('[').trim_end_matches(']');
    let connect = async {
        match proxy {
            Some(proxy) => crate::proxy::connect(proxy, address, port, None).await,
            None if shared.wait_for_server.load(Ordering::SeqCst) => {
                let mut tries = 0;
                loop {
                    match TcpStream::connect((address, port)).await {
                        Ok(stream) => break Ok(stream),
                        Err(error)
                            if error.kind() == std::io::ErrorKind::ConnectionRefused
                                && tries < 60 =>
                        {
                            tries += 1;
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                        Err(error) => break Err(error.to_string()),
                    }
                }
            }
            None => TcpStream::connect((address, port))
                .await
                .map_err(|error| error.to_string()),
        }
    };
    let stream = tokio::select! {
        _ = shared.stopped() => return Err("Disconnected.".to_string()),
        result = tokio::time::timeout(CONNECT_WAIT, connect) => result
            .map_err(|_| format!("{host}:{port} did not answer in time."))?
            .map_err(|error| format!("Could not connect to {host}:{port}: {error}"))?,
    };
    let _ = stream.set_nodelay(true);
    let mut stream = BufReader::new(stream);
    // The server speaks first, and something that is not VNC is told apart here.
    let mut greeting = [0_u8; 12];
    tokio::select! {
        _ = shared.stopped() => return Err("Disconnected.".to_string()),
        result = tokio::time::timeout(REPLY_WAIT, read_exact(&mut stream, shared, &mut greeting)) => result
            .map_err(|_| "This does not seem to be a VNC server: it said nothing.".to_string())??,
    };
    let minor = choose_version(&greeting)?;
    stream
        .write_all(version_reply(minor))
        .await
        .map_err(|e| e.to_string())?;
    match authenticate(&mut stream, shared, minor).await? {
        Security::Done => serve(stream, shared, input).await,
        Security::Tls(subtype) => {
            if !stream.buffer().is_empty() {
                return Err("The VNC server sent more than it should have before the secure connection, so it was closed.".into());
            }
            let plain = stream.into_inner();
            let tls = crate::sftp::ftp::Tls::new(host)?;
            let wrapped = tokio::select! {
                _ = shared.stopped() => return Err("Disconnected.".to_string()),
                result = tokio::time::timeout(CONNECT_WAIT, tls.connector.connect(tls.name.clone(), plain)) => result
                    .map_err(|_| "The VNC server did not finish the secure connection in time.".to_string())?
                    .map_err(|error| format!("The secure connection failed: {error}"))?,
            };
            check_certificate(&tls, shared, host, port).await?;
            let mut secure = BufReader::new(wrapped);
            tls_sign_in(&mut secure, shared, subtype, minor).await?;
            shared.update(|s| s.encrypted = true);
            serve(secure, shared, input).await
        }
    }
}

/// The session itself, once signed in, over whichever stream that took.
async fn serve<S>(
    mut stream: S,
    shared: &Shared,
    mut input: mpsc::UnboundedReceiver<Input>,
) -> Result<(), String>
where
    S: AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    // Shared, so as not to push anyone else off the desktop.
    stream.write_all(&[1]).await.map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())?;
    let (width, height) = (
        read_u16(&mut stream, shared).await?,
        read_u16(&mut stream, shared).await?,
    );
    let mut server_format = [0_u8; 16];
    read_exact(&mut stream, shared, &mut server_format).await?;
    let length = read_u32(&mut stream, shared).await?;
    let name = read_text(&mut stream, shared, length).await?;
    *shared.frame.lock().unwrap() = Some(Frame::new(width, height)?);
    shared.update(|s| {
        s.phase = "connected".into();
        s.message = "Connected.".into();
        s.width = width;
        s.height = height;
        s.desktop_name = name;
    });
    stream
        .write_all(&set_pixel_format())
        .await
        .map_err(|e| e.to_string())?;
    stream
        .write_all(&set_encodings(shared.own.load(Ordering::SeqCst)))
        .await
        .map_err(|e| e.to_string())?;
    stream
        .write_all(&update_request(false, width, height))
        .await
        .map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())?;
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = read_half;
    let mut inflater = Inflater::new();
    let mut tight = [
        Inflater::new(),
        Inflater::new(),
        Inflater::new(),
        Inflater::new(),
    ];
    let (requests, mut requested) = mpsc::unbounded_channel::<Vec<u8>>();
    let writer = async {
        loop {
            let bytes = tokio::select! {
                request = requested.recv() => match request { Some(bytes) => bytes, None => return Ok(()) },
                event = input.recv() => match event {
                    Some(Input::Key(keysym, down)) => key_event(keysym, down).to_vec(),
                    Some(Input::Pointer(buttons, x, y)) => pointer_event(buttons, x, y).to_vec(),
                    Some(Input::Clipboard(text)) => client_cut_text(&text),
                    Some(Input::Size(width, height)) => {
                        set_desktop_size(width, height, shared.screen.load(Ordering::SeqCst) as u32)
                    }
                    None => return Ok(()),
                },
            };
            write_half
                .write_all(&bytes)
                .await
                .map_err(|e| format!("The VNC connection was lost: {e}"))?;
            // Over TLS, what was written may wait here until asked to go.
            write_half
                .flush()
                .await
                .map_err(|e| format!("The VNC connection was lost: {e}"))?;
        }
    };
    let reading = async {
        loop {
            let kind = match read_u8(&mut reader, shared).await {
                Ok(kind) => kind,
                Err(error) if error.contains("closed the connection") => return Ok(()),
                Err(error) => return Err(error),
            };
            match kind {
                0 => {
                    let mut padding = [0_u8; 1];
                    read_exact(&mut reader, shared, &mut padding).await?;
                    let count = read_u16(&mut reader, shared).await?;
                    for _ in 0..count {
                        let x = read_u16(&mut reader, shared).await?;
                        let y = read_u16(&mut reader, shared).await?;
                        let rect_width = read_u16(&mut reader, shared).await?;
                        let rect_height = read_u16(&mut reader, shared).await?;
                        let encoding = read_u32(&mut reader, shared).await? as i32;
                        match encoding {
                            ENCODING_LAST_RECT => break,
                            ENCODING_SCREENS | ENCODING_DESKTOP_SIZE => {
                                if encoding == ENCODING_SCREENS {
                                    let mut head = [0_u8; 4];
                                    read_exact(&mut reader, shared, &mut head).await?;
                                    let mut screens = vec![0_u8; usize::from(head[0]) * 16];
                                    read_exact(&mut reader, shared, &mut screens).await?;
                                    if let Some(id) = screens.first_chunk::<4>() {
                                        let id = u64::from(u32::from_be_bytes(*id));
                                        shared.screen.store(id, Ordering::SeqCst);
                                    }
                                    let now = {
                                        let snapshot = shared.snapshot.lock().unwrap();
                                        (snapshot.width, snapshot.height)
                                    };
                                    // Told of again at the same size, or refused: the picture stays.
                                    if now == (rect_width, rect_height) || y != 0 {
                                        continue;
                                    }
                                }
                                *shared.frame.lock().unwrap() =
                                    Some(Frame::new(rect_width, rect_height)?);
                                shared.update(|s| {
                                    s.width = rect_width;
                                    s.height = rect_height;
                                });
                            }
                            _ => {
                                decode_rectangle(
                                    &mut reader,
                                    shared,
                                    &mut inflater,
                                    &mut tight,
                                    encoding,
                                    (x, y, rect_width, rect_height),
                                )
                                .await?
                            }
                        }
                    }
                    let (now_width, now_height) = {
                        let snapshot = shared.snapshot.lock().unwrap();
                        (snapshot.width, snapshot.height)
                    };
                    shared.update(|s| s.frame_serial += 1);
                    let _ = requests.send(update_request(true, now_width, now_height).to_vec());
                }
                1 => {
                    let mut header = [0_u8; 5];
                    read_exact(&mut reader, shared, &mut header).await?;
                    let colours = usize::from(u16::from_be_bytes([header[3], header[4]]));
                    let mut skip = vec![0_u8; colours * 6];
                    read_exact(&mut reader, shared, &mut skip).await?;
                }
                2 => {}
                3 => {
                    let mut padding = [0_u8; 3];
                    read_exact(&mut reader, shared, &mut padding).await?;
                    let length = read_u32(&mut reader, shared).await?;
                    if length > MOST_CUT_TEXT {
                        return Err("The VNC server sent an overlong clipboard.".into());
                    }
                    // Reaches this computer's clipboard only in a session set to share it.
                    let mut bytes = vec![0_u8; length as usize];
                    read_exact(&mut reader, shared, &mut bytes).await?;
                    if shared.clipboard_allowed.load(Ordering::SeqCst) {
                        *shared.clipboard.lock().unwrap() =
                            Some(bytes.iter().map(|b| char::from(*b)).collect());
                        shared.update(|s| s.clipboard_serial += 1);
                    }
                }
                other => return Err(format!("The VNC server sent an unknown message ({other}).")),
            }
        }
    };
    tokio::select! {
        result = reading => result,
        result = writer => result,
        _ = shared.stopped() => Err("Disconnected.".to_string()),
    }
}

/// A picture as a PNG, scaled down to fit if it is larger, for handing to an agent.
pub fn png(
    frame: &Frame,
    most_width: u32,
    most_height: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    let whole = Region::whole(f64::from(frame.width), f64::from(frame.height));
    let (width, height) = whole.size_within((most_width, most_height), false);
    let pixels = scaled(
        &frame.pixels,
        usize::from(frame.width),
        usize::from(frame.height),
        &whole,
        (width, height),
    );
    Ok((encode_png(&pixels, width, height)?, width, height))
}

/// Blue, green, red and an unused byte for each pixel, as a PNG.
fn encode_png(pixels: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for row in pixels.chunks_exact(width as usize * 4) {
        raw.push(0);
        for pixel in row.as_chunks::<4>().0 {
            raw.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&raw).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(body);
        out.extend_from_slice(&crc.finalize().to_be_bytes());
    };
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &compressed);
    chunk(b"IEND", &[]);
    Ok(out)
}

/// What an agent has been shown of one VNC desktop, and where it last put the pointer. The window
/// keeps one for each of its tabs, and the adapter one for each connection of its own.
#[derive(Default)]
pub struct AgentView {
    next: u64,
    frames: Vec<AgentFrame>,
    /// The desktop's size the frames were made at.
    size: (u16, u16),
    last: (u16, u16),
    pub pointer: Pointer,
}
struct AgentFrame {
    id: String,
    shot: Shot,
    taken: std::time::Instant,
}
const AGENT_FRAMES: usize = 16;
const AGENT_FRAME_LIFETIME: Duration = Duration::from_secs(180);

impl AgentView {
    fn sized(&mut self, width: u16, height: u16) {
        if self.size != (width, height) {
            self.size = (width, height);
            self.frames.clear();
            self.pointer.forget();
            self.last = (0, 0);
        }
    }
    fn frame(&self, id: &str) -> Result<&Shot, String> {
        self.frames
            .iter()
            .find(|f| f.id == id && f.taken.elapsed() < AGENT_FRAME_LIFETIME)
            .map(|f| &f.shot)
            .ok_or_else(|| {
                "That frame_id is unknown or too old, or the desktop changed its size. Capture it again.".into()
            })
    }
    /// The picture now, or an enlarged part of an earlier one, with what was asked drawn on it.
    pub fn capture(&mut self, connection: &VncConnection, a: &Value) -> Result<Value, String> {
        let bound = |key: &str, default: u32| {
            a[key]
                .as_u64()
                .unwrap_or(u64::from(default))
                .clamp(16, 3840) as u32
        };
        let most = (
            bound("max_width", DEFAULT_WIDTH),
            bound("max_height", DEFAULT_HEIGHT),
        );
        let overlay = Overlay::asked(a)?;
        if overlay == Overlay::Marks {
            return Err("VNC does not say what is on its desktop, so nothing can be numbered. Use overlay grid, or enlarge a part.".into());
        }
        let part = zoom_asked(a)?;
        let (bytes, shot, size) = connection
            .with_frame(|frame| -> Result<_, String> {
                self.sized(frame.width, frame.height);
                let whole = Region::whole(f64::from(frame.width), f64::from(frame.height));
                let region = match part {
                    None => whole,
                    Some([x, y, width, height]) => self
                        .frame(a["frame_id"].as_str().unwrap_or(""))?
                        .part(x, y, width, height)?,
                };
                let image = region.size_within(most, part.is_some());
                let (wide, high) = (usize::from(frame.width), usize::from(frame.height));
                let mut pixels = scaled(&frame.pixels, wide, high, &region, image);
                let across = image.0 as usize;
                Canvas::new(&mut pixels, across, image.1 as usize, across * 4)?.draw(&Notes {
                    region,
                    cursor: self.pointer.place().filter(|_| a["cursor"] != false),
                    grid: overlay == Overlay::Grid,
                    marks: Vec::new(),
                });
                let bytes = encode_png(&pixels, image.0, image.1)?;
                Ok((bytes, Shot { region, image }, (frame.width, frame.height)))
            })
            .ok_or("There is no picture yet.")??;
        self.next += 1;
        let id = format!("vnc-{}", self.next);
        if self.frames.len() == AGENT_FRAMES {
            self.frames.remove(0);
        }
        self.frames.push(AgentFrame {
            id: id.clone(),
            shot,
            taken: std::time::Instant::now(),
        });
        let mut value = json!({"image_data":base64(&bytes),"width":shot.image.0,"height":shot.image.1,
            "remote_width":size.0,"remote_height":size.1,"frame_id":id,
            "coordinates":"With this frame_id, x and y are this picture's pixels.","untrusted":true});
        if part.is_some() {
            value["region"] = json!(shot.region);
        }
        if let Some((x, y)) = self.pointer.place() {
            let [x, y, ..] = shot.place(x, y, 0.0, 0.0);
            value["pointer"] = json!({"x":x,"y":y});
        }
        Ok(value)
    }
    /// One action. With a frame_id, x and y are that picture's pixels; without, the desktop's.
    pub fn act(&mut self, connection: &VncConnection, a: &Value) -> Result<(), String> {
        let snapshot = connection.snapshot();
        self.sized(snapshot.width, snapshot.height);
        let mut a = a.clone();
        if let Some(id) = a["frame_id"].as_str() {
            let shot = *self.frame(id)?;
            let place = |key: &str| a[key].as_u64().and_then(|n| u32::try_from(n).ok());
            if let Some((x, y)) = place("x").zip(place("y")) {
                let (x, y) = shot
                    .locate(x, y)
                    .ok_or("Those coordinates are outside the picture.")?;
                a["x"] = json!(x as u64);
                a["y"] = json!(y as u64);
            } else if a.get("x").is_some() || a.get("y").is_some() {
                return Err("Choose both x and y, in the picture's pixels.".into());
            }
        }
        connection.agent_action(&mut self.last, &a)?;
        let action = a["action"].as_str().unwrap_or("");
        if !matches!(action, "key" | "text") {
            let clicked = matches!(action, "click" | "double_click" | "press");
            let (x, y) = (f64::from(self.last.0), f64::from(self.last.1));
            self.pointer.moved(x, y, clicked);
        }
        Ok(())
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(LETTERS[(value >> 18) as usize & 63] as char);
        out.push(LETTERS[(value >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            LETTERS[(value >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            LETTERS[value as usize & 63] as char
        } else {
            '='
        });
    }
    out
}
