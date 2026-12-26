//! Per-connection OpenSSH askpass broker. Secrets never enter terminal input or metadata.
use crate::{Session, Settings};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};
use zeroize::Zeroizing;
mod kwallet;
mod rdp;
pub mod vault;
pub use rdp::RdpVault;
pub type Secret = Zeroizing<String>;

#[derive(Default)]
pub struct Cache(Mutex<BTreeMap<String, Zeroizing<String>>>);
impl Cache {
    pub fn get(&self, key: &str) -> Option<Zeroizing<String>> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: String, value: String) {
        self.0.lock().unwrap().insert(key, Zeroizing::new(value));
    }
    /// A cache holding only the secrets given, for a connection that signs in by itself.
    pub fn holding(secrets: impl IntoIterator<Item = (String, Secret)>) -> Self {
        Self(Mutex::new(secrets.into_iter().collect()))
    }
}
pub fn password_key(host: &str, port: u16, user: &str) -> String {
    format!("ssh:{user}@{}:{port}", host.to_lowercase())
}
pub fn rdp_password_key(host: &str, port: u16, user: &str, domain: &str) -> String {
    let account = if user.contains('\\') || domain.is_empty() {
        user.to_owned()
    } else {
        format!("{domain}\\{user}")
    };
    format!(
        "rdp:{}@{}:{port}",
        account.to_lowercase(),
        host.trim_matches(['[', ']']).to_lowercase()
    )
}
pub fn key_key(path: &str) -> String {
    format!("key:{path}")
}
/// Whether this build's store keeps a password after LinXTerm closes. On a system it has no store for,
/// `keyring` keeps them in memory alone, and a password saved there would be lost without a word.
fn store_lasts() -> bool {
    use keyring::credential::CredentialPersistence::{EntryOnly, ProcessOnly};
    !matches!(
        keyring::default::default_credential_builder().persistence(),
        EntryOnly | ProcessOnly
    )
}
fn vault(key: &str) -> Result<keyring::Entry, String> {
    if !store_lasts() {
        return Err("This system has no password store that LinXTerm can use.".into());
    }
    keyring::Entry::new("LinXTerm", key).map_err(|e| e.to_string())
}
static VAULT_LOCK: Mutex<()> = Mutex::new(());
static NEXT_PROMPT: AtomicU64 = AtomicU64::new(1);
/// Whether the Secret Service failed in the way that means nothing provides it.
#[cfg(target_os = "linux")]
fn no_secret_service(error: &keyring::Error) -> bool {
    matches!(
        error,
        keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_)
    )
}
#[cfg(not(target_os = "linux"))]
fn no_secret_service(_: &keyring::Error) -> bool {
    false
}
fn read_saved(key: &str) -> Result<Option<Zeroizing<String>>, String> {
    read_saved_when(key, &AtomicBool::new(false))
}
/// As `read_saved`, saying when this lookup's turn came: lookups go one at a time, and a tab opened
/// with many others waits for theirs first.
fn read_saved_when(key: &str, started: &AtomicBool) -> Result<Option<Zeroizing<String>>, String> {
    let _lock = VAULT_LOCK.lock().unwrap();
    started.store(true, Ordering::SeqCst);
    match vault(key)?.get_password() {
        Ok(value) => Ok(Some(Zeroizing::new(value))),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) if no_secret_service(&e) && kwallet::available() => kwallet::read(key),
        Err(e) => Err(e.to_string()),
    }
}
fn save_saved(key: &str, value: &str) -> Result<(), String> {
    let _lock = VAULT_LOCK.lock().unwrap();
    match vault(key)?.set_password(value) {
        Ok(()) => Ok(()),
        Err(e) if no_secret_service(&e) && kwallet::available() => kwallet::write(key, value),
        Err(e) => Err(e.to_string()),
    }
}
/// A secret kept in the system vault under `key`, for connections that sign in by themselves.
pub fn saved_secret(key: &str) -> Result<Option<Zeroizing<String>>, String> {
    read_saved(key)
}
pub fn save_secret(key: &str, value: &str) -> Result<(), String> {
    save_saved(key, value)
}
pub fn forget(key: &str) -> Result<(), String> {
    let _lock = VAULT_LOCK.lock().unwrap();
    match vault(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        // kwallet-query cannot delete, so an empty value stands for none.
        Err(e) if no_secret_service(&e) && kwallet::available() => kwallet::write(key, ""),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Clone, Serialize)]
