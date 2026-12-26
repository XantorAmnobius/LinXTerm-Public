//! Explicit, local, authenticated attachment to a GUI-owned SessionOwner actor.
//! Saved global policy or an explicit temporary grant starts the bridge. No remote sessions open here.
mod private_file;
mod profile;
pub use profile::Profile;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;
const MAX: usize = 4_194_304;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    version: u32,
    address: SocketAddr,
    token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    profile_id: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    token: String,
    operation: String,
    arguments: Value,
}
pub struct Pending {
    pub operation: String,
    pub arguments: Value,
    deadline: Instant,
    epoch: Arc<AtomicU64>,
    generation: u64,
    cancelled: Arc<AtomicBool>,
    response: mpsc::SyncSender<Value>,
    profile: Option<(PathBuf, String, u64)>,
}
impl Pending {
    pub fn execute(self, run: impl FnOnce(&str, &Value) -> Result<Value, String>) {
        if self.cancelled.load(Ordering::SeqCst)
            || self.epoch.load(Ordering::SeqCst) != self.generation
            || Instant::now() >= self.deadline
            || self
                .profile
                .as_ref()
                .is_some_and(|(directory, identity, revision)| {
                    !Profile::read(directory)
                        .is_ok_and(|p| p.enabled && p.id == *identity && p.revision == *revision)
                })
        {
            let _ = self
                .response
                .try_send(json!({"ok":false,"error":unreachable::EXPIRED}));
            return;
        }
        let result = match run(&self.operation, &self.arguments) {
            Ok(v) => json!({"ok":true,"value":v}),
            Err(e) => json!({"ok":false,"error":e}),
        };
        let _ = self.response.try_send(result);
    }
}
pub struct Bridge {
    path: PathBuf,
    epoch: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    requests: mpsc::Receiver<Pending>,
    _lease: std::fs::File,
}
impl Bridge {
    pub fn start(directory: &Path) -> Result<Self, String> {
        Self::start_mode(directory, false)
    }
    pub fn start_global(directory: &Path) -> Result<Self, String> {
        Self::start_mode(directory, true)
    }
    fn start_mode(directory: &Path, global: bool) -> Result<Self, String> {
        if !directory.is_absolute() || !directory.is_dir() {
            return Err(
                "Agent access needs an existing absolute application data directory.".into(),
            );
        }
        let profile = Profile::load(directory)?;
        if global && !profile.enabled {
            return Err("Global agent access is disabled.".into());
        }
        let lease = private_file::lock(&directory.join("agent.lock"))?;
        let mut listener = open_listener(reachable)?;
        let mut random = Zeroizing::new([0; 48]);
        getrandom::fill(random.as_mut()).map_err(|_| "Cannot generate an agent capability.")?;
        let token: String = random[..32].iter().map(|b| format!("{b:02x}")).collect();
        let path = directory.join("agent.endpoint");
        let endpoint = Endpoint {
            version: 1,
            address: listener
                .local_addr()
                .map_err(|_| "Cannot read bridge address.")?,
            token,
            profile_id: profile.id.clone(),
        };
        publish(&path, &endpoint)?;
        let policy = global.then(|| {
            (
                directory.to_path_buf(),
                profile.id.clone(),
                profile.revision,
            )
        });
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        let (tx, requests) = mpsc::sync_channel(16);
        let epoch = Arc::new(AtomicU64::new(0));
        let worker_epoch = epoch.clone();
        let expected = Zeroizing::new(endpoint.token.clone());
        let mut endpoint = endpoint;
        let descriptor_path = path.clone();
        let worker = match std::thread::Builder::new()
            .name("linxterm-agent-bridge".into())
            .spawn(move || {
                let mut checked = Instant::now();
                while !halt.load(Ordering::SeqCst) {
                    if checked.elapsed() >= CHECK_EVERY {
                        if let Some(moved) = move_if_unreachable(&mut endpoint, reachable) {
                            if publish(&descriptor_path, &endpoint).is_ok() {
                                trace("Moved to another port: the last one stopped answering.");
                                listener = moved;
                            }
                        }
                        checked = Instant::now();
                    }
                    let (mut stream, peer) = match listener.accept() {
                        Ok(v) => v,
                        Err(e) => {
                            std::thread::sleep(crate::reach::pause_after(
                                &e,
                                Duration::from_millis(10),
                            ));
                            continue;
                        }
                    };
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    // On Windows it inherits the listener's non-blocking mode, where a read timeout
                    // does nothing: a request not yet arrived would look like a failed one.
                    if stream.set_nonblocking(false).is_err() {
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
                    let bytes = match read_frame(&mut stream) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            trace(&format!("Incomplete request: {error}"));
                            continue;
                        }
                    };
                    let Ok(request) = serde_json::from_slice::<Request>(&bytes) else {
                        continue;
                    };
                    let supplied = Zeroizing::new(request.token);
                    if supplied.len() != expected.len()
                        || supplied
                            .bytes()
                            .zip(expected.bytes())
                            .fold(0, |v, (a, b)| v | (a ^ b))
                            != 0
                    {
                        continue;
                    }
                    let (reply, rx) = mpsc::sync_channel(1);
                    let cancelled = Arc::new(AtomicBool::new(false));
                    // The window answers between its other work; under heavy load that can take a
                    // few seconds (seen with a page drawing in a browser tab).
                    let deadline = Instant::now() + ANSWER_WITHIN;
                    let pending = Pending {
                        epoch: worker_epoch.clone(),
                        generation: worker_epoch.load(Ordering::SeqCst),
                        operation: request.operation,
                        arguments: request.arguments,
                        deadline,
                        cancelled: cancelled.clone(),
                        response: reply,
                        profile: policy.clone(),
                    };
                    if tx.try_send(pending).is_err() {
                        let _ = write_frame(
                            &mut stream,
                            &json!({"ok":false,"error":unreachable::QUEUE}),
                        );
                        continue;
                    }
                    let _ = stream.set_nonblocking(true);
                    while !halt.load(Ordering::SeqCst) && Instant::now() < deadline {
                        let mut probe = [0];
                        match stream.peek(&mut probe) {
                            Ok(_) => {
                                trace("Client closed or sent an invalid second frame.");
                                break;
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                            Err(_) => break,
                        }
                        match rx.recv_timeout(Duration::from_millis(20)) {
                            Ok(result) => {
                                let _ = stream.set_nonblocking(false);
                                if let Err(error) = write_frame(&mut stream, &result) {
                                    trace(&format!("Response ended: {error}"));
                                }
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(_) => break,
                        }
                    }
                    if Instant::now() >= deadline {
                        trace("Undispatched request expired.");
                    }
                    cancelled.store(true, Ordering::SeqCst);
                }
            }) {
            Ok(worker) => worker,
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                return Err("Cannot start the local agent bridge.".into());
            }
        };
        Ok(Self {
            path,
            epoch,
            stop,
            worker: Some(worker),
            requests,
            _lease: lease,
        })
    }
    pub fn invalidate_pending(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn next_request(&self) -> Option<Pending> {
        self.requests.try_recv().ok()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}
/// Why the window cannot be reached, in words that keep an agent from taking the adapter for
/// broken: what is wrong, who can put it right, and that the same call works again afterwards.
pub mod unreachable {
    use super::Profile;
    use std::path::Path;

    pub const GONE: &str = "The LinXTerm window is no longer running, or cannot be reached. This MCP connection itself is working and needs no restart: ask the person to open LinXTerm, or to close and open it again if it is open, then call again.";
    pub const CLOSED: &str = "The LinXTerm window is closed. This MCP connection itself is working and needs no restart: ask the person to open LinXTerm, then call again.";
    pub const OFF: &str = "The LinXTerm window is closed or its agent access is off. This MCP connection itself is working and needs no restart: ask the person to open LinXTerm and turn on agent access there, then call again.";
    pub const BUSY: &str = "The LinXTerm window is open but did not answer in time. This MCP connection itself is working and needs no restart. The request may or may not have been carried out: look at the result before repeating it.";
    pub const ENDED: &str = "The LinXTerm window closed this request without an answer, as when it is closing or its agent access has just changed. This MCP connection itself is working and needs no restart: call get_capabilities, then look at the result before repeating the request.";
    pub const QUEUE: &str = "The LinXTerm window has too many agent requests waiting, so this one was not carried out. This MCP connection itself is working: try again in a few seconds.";
    pub const LOCKED: &str = "LinXTerm is locked, so it answers no agent. This MCP connection itself is working and needs no restart: ask the person to sign in to LinXTerm, then call again.";
    pub const EXPIRED: &str = "The request was not carried out: it waited too long, or agent access or the connection changed meanwhile. This MCP connection itself is working: list the sessions again, then repeat it if it is still wanted.";

    /// The window writes its endpoint when it opens and removes it when it closes.
    pub(super) fn without_endpoint(path: &Path) -> &'static str {
        let on = path
            .parent()
            .and_then(|directory| Profile::read(directory).ok())
            .is_some_and(|profile| profile.enabled);
        if on {
            CLOSED
        } else {
            OFF
        }
    }
}
/// How often the window checks that its own port still answers.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Whether a connection to a port of this computer gets through. A fault in Windows' networking has
/// been seen to leave some local ports dead until a restart, at either end of a connection; each try
/// comes from another port, so one unlucky try does not condemn the address.
fn reachable(address: &SocketAddr) -> bool {
    (0..3).any(|_| TcpStream::connect_timeout(address, Duration::from_millis(250)).is_ok())
}
/// A local port that answers. If none of several does, the last is kept: the adapter may still get in.
fn open_listener(reaches: impl Fn(&SocketAddr) -> bool) -> Result<TcpListener, String> {
    // Held until one is chosen, so that the system does not offer the same port again.
    let mut passed = Vec::new();
    loop {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|_| "Cannot open the local agent bridge.")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "Cannot configure the local agent bridge.")?;
        let address = listener
            .local_addr()
            .map_err(|_| "Cannot read bridge address.")?;
        if passed.len() >= 5 || reaches(&address) {
            return Ok(listener);
        }
        passed.push(listener);
    }
}
/// A listener on another port, with `endpoint` naming it, when the present one no longer answers and
/// the new one does.
fn move_if_unreachable(
    endpoint: &mut Endpoint,
    reaches: impl Fn(&SocketAddr) -> bool,
) -> Option<TcpListener> {
    if reaches(&endpoint.address) {
        return None;
    }
    let listener = open_listener(&reaches).ok()?;
    let address = listener.local_addr().ok()?;
    if !reaches(&address) {
        return None;
    }
    endpoint.address = address;
    Some(listener)
}
fn publish(path: &Path, endpoint: &Endpoint) -> Result<(), String> {
    let descriptor =
        Zeroizing::new(serde_json::to_vec(endpoint).map_err(|_| "Cannot describe the bridge.")?);
    private_file::replace(path, &descriptor)
}
/// How long the window has to answer an agent's request.
const ANSWER_WITHIN: Duration = Duration::from_secs(8);

/// Connects to the window, trying again from other ports: nothing has been sent yet, so this repeats
/// no request. The endpoint is read each time, since the window may have moved to another port.
fn connect(path: &Path) -> Result<(TcpStream, Endpoint), String> {
    let mut attempt = 0;
    loop {
        let endpoint = endpoint(path)?;
        let patience = Duration::from_millis(if attempt == 0 { 1000 } else { 400 });
        if let Ok(stream) = TcpStream::connect_timeout(&endpoint.address, patience) {
            return Ok((stream, endpoint));
        }
        attempt += 1;
        if attempt == 4 {
            return Err(unreachable::GONE.into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn endpoint(path: &Path) -> Result<Endpoint, String> {
    if path.is_absolute() && !path.exists() {
        return Err(unreachable::without_endpoint(path).into());
    }
    let bytes = Zeroizing::new(private_file::read(path)?);
    let endpoint: Endpoint =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid GUI attachment file.")?;
    if endpoint.version != 1
        || endpoint.address.ip() != std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
        || endpoint.token.len() != 64
        || !endpoint.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid local GUI capability.".into());
    }
    Ok(endpoint)
}

pub fn call(path: &Path, operation: &str, arguments: Value) -> Result<Value, String> {
    let (mut stream, endpoint) = connect(path)?;
    let _ = stream.set_nodelay(true);
    stream
        .set_read_timeout(Some(ANSWER_WITHIN + Duration::from_secs(1)))
        .map_err(|_| "Cannot configure GUI attachment.")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .map_err(|_| "Cannot configure GUI attachment.")?;
    let token = Zeroizing::new(endpoint.token);
    write_frame(
        &mut stream,
        &json!({"token":token.as_str(),"operation":operation,"arguments":arguments}),
    )?;
    let bytes = read_frame(&mut stream)?;
    let response: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid GUI response.")?;
    if response["ok"] == true {
        Ok(response["value"].clone())
    } else {
        Err(response["error"]
            .as_str()
            .unwrap_or("GUI operation refused.")
            .into())
    }
}
fn read_frame(stream: &mut TcpStream) -> Result<Zeroizing<Vec<u8>>, String> {
    let deadline = Instant::now()
        + stream
            .read_timeout()
            .ok()
            .flatten()
            .unwrap_or(ANSWER_WITHIN + Duration::from_secs(1));
    let mut size = [0; 4];
    read_until(stream, &mut size, deadline)?;
    let size = u32::from_be_bytes(size) as usize;
    if size == 0 || size > MAX {
        return Err("GUI message exceeds its limit.".into());
    }
    let mut bytes = Zeroizing::new(vec![0; size]);
    read_until(stream, &mut bytes, deadline)?;
    Ok(bytes)
}
fn read_until(
    stream: &mut TcpStream,
    mut bytes: &mut [u8],
    deadline: Instant,
) -> Result<(), String> {
    while !bytes.is_empty() {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(unreachable::BUSY)?;
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|_| "Cannot configure GUI attachment.")?;
        let count = stream.read(bytes).map_err(|error| match error.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => unreachable::BUSY,
            _ => unreachable::ENDED,
        })?;
        if count == 0 {
            return Err(unreachable::ENDED.into());
        }
        bytes = &mut bytes[count..];
    }
    Ok(())
}
fn write_frame(stream: &mut TcpStream, value: &Value) -> Result<(), String> {
    let bytes =
        Zeroizing::new(serde_json::to_vec(value).map_err(|_| "Cannot encode GUI message.")?);
    if bytes.len() > MAX {
        return Err("GUI message exceeds its limit.".into());
    }
    let deadline = Instant::now()
        + stream
            .write_timeout()
            .ok()
            .flatten()
            .unwrap_or(Duration::from_secs(1));
    // Keep small length/body writes together to avoid delayed ACK/Nagle stalls.
    let mut frame = Zeroizing::new(Vec::with_capacity(bytes.len() + 4));
    frame.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    frame.extend_from_slice(&bytes);
    {
        let mut part = frame.as_slice();
        while !part.is_empty() {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or(unreachable::ENDED)?;
            stream
                .set_write_timeout(Some(remaining))
                .map_err(|_| "Cannot configure GUI attachment.")?;
            let count = stream.write(part).map_err(|_| unreachable::ENDED)?;
            if count == 0 {
                return Err(unreachable::ENDED.into());
            }
            part = &part[count..];
        }
    }
    Ok(())
}

fn trace(message: &str) {
    if std::env::var_os("LINXTERM_AGENT_TRACE").is_some() {
        eprintln!("Local agent bridge: {message}");
    }
}