pub struct Prompt {
    pub id: u64,
    pub text: String,
    pub kind: String,
    pub target: String,
    pub policy: String,
}
struct Pending {
    prompt: Prompt,
    response: mpsc::SyncSender<Option<String>>,
    key: Option<String>,
}
#[derive(Default)]
struct State {
    pending: Option<Pending>,
    remember: BTreeMap<String, bool>,
    used: BTreeMap<String, u8>,
    /// Keys whose saved or cached secret was given once: only then is the next
    /// prompt for them the person's, as the saved one was refused. A lookup that found nothing, or
    /// did not finish in time, leaves the key untried, so a later prompt looks again.
    tried_saved: std::collections::BTreeSet<String>,
    authenticated: bool,
    persisted: bool,
    notice: String,
}
pub struct Broker {
    pub address: String,
    pub token: String,
    pub cache: Arc<Cache>,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    isolated: bool,
}
#[derive(Serialize)]
pub struct Status {
    pub challenge: Option<Prompt>,
    pub authenticated: bool,
    pub notice: String,
    pub credential_rejected: bool,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(default)]
    event: String,
    token: String,
    prompt: String,
}
#[derive(Deserialize, Serialize)]
struct Reply {
    response: Option<String>,
}
fn read_frame<T: serde::de::DeserializeOwned>(stream: &mut TcpStream) -> Result<T, String> {
    let mut n = [0; 4];
    stream.read_exact(&mut n).map_err(|e| e.to_string())?;
    let n = u32::from_be_bytes(n) as usize;
    if n > 65536 {
        return Err("Sign-in message exceeds its limit.".into());
    }
    let mut bytes = Zeroizing::new(vec![0; n]);
    stream.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
fn write_frame<T: Serialize>(stream: &mut TcpStream, value: &T) -> Result<(), String> {
    let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|e| e.to_string())?);
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .and_then(|_| stream.write_all(&bytes))
        .map_err(|e| e.to_string())
}
fn classify(prompt: &str, session: &Session) -> (String, Option<String>) {
    let Settings::Ssh {
        username,
        identity_file,
        options,
    } = &session.settings
    else {
        return ("question".into(), None);
    };
    let user = if username.is_empty() {
        std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
    } else {
        username.clone()
    };
    let host = session.host.trim_matches(['[', ']']);
    if !options.jump_host.is_empty() {
        if let Ok((jump_user, jump_host, jump_port)) =
            crate::sftp::jump_endpoint(&options.jump_host, &user)
        {
            if jump_user == user && jump_host == host && jump_port != session.port {
                return ("question".into(), None);
            }
        }
    }

    if prompt.trim() == format!("({user}@{host}) Password:") {
        return (
            "keyboard_password".into(),
            Some(password_key(host, session.port, &user)),
        );
    }
    if prompt.trim() == format!("{user}@{host}'s password:") {
        return (
            "password".into(),
            Some(password_key(host, session.port, &user)),
        );
    }
    if !options.jump_host.is_empty() {
        if let Ok((u, h, p)) = crate::sftp::jump_endpoint(&options.jump_host, &user) {
            if prompt.trim() == format!("({u}@{h}) Password:") {
                return ("keyboard_password".into(), Some(password_key(&h, p, &u)));
            }
            if prompt.trim() == format!("{u}@{h}'s password:") {
                return ("password".into(), Some(password_key(&h, p, &u)));
            }
        }
    }
    if let Some(path) = identity_file {
        // OpenSSH may quote the explicit identity path with single or double quotes.
        if prompt.starts_with("Enter passphrase for key ") && prompt.contains(path) {
            return ("passphrase".into(), Some(key_key(path)));
        }
    }
    if prompt.contains("continue connecting") {
        return ("host_key".into(), None);
    }
    ("question".into(), None)
}
impl Broker {
    pub fn new(
        session: Session,
        _directory: &Path,
        policy: &str,
        isolated: bool,
    ) -> Result<Self, String> {
        Self::with_cache(
            session,
            _directory,
            policy,
            isolated,
            Arc::new(Cache::default()),
        )
    }
    pub fn with_cache(
        session: Session,
        _directory: &Path,
        policy: &str,
        isolated: bool,
        cache: Arc<Cache>,
    ) -> Result<Self, String> {
        if !["ask", "always", "never"].contains(&policy) {
            return Err("Invalid password policy.".into());
        }
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let address = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|e| e.to_string())?;
        let token = random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (owner, halt, secrets, expected, mode) = (
            state.clone(),
            stop.clone(),
            cache.clone(),
            token.clone(),
            policy.to_owned(),
        );
        let worker = std::thread::spawn(move || {
            while !halt.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, peer)) => {
                        if !peer.ip().is_loopback() {
                            continue;
                        }
                        // On Windows it inherits the listener's non-blocking mode, where a read
                        // timeout does nothing: a message not yet arrived would look like a
                        // failed one, and OpenSSH would send a blank password.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let Ok(request) = read_frame::<Request>(&mut stream) else {
                            continue;
                        };
                        let valid = request.token.len() == expected.len()
                            && request
                                .token
                                .bytes()
                                .zip(expected.bytes())
                                .fold(0, |acc, (a, b)| acc | (a ^ b))
                                == 0;
                        if !valid || request.prompt.len() > 8192 {
                            continue;
                        }
                        if request.event == "authenticated" {
                            owner.lock().unwrap().authenticated = true;
                            let _ = write_frame(
                                &mut stream,
                                &Reply {
                                    response: Some(String::new()),
                                },
                            );
                            continue;
                        }
                        if !request.event.is_empty() {
                            continue;
                        }
                        let (kind, key) = classify(&request.prompt, &session);
                        let mut automatic = None;
                        if let Some(key) = &key {
                            let untried = {
                                let mut s = owner.lock().unwrap();
                                let n = s.used.entry(key.clone()).or_default();
                                *n = n.saturating_add(1);
                                !s.tried_saved.contains(key)
                            };
                            if untried && matches!(kind.as_str(), "password" | "passphrase") {
                                automatic = secrets.get(key).map(|s| s.to_string());
                            }
                            if automatic.is_none()
                                && untried
                                && kind == "password"
                                && mode != "never"
                                && !isolated
                            {
                                let (tx, rx) = mpsc::sync_channel(1);
                                let lookup = key.clone();
                                let started = Arc::new(AtomicBool::new(false));
                                let turn = started.clone();
                                // A lookup that ends after this prompt gave up still fills the cache,
                                // for the next prompt of this connection.
                                let late = secrets.clone();
                                std::thread::spawn(move || {
                                    let found = read_saved_when(&lookup, &turn);
                                    if let Ok(Some(value)) = &found {
                                        late.set(lookup.clone(), value.to_string());
                                    }
                                    let _ = tx.send(found);
                                });
                                // Waiting for other tabs' lookups is not the vault failing: the ten
                                // seconds start with this lookup's own turn, within two minutes.
                                let asked = std::time::Instant::now();
                                let mut own_turn: Option<std::time::Instant> = None;
                                let outcome = loop {
                                    if own_turn.is_none() && started.load(Ordering::SeqCst) {
                                        own_turn = Some(std::time::Instant::now());
                                    }
                                    let late_now = own_turn.map_or(
                                        asked.elapsed() >= Duration::from_secs(120),
                                        |at| at.elapsed() >= Duration::from_secs(10),
                                    );
                                    if halt.load(Ordering::SeqCst) || late_now {
                                        break Err("The system vault did not respond. Sign in for this connection only.".into());
                                    }
                                    match rx.recv_timeout(Duration::from_millis(50)) {
                                        Ok(v) => break v,
                                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                                            break Err("Password lookup ended.".into())
                                        }
                                        Err(_) => (),
                                    }
                                };
                                match outcome {
                                    Ok(Some(value)) => {
                                        secrets.set(key.clone(), value.to_string());
                                        automatic = Some(value.to_string());
                                    }
                                    Ok(None) => (),
                                    Err(error) => {
                                        owner.lock().unwrap().notice = format!(
                                            "Saved-password storage is unavailable: {error}"
                                        )
                                    }
                                }
                            }
                        }
                        if let (Some(key), Some(_)) = (&key, &automatic) {
                            owner.lock().unwrap().tried_saved.insert(key.clone());
                        }
                        let answer = if automatic.is_some() {
                            automatic
                        } else {
                            let (tx, rx) = mpsc::sync_channel(1);
                            {
                                let mut s = owner.lock().unwrap();
                                let id = NEXT_PROMPT.fetch_add(1, Ordering::SeqCst);
                                s.pending = Some(Pending {
                                    prompt: Prompt {
                                        id,
                                        text: request.prompt,
                                        kind: kind.clone(),
                                        target: format!("{}:{}", session.host, session.port),
                                        policy: mode.clone(),
                                    },
                                    response: tx,
                                    key: key.clone(),
                                });
                            }
                            let deadline = std::time::Instant::now() + Duration::from_secs(180);
                            let result = loop {
                                if halt.load(Ordering::SeqCst)
                                    || std::time::Instant::now() >= deadline
                                {
                                    break None;
                                }
                                match rx.recv_timeout(Duration::from_millis(50)) {
                                    Ok(v) => break v,
                                    Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                                    Err(_) => (),
                                }
                            };
                            owner.lock().unwrap().pending = None;
                            result
                        };
                        if let (Some(key), Some(answer)) = (key, &answer) {
                            if kind == "password"
                                || kind == "passphrase"
                                || kind == "keyboard_password"
                            {
                                // The person's own answer: a later prompt is theirs again.
                                owner.lock().unwrap().tried_saved.insert(key.clone());
                                secrets.set(key, answer.clone());
                            }
                        }
                        let mut reply = Reply { response: answer };
                        let _ = write_frame(&mut stream, &reply);
                        if let Some(secret) = reply.response.take() {
                            drop(Zeroizing::new(secret));
                        }
                    }
                    Err(error) => std::thread::sleep(crate::reach::pause_after(
                        &error,
                        Duration::from_millis(20),
                    )),
                }
            }
        });
        Ok(Self {
            address,
            token,
            cache,
            state,
            stop,
            worker: Some(worker),
            isolated,
        })
    }
    pub fn respond(&self, id: u64, value: String, remember: bool) -> Result<(), String> {
        if value.len() > 8192 || value.contains(['\r', '\n', '\0']) {
            return Err("Sign-in response is too long or contains a line break.".into());
        }
        let mut state = self.state.lock().unwrap();
        let pending = state.pending.take().ok_or("Sign-in request ended.")?;
        if pending.prompt.id != id {
            state.pending = Some(pending);
            return Err("Stale sign-in response.".into());
        }
        if pending.prompt.kind == "password" {
            if let Some(key) = pending.key {
                state.remember.insert(
                    key,
                    pending.prompt.policy == "always"
                        || (pending.prompt.policy == "ask" && remember),
                );
            }
        }
        pending
            .response
            .send(Some(value))
            .map_err(|_| "Sign-in ended.".into())
    }
    pub fn reject(&self, id: u64) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        let p = s.pending.take().ok_or("Sign-in ended.")?;
        if p.prompt.id != id {
            s.pending = Some(p);
            return Err("Stale sign-in request.".into());
        }
        p.response.send(None).map_err(|_| "Sign-in ended.".into())
    }
    pub fn status(&self) -> Status {
        let authenticated = {
            let s = self.state.lock().unwrap();
            s.persisted
        };
        let ready = self.state.lock().unwrap().authenticated;
        if !authenticated && ready {
            let remember = {
                let mut s = self.state.lock().unwrap();
                s.persisted = true;
                std::mem::take(&mut s.remember)
            };
            // Credential-store IPC may prompt/unlock; keep it off the GUI thread.
            let secrets = self.cache.clone();
            let state = self.state.clone();
            let persist = !self.isolated;
            std::thread::spawn(move || {
                for (key, save) in remember {
                    if save && persist {
                        if let Some(value) = secrets.get(&key) {
                            if let Err(error) = save_saved(&key, &value) {
                                state.lock().unwrap().notice=format!("Password was used for this connection but could not be saved: {error}");
                            }
                        }
                    }
                }
            });
        }
        let s = self.state.lock().unwrap();
        Status {
            credential_rejected: !s.authenticated && s.used.values().any(|n| *n > 1),
            challenge: s.pending.as_ref().map(|p| p.prompt.clone()),
            authenticated: s.authenticated,
            notice: s.notice.clone(),
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
impl Drop for Broker {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The proxy helper's one question, asked through the same broker as OpenSSH's own.
pub fn ask_broker(prompt: &str) -> Result<Secret, String> {
    let address = std::env::var("LINXTERM_ASKPASS_ADDRESS").map_err(|_| {
        "This proxy needs a password, which can only be asked for in the LinXTerm window."
    })?;
    let address: std::net::SocketAddr = address
        .parse()
        .map_err(|_| "Invalid sign-in broker address.")?;
    if !address.ip().is_loopback() {
        return Err("Sign-in broker must be local.".into());
    }
    let token = std::env::var("LINXTERM_ASKPASS_TOKEN").map_err(|_| "Missing sign-in token.")?;
    let mut stream =
        TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(185)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    write_frame(
        &mut stream,
        &Request {
            token,
            prompt: prompt.to_owned(),
            event: String::new(),
        },
    )?;
    let reply: Reply = read_frame(&mut stream)?;
    Ok(Zeroizing::new(reply.response.ok_or("Sign-in cancelled.")?))
}

/// Invoked only by OpenSSH's child helper, not by normal MCP startup.
pub fn askpass() -> Result<(), String> {
    let address =
        std::env::var("LINXTERM_ASKPASS_ADDRESS").map_err(|_| "Missing sign-in broker.")?;
    let address: std::net::SocketAddr = address
        .parse()
        .map_err(|_| "Invalid sign-in broker address.")?;
    if !address.ip().is_loopback() {
        return Err("Sign-in broker must be local.".into());
    }
    let token = std::env::var("LINXTERM_ASKPASS_TOKEN").map_err(|_| "Missing sign-in token.")?;
    if token.len() != 64 {
        return Err("Invalid sign-in token.".into());
    }
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let notification = arguments == ["--ssh-connected", "--local-command-hook"];
    let prompt = if notification {
        String::new()
    } else {
        arguments.first().ok_or("Missing sign-in prompt.")?.clone()
    };
    if prompt.len() > 8192 {
        return Err("Sign-in prompt exceeds limit.".into());
    }
    let mut stream =
        TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(185)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    write_frame(
        &mut stream,
        &Request {
            token,
            prompt,
            event: if notification {
                "authenticated".into()
            } else {
                String::new()
            },
        },
    )?;
    let reply: Reply = read_frame(&mut stream)?;
    if notification {
        return Ok(());
    }
    let secret = Zeroizing::new(reply.response.ok_or("Sign-in cancelled.")?);
    if secret.contains(['\n', '\r', '\0']) {
        return Err("Invalid sign-in response.".into());
    }
    println!("{}", secret.as_str());
    Ok(())
}
