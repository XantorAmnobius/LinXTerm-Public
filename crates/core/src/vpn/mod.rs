//! VPN connections that only the sessions chosen go through. A VPN's profile is saved in
//! `vpn.json` beside the sessions: where it signs in and who as, never a password. Connecting signs
//! in, opens the tunnel and runs the VPN's own network stack in LinXTerm, reached through a SOCKS5
//! port and forwarded ports on 127.0.0.1, so this computer's routes and name servers stay as they
//! are. Built in: GlobalProtect, over its HTTPS tunnel, signed in to with a password or on the
//! company's own web page (SAML), which the window shows and reads the end of; and
//! Cisco AnyConnect and FortiGate SSL VPN over their TLS tunnels, and WireGuard over UDP, each
//! through the same stack and SOCKS port (`carry_tunnel`).
pub mod anyconnect;
pub mod fortinet;
pub mod globalprotect;
pub mod stack;
pub mod wireguard;
pub mod xml;

use globalprotect as gp;
use serde::{Deserialize, Serialize};
use stack::{Counters, Event, Listener, StackConfig, Target};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub const FORMAT: &str = "linxterm-vpn";
pub const FORMAT_VERSION: u32 = 1;
pub const MOST_PROFILES: usize = 64;
/// GlobalProtect, AnyConnect, Fortinet and WireGuard.
pub const KINDS: [&str; 4] = ["globalprotect", "anyconnect", "fortinet", "wireguard"];
pub const REPORTED_SYSTEMS: [&str; 4] = ["", "Windows", "Linux", "Mac"];
const MOST_LOG: usize = 200;
/// How long a question during sign-in waits for its answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(300);
/// How long a person has to finish signing in on a web page.
const SIGN_IN_WITHIN: Duration = Duration::from_secs(600);
/// The most of a web sign-in's last page the window sends.
const MOST_PAGE: usize = 1 << 20;
const TUNNEL_TRIES: u32 = 4;
const MOST_FORWARDS: usize = 64;
/// How long the tunnel may be quiet before an empty frame shows it is still there.
const KEEPALIVE: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
/// Packets sent with nothing coming back for this long: the VPN is said to carry nothing.
const UNANSWERED: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 20 });

/// Sends packets into the tunnel one frame per write, each flushed on its own: some
/// gateways stop passing any traffic once two frames arrive in one write.
async fn send_frames<W: tokio::io::AsyncWrite + Unpin>(
    writer: &mut W,
    packets: impl IntoIterator<Item = Vec<u8>>,
) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    for packet in packets {
        writer.write_all(&gp::frame(&packet)).await?;
        writer.flush().await?;
    }
    Ok(())
}

fn globalprotect() -> String {
    "globalprotect".into()
}

/// One VPN, as saved: no password, no cookie.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default = "globalprotect")]
    pub kind: String,
    /// The portal, or the gateway when `gateway_only`.
    pub address: String,
    #[serde(default)]
    pub gateway_only: bool,
    /// The gateway chosen from the portal's list; empty for its first.
    #[serde(default)]
    pub gateway: String,
    #[serde(default)]
    pub user: String,
    /// A certificate a person trusted by its fingerprint, though this computer does not.
    #[serde(default)]
    pub accepted_certificate: String,
    /// The system the VPN is told this computer runs; empty for its own.
    #[serde(default)]
    pub report_os: String,
    /// The SOCKS5 port on 127.0.0.1; 0 for any free one.
    #[serde(default)]
    pub socks_port: u16,
    /// AnyConnect's group, or Fortinet's realm; empty for the server's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// A WireGuard peer: its key, the addresses inside and what goes through it. The address above is
    /// its endpoint; this computer's private key is never here, but in the vault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireguard: Option<wireguard::Peer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profiles {
    #[serde(default)]
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

fn plain(text: &str, most: usize) -> bool {
    text.chars().count() <= most && !text.chars().any(char::is_control)
}

pub fn fingerprint_text(text: &str) -> bool {
    text.strip_prefix("SHA256:").is_some_and(|hex| {
        let parts: Vec<&str> = hex.split(':').collect();
        parts.len() == 32
            && parts
                .iter()
                .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
    })
}

impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("A VPN's id is made of lowercase letters, digits and dashes.".into());
        }
        if self.name.trim().is_empty() || !plain(&self.name, 80) {
            return Err("Give the VPN a name of up to 80 characters.".into());
        }
        if !KINDS.contains(&self.kind.as_str()) {
            return Err(format!(
                "LinXTerm does not connect to \"{}\" VPNs.",
                self.kind.chars().take(40).collect::<String>()
            ));
        }
        if !plain(&self.group, 128) {
            return Err("The group or realm is too long or has control characters.".into());
        }
        if self.kind == "wireguard" {
            wireguard::parse_endpoint(&self.address).map_err(|e| format!("The endpoint: {e}"))?;
            self.wireguard
                .as_ref()
                .ok_or("A WireGuard VPN needs its peer's key and this computer's address inside.")?
                .validate()?;
            return Ok(());
        }
        if self.wireguard.is_some() {
            return Err("Only a WireGuard VPN has a WireGuard peer.".into());
        }
        gp::Server::parse(&self.address).map_err(|e| format!("The address: {e}"))?;
        if !self.gateway.is_empty() {
            gp::Server::parse(&self.gateway).map_err(|e| format!("The gateway: {e}"))?;
        }
        if !plain(&self.user, 128) {
            return Err("The user name is too long or has control characters.".into());
        }
        if !self.accepted_certificate.is_empty() && !fingerprint_text(&self.accepted_certificate) {
            return Err("The trusted certificate is not a SHA256 fingerprint.".into());
        }
        if !REPORTED_SYSTEMS.contains(&self.report_os.as_str()) {
            return Err("Report this computer's own system, Windows, Linux or Mac.".into());
        }
        Ok(())
    }
}

impl Profiles {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != FORMAT_VERSION || !(self.format.is_empty() || self.format == FORMAT) {
            return Err("This VPN file is from another version of LinXTerm.".into());
        }
        if self.profiles.len() > MOST_PROFILES {
            return Err(format!("At most {MOST_PROFILES} VPNs are kept."));
        }
        for (i, p) in self.profiles.iter().enumerate() {
            p.validate()
                .map_err(|e| format!("{}: {e}", p.name.chars().take(80).collect::<String>()))?;
            if self.profiles[..i].iter().any(|o| o.id == p.id) {
                return Err("Two VPNs have the same id.".into());
            }
            if self.profiles[..i]
                .iter()
                .any(|o| o.name.trim().eq_ignore_ascii_case(p.name.trim()))
            {
                return Err(format!("Two VPNs are named {}.", p.name.trim()));
            }
        }
        Ok(())
    }
    /// The saved VPNs; none when the file is not there yet.
    pub fn load(path: &Path) -> Result<Profiles, String> {
        if !path.exists() {
            return Ok(Profiles {
                format: FORMAT.into(),
                version: FORMAT_VERSION,
                profiles: vec![],
            });
        }
        let text = crate::workspace::read_text(path, 1 << 20)?;
        let profiles: Profiles =
            serde_json::from_str(&text).map_err(|e| format!("The VPN file cannot be read: {e}"))?;
        profiles.validate()?;
        Ok(profiles)
    }
    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.format = FORMAT.into();
        self.version = FORMAT_VERSION;
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(path, &text)
    }
    /// Adds a VPN, or replaces the one with its id. A new one without an id is given one.
    pub fn put(&mut self, mut profile: Profile) -> Result<String, String> {
        profile.name = profile.name.trim().to_string();
        profile.address = profile.address.trim().to_string();
        profile.gateway = profile.gateway.trim().to_string();
        profile.user = profile.user.trim().to_string();
        if profile.id.is_empty() {
            let stem: String = profile
                .name
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .split('-')
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("-")
                .chars()
                .take(40)
                .collect();
            let stem = if stem.is_empty() {
                "vpn".to_string()
            } else {
                stem
            };
            let mut id = stem.clone();
            let mut n = 2;
            while self.profiles.iter().any(|p| p.id == id) {
                id = format!("{stem}-{n}");
                n += 1;
            }
            profile.id = id;
        }
        let mut next = self.clone();
        match next.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(old) => *old = profile.clone(),
            None => next.profiles.push(profile.clone()),
        }
        next.validate()?;
        *self = next;
        Ok(profile.id)
    }
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        self.profiles.len() != before
    }
    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    SigningIn,
    /// A question for a person, such as a one-time code.
    Waiting,
    Connecting,
    Connected,
    Reconnecting,
    Stopping,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Prompt {
    pub text: String,
    pub secret: bool,
    /// A web page to sign in on, in place of a typed answer.
    pub page: Option<Page>,
}

/// A portal's or gateway's web sign-in (SAML), for the window to show.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Page {
    /// `redirect`: open `url`. `post`: show `html`, a page that sends itself on, from `url`.
    pub method: String,
    pub url: String,
    pub html: String,
    /// The portal or gateway whose own page ends the sign-in.
    pub server: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gateway {
    pub address: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub at: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Forwarded {
    pub port: u16,
    pub target: String,
    pub target_port: u16,
}

/// A VPN connection's state, as the window shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    pub profile: String,
    pub phase: Phase,
    pub message: String,
    pub prompt: Option<Prompt>,
    /// The fingerprint of a certificate that was refused, for a person to check and trust.
    pub untrusted_certificate: String,
    pub user: String,
    pub portal: String,
    pub gateway: String,
    pub gateways: Vec<Gateway>,
    /// This computer's address in the VPN.
    pub address: String,
    pub dns: Vec<String>,
    pub dns_suffix: Vec<String>,
    pub routes: Vec<String>,
    pub socks_port: u16,
    pub forwards: Vec<Forwarded>,
    pub connected_since: u64,
    pub sent: u64,
    pub received: u64,
    pub open: usize,
    pub opened: u64,
    pub tunnel_opened: u32,
    pub log: VecDeque<Line>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

struct Inner {
    status: Mutex<Status>,
    counters: Arc<Counters>,
    stop: AtomicBool,
    answers: Mutex<Option<Sender<Zeroizing<String>>>>,
    /// The stack, while it runs: forwards are opened through it.
    events: Mutex<Option<Sender<Event>>>,
    ids: Arc<AtomicU64>,
    forwards: Mutex<Vec<(Forwarded, Listener)>>,
}

impl Inner {
    fn note(&self, text: impl Into<String>) {
        let mut status = self.status.lock().unwrap();
        if status.log.len() >= MOST_LOG {
            status.log.pop_front();
        }
        status.log.push_back(Line {
            at: now(),
            text: text.into(),
        });
    }
    fn set(&self, phase: Phase, message: impl Into<String>) {
        let message = message.into();
        {
            let mut status = self.status.lock().unwrap();
            status.phase = phase;
            status.message = message.clone();
            if phase != Phase::Waiting {
                status.prompt = None;
            }
        }
        if !message.is_empty() {
            self.note(message);
        }
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// A VPN connection in progress or made. Dropping it disconnects.
pub struct Vpn {
    inner: Arc<Inner>,
    worker: Option<JoinHandle<()>>,
}

/// Starts connecting `profile` as `user`, in the background: [`Vpn::status`] follows it.
pub fn connect(profile: &Profile, user: &str, password: Zeroizing<String>) -> Result<Vpn, String> {
    profile.validate()?;
    let user = if user.trim().is_empty() {
        profile.user.trim()
    } else {
        user.trim()
    };
    // No user name is needed for a web sign-in, which says who signed in.
    if !plain(user, 128) {
        return Err("The user name is too long or has control characters.".into());
    }
    let (answers, questions) = mpsc::channel();
    let inner = Arc::new(Inner {
        status: Mutex::new(Status {
            profile: profile.id.clone(),
            user: user.to_string(),
            ..Status::default()
        }),
        counters: Arc::new(Counters::default()),
        stop: AtomicBool::new(false),
        answers: Mutex::new(Some(answers)),
        events: Mutex::new(None),
        ids: Arc::new(AtomicU64::new(1)),
        forwards: Mutex::new(Vec::new()),
    });
    let (profile, user, running) = (profile.clone(), user.to_string(), inner.clone());
    let worker = std::thread::Builder::new()
        .name("vpn".into())
        .spawn(move || {
            let result = run(&profile, &user, password, &running, questions);
            running.answers.lock().unwrap().take();
            match result {
                Ok(()) => running.set(Phase::Stopped, "Disconnected."),
                Err(problem) => {
                    let server = gp::Server::parse(&profile.address).unwrap_or(gp::Server {
                        host: profile.address.clone(),
                        port: 443,
                    });
                    if let gp::Problem::Untrusted { fingerprint } = &problem {
                        running.status.lock().unwrap().untrusted_certificate = fingerprint.clone();
                    }
                    let text = problem.text(&server);
                    running.set(
                        if running.stopped() {
                            Phase::Stopped
                        } else {
                            Phase::Failed
                        },
                        text,
                    );
                }
            }
            running.forwards.lock().unwrap().clear();
            let mut status = running.status.lock().unwrap();
            status.socks_port = 0;
            status.forwards.clear();
        })
        .map_err(|e| e.to_string())?;
    Ok(Vpn {
        inner,
        worker: Some(worker),
    })
}

impl Vpn {
    pub fn status(&self) -> Status {
        let mut status = self.inner.status.lock().unwrap().clone();
        let c = &self.inner.counters;
        status.sent = c.sent.load(Ordering::Relaxed);
        status.received = c.received.load(Ordering::Relaxed);
        status.open = c.open.load(Ordering::Relaxed);
        status.opened = c.opened.load(Ordering::Relaxed);
        status
    }
    /// Answers the question the sign-in is waiting on.
    pub fn answer(&self, text: Zeroizing<String>) -> Result<(), String> {
        {
            let status = self.inner.status.lock().unwrap();
            if status.phase != Phase::Waiting {
                return Err("The VPN is not waiting for an answer.".into());
            }
            if status.prompt.as_ref().is_some_and(|p| p.page.is_some()) {
                return Err("Sign in on the web page.".into());
            }
        }
        self.send(text)
    }
    /// A page the web sign-in reached, with its address: the sign-in goes on once it is the
    /// portal's or gateway's own page saying it has finished.
    pub fn answer_page(&self, address: &str, page: &str) -> Result<(), String> {
        {
            let status = self.inner.status.lock().unwrap();
            if status.phase != Phase::Waiting
                || status.prompt.as_ref().is_none_or(|p| p.page.is_none())
            {
                return Err("The VPN is not waiting for a web sign-in.".into());
            }
        }
        if page.len() > MOST_PAGE || address.len() > 8192 {
            return Err("The page is too long.".into());
        }
        self.send(Zeroizing::new(
            serde_json::json!({"url": address, "html": page}).to_string(),
        ))
    }
    fn send(&self, text: Zeroizing<String>) -> Result<(), String> {
        let answers = self.inner.answers.lock().unwrap();
        answers
            .as_ref()
            .ok_or("The VPN is not waiting for an answer.")?
            .send(text)
            .map_err(|_| "The VPN is not waiting for an answer.".to_string())
    }
    /// Disconnects in the background; the status says when it has.
    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::Release);
        let mut status = self.inner.status.lock().unwrap();
        if !matches!(status.phase, Phase::Stopped | Phase::Failed) {
            status.phase = Phase::Stopping;
            status.message = "Disconnecting.".into();
        }
    }
    /// True once it has disconnected or failed.
    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(|w| w.is_finished())
    }
    /// Listens on 127.0.0.1:`port` (any free one when 0) and joins each connection to
    /// `target`:`to` in the VPN, for programs that cannot use SOCKS.
    pub fn forward(&self, port: u16, target: &str, to: u16) -> Result<u16, String> {
        let target = Target::parse(target)?;
        if to == 0 {
            return Err("Enter the port to reach in the VPN.".into());
        }
        let events = self
            .inner
            .events
            .lock()
            .unwrap()
            .clone()
            .ok_or("The VPN is not connected.")?;
        let mut forwards = self.inner.forwards.lock().unwrap();
        if forwards.len() >= MOST_FORWARDS {
            return Err(format!(
                "At most {MOST_FORWARDS} ports are forwarded through one VPN."
            ));
        }
        let listener = stack::forward(port, target.clone(), to, events, self.inner.ids.clone())?;
        let forwarded = Forwarded {
            port: listener.port,
            target: target.shown(),
            target_port: to,
        };
        self.inner.note(format!(
            "127.0.0.1:{} now goes to {}:{to} in the VPN.",
            listener.port,
            target.shown()
        ));
        forwards.push((forwarded, listener));
        let list: Vec<Forwarded> = forwards.iter().map(|(f, _)| f.clone()).collect();
        let port = list.last().map(|f| f.port).unwrap_or(0);
        self.inner.status.lock().unwrap().forwards = list;
        Ok(port)
    }
    /// Stops forwarding 127.0.0.1:`port`.
    pub fn unforward(&self, port: u16) -> bool {
        let mut forwards = self.inner.forwards.lock().unwrap();
        let before = forwards.len();
        forwards.retain(|(f, _)| f.port != port);
        let list: Vec<Forwarded> = forwards.iter().map(|(f, _)| f.clone()).collect();
        self.inner.status.lock().unwrap().forwards = list;
        forwards.len() != before
    }
}

impl Drop for Vpn {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            worker.join().ok();
        }
    }
}

/// Asks a person and waits for the answer, or for the connection to be stopped.
fn ask(
    inner: &Inner,
    questions: &Receiver<Zeroizing<String>>,
    text: &str,
    secret: bool,
) -> Result<Zeroizing<String>, gp::Problem> {
    {
        let mut status = inner.status.lock().unwrap();
        status.phase = Phase::Waiting;
        status.message = text.to_string();
        status.prompt = Some(Prompt {
            text: text.to_string(),
            secret,
            page: None,
        });
    }
    inner.note(format!("Waiting for an answer: {text}"));
    let until = std::time::Instant::now() + ANSWER_WITHIN;
    while std::time::Instant::now() < until {
        if inner.stopped() {
            return Err(gp::Problem::Other(
                "Stopped while waiting for an answer.".into(),
            ));
        }
        match questions.recv_timeout(Duration::from_millis(250)) {
            Ok(answer) => {
                inner.set(Phase::SigningIn, "Signing in with the answer.");
                return Ok(answer);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Err(gp::Problem::Other("No answer came in time.".into()))
}

/// Shows a portal's or gateway's web sign-in and waits for its own page saying it has finished.
fn ask_page(
    inner: &Inner,
    questions: &Receiver<Zeroizing<String>>,
    server: &gp::Server,
    start: &gp::SamlStart,
) -> Result<gp::SamlResult, gp::Problem> {
    let text = format!("Sign in to {} on its web page.", server.shown());
    let page = match start {
        gp::SamlStart::Redirect(url) => Page {
            method: "redirect".into(),
            url: url.clone(),
            html: String::new(),
            server: server.shown(),
        },
        gp::SamlStart::Post(html) => Page {
            method: "post".into(),
            // As from the portal; plain http on this computer alone, so its form may go on to a
            // plain http page there without a browser's warning.
            url: format!(
                "{}://{}/",
                if matches!(server.host.as_str(), "127.0.0.1" | "localhost") {
                    "http"
                } else {
                    "https"
                },
                server.shown()
            ),
            html: html.clone(),
            server: server.shown(),
        },
    };
    {
        let mut status = inner.status.lock().unwrap();
        status.phase = Phase::Waiting;
        status.message = text.clone();
        status.prompt = Some(Prompt {
            text: text.clone(),
            secret: false,
            page: Some(page),
        });
    }
    inner.note(format!(
        "Waiting for the web sign-in to {}.",
        server.shown()
    ));
    let until = std::time::Instant::now() + SIGN_IN_WITHIN;
    while std::time::Instant::now() < until {
        if inner.stopped() {
            return Err(gp::Problem::Other(
                "Stopped while waiting for the web sign-in.".into(),
            ));
        }
        let seen = match questions.recv_timeout(Duration::from_millis(250)) {
            Ok(seen) => seen,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let Ok(seen) = serde_json::from_str::<serde_json::Value>(&seen) else {
            continue;
        };
        let (address, html) = (
            seen["url"].as_str().unwrap_or(""),
            seen["html"].as_str().unwrap_or(""),
        );
        if !gp::saml_page_is_from(address, server) {
            if gp::read_saml_result(html).is_ok_and(|r| r.is_some()) {
                inner.note(format!(
                    "A page from elsewhere said the sign-in had finished; only {}'s own is believed.",
                    server.shown()
                ));
            }
            continue;
        }
        match gp::read_saml_result(html) {
            Ok(None) => continue,
            Ok(Some(result)) => {
                inner.set(
                    Phase::SigningIn,
                    format!("Signed in on the web page as {}.", result.user),
                );
                inner.status.lock().unwrap().user = result.user.clone();
                return Ok(result);
            }
            Err(problem) => return Err(gp::Problem::Other(problem)),
        }
    }
    Err(gp::Problem::Other(
        "The web sign-in did not finish in time.".into(),
    ))
}

fn refs<'a>(form: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    form.iter().map(|(n, v)| (*n, v.as_str())).collect()
}

#[derive(Default)]
struct Cookies {
    user: String,
    prelogon: String,
    /// From a web sign-in.
    prelogin: String,
}

/// Posts a sign-in, answering challenges such as a one-time code.
#[allow(clippy::too_many_arguments)]
fn sign_in(
    https: &gp::Https,
    server: &gp::Server,
    path: &str,
    client: &gp::Client,
    user: &str,
    password: &str,
    cookies: &Cookies,
    inner: &Inner,
    questions: &Receiver<Zeroizing<String>>,
) -> Result<String, gp::Problem> {
    let mut secret = Zeroizing::new(password.to_string());
    let mut input = String::new();
    for _ in 0..4 {
        if inner.stopped() {
            return Err(gp::Problem::Other("Stopped.".into()));
        }
        let mut form = gp::sign_in_form(
            client,
            &gp::SignIn {
                user,
                password: &secret,
                input: &input,
                user_cookie: &cookies.user,
                prelogon_cookie: &cookies.prelogon,
                prelogin_cookie: &cookies.prelogin,
                server,
            },
        );
        let posted = https.post(server, path, &refs(&form));
        for (_, value) in form.iter_mut() {
            zeroize::Zeroize::zeroize(value);
        }
        let (status, body) = posted?;
        if let Some((message, token)) = gp::read_challenge(&body) {
            secret = ask(inner, questions, &message, true)?;
            input = token;
            continue;
        }
        if status != 200 {
            return Err(gp::Problem::Other(gp::refusal(status, &body)));
        }
        return Ok(body);
    }
    Err(gp::Problem::Other(
        "The sign-in asked too many questions.".into(),
    ))
}

fn prelogin(
    https: &gp::Https,
    server: &gp::Server,
    path: &str,
    client: &gp::Client,
) -> Result<gp::Prelogin, gp::Problem> {
    let query = format!(
        "{path}?tmp=tmp&clientVer={}&clientos={}",
        gp::CLIENT_VERSION,
        gp::encode(&client.os)
    );
    let form = gp::prelogin_form(client);
    let (status, body) = https.post(server, &query, &refs(&form))?;
    if status != 200 {
        return Err(gp::Problem::Other(gp::refusal(status, &body)));
    }
    Ok(gp::read_prelogin(&body)?)
}

fn needs_user(user: &str) -> Result<(), gp::Problem> {
    if user.is_empty() {
        return Err(gp::Problem::Other(
            "Enter the user name to sign in with.".into(),
        ));
    }
    Ok(())
}

fn run(
    profile: &Profile,
    user: &str,
    password: Zeroizing<String>,
    inner: &Arc<Inner>,
    questions: Receiver<Zeroizing<String>>,
) -> Result<(), gp::Problem> {
    match profile.kind.as_str() {
        "anyconnect" => return anyconnect::run(profile, user, password, inner, &questions),
        "fortinet" => return fortinet::run(profile, user, password, inner, &questions),
        "wireguard" => return wireguard::run(profile, password, inner),
        _ => {}
    }
    let client = gp::Client::new(&profile.report_os);
    let https = gp::Https::new(&profile.accepted_certificate)?;
    let address = gp::Server::parse(&profile.address)?;
    let mut cookies = Cookies::default();
    let mut user = user.to_string();
    let mut password = password;
    let gateway = if profile.gateway_only {
        address.clone()
    } else {
        inner.set(
            Phase::SigningIn,
            format!("Asking the portal {} how to sign in.", address.shown()),
        );
        let asked = prelogin(&https, &address, "/global-protect/prelogin.esp", &client)?;
        if let Some(start) = &asked.saml {
            // The cookie the web sign-in gives stands in for the password.
            let saml = ask_page(inner, &questions, &address, start)?;
            user = saml.user;
            password = Zeroizing::new(String::new());
            cookies = Cookies {
                user: saml.user_cookie,
                prelogon: String::new(),
                prelogin: saml.prelogin_cookie,
            };
        } else {
            needs_user(&user)?;
        }
        inner.set(
            Phase::SigningIn,
            format!("Signing in to the portal {} as {user}.", address.shown()),
        );
        let body = sign_in(
            &https,
            &address,
            "/global-protect/getconfig.esp",
            &client,
            &user,
            &password,
            &cookies,
            inner,
            &questions,
        )?;
        let config = gp::read_portal_config(&body)?;
        cookies = Cookies {
            user: config.user_cookie.clone(),
            prelogon: config.prelogon_cookie.clone(),
            prelogin: String::new(),
        };
        {
            let mut status = inner.status.lock().unwrap();
            status.portal = address.shown();
            status.gateways = config
                .gateways
                .iter()
                .map(|g| Gateway {
                    address: g.address.clone(),
                    name: g.name.clone(),
                })
                .collect();
        }
        let chosen = if profile.gateway.is_empty() {
            config
                .gateways
                .first()
                .map(|g| g.address.clone())
                .ok_or("The portal offers no gateway.".to_string())?
        } else {
            profile.gateway.clone()
        };
        gp::Server::parse(&chosen).map_err(|e| format!("The portal's gateway: {e}"))?
    };
    if inner.stopped() {
        return Ok(());
    }
    inner.status.lock().unwrap().gateway = gateway.shown();
    inner.set(
        Phase::SigningIn,
        format!("Signing in to the gateway {}.", gateway.shown()),
    );
    // A gateway's own prelogin says whether it needs a web page instead; a gateway that does not
    // answer it is signed in to all the same.
    let gateway_saml = match prelogin(&https, &gateway, "/ssl-vpn/prelogin.esp", &client) {
        Err(gp::Problem::Untrusted { fingerprint }) => {
            return Err(gp::Problem::Untrusted { fingerprint })
        }
        Ok(asked) => asked.saml,
        Err(gp::Problem::Other(_)) => None,
    };
    let body = match gateway_saml {
        Some(start) => {
            // The portal's own cookie first, which saves a second web sign-in.
            let by_cookie = if cookies.user.is_empty() {
                None
            } else {
                match sign_in(
                    &https,
                    &gateway,
                    "/ssl-vpn/login.esp",
                    &client,
                    &user,
                    "",
                    &cookies,
                    inner,
                    &questions,
                ) {
                    Ok(body) if gp::read_login(&body).is_ok() => Some(body),
                    Err(gp::Problem::Untrusted { fingerprint }) => {
                        return Err(gp::Problem::Untrusted { fingerprint })
                    }
                    _ => {
                        inner.note("The gateway did not take the portal's sign-in.");
                        None
                    }
                }
            };
            match by_cookie {
                Some(body) => body,
                None => {
                    let saml = ask_page(inner, &questions, &gateway, &start)?;
                    user = saml.user;
                    inner.set(
                        Phase::SigningIn,
                        format!("Signing in to the gateway {} as {user}.", gateway.shown()),
                    );
                    let signed = Cookies {
                        user: saml.user_cookie,
                        prelogon: cookies.prelogon.clone(),
                        prelogin: saml.prelogin_cookie,
                    };
                    sign_in(
                        &https,
                        &gateway,
                        "/ssl-vpn/login.esp",
                        &client,
                        &user,
                        "",
                        &signed,
                        inner,
                        &questions,
                    )?
                }
            }
        }
        None => {
            needs_user(&user)?;
            sign_in(
                &https,
                &gateway,
                "/ssl-vpn/login.esp",
                &client,
                &user,
                &password,
                &cookies,
                inner,
                &questions,
            )?
        }
    };
    drop(password);
    let login = gp::read_login(&body)?;
    if !login.password_expires_days.is_empty() {
        inner.note(format!(
            "The gateway says the password expires in {} days.",
            gp::clean(&login.password_expires_days)
        ));
    }
    let form = gp::config_form(&client, &login);
    let (status, body) = https.post(&gateway, "/ssl-vpn/getconfig.esp", &refs(&form))?;
    if status != 200 {
        return Err(gp::Problem::Other(gp::refusal(status, &body)));
    }
    let tunnel = gp::read_tunnel_config(&body)?;
    {
        let mut status = inner.status.lock().unwrap();
        status.address = tunnel.address.to_string();
        status.dns = tunnel.dns.iter().map(|d| d.to_string()).collect();
        status.dns_suffix = tunnel.dns_suffix.clone();
        status.routes = tunnel.routes.clone();
    }
    let result = carry(&gateway, &https, &login, &tunnel, profile, inner);
    // Signing out, briefly: the gateway forgets the sign-in either way when it times out.
    let (https, gateway, form) = (
        https.clone(),
        gateway.clone(),
        gp::logout_form(&client, &login),
    );
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = https.post(&gateway, "/ssl-vpn/logout.esp", &refs(&form));
        done.send(()).ok();
    });
    let _ = finished.recv_timeout(Duration::from_secs(3));
    inner.note("Signed out of the gateway.");
    result
}

/// Runs the stack and the SOCKS port, and keeps the tunnel open until stopped.
fn carry(
    gateway: &gp::Server,
    https: &gp::Https,
    login: &gp::Login,
    tunnel: &gp::TunnelConfig,
    profile: &Profile,
    inner: &Arc<Inner>,
) -> Result<(), gp::Problem> {
    let config = StackConfig {
        address: tunnel.address,
        netmask: tunnel.netmask,
        mtu: tunnel.mtu,
        dns: tunnel.dns.clone(),
    };
    let request = gp::tunnel_request(gateway, &tunnel.tunnel_path, login);
    carry_tunnel(
        config,
        profile,
        inner,
        &gateway.shown(),
        |runtime, events, outbound| {
            runtime.block_on(run_tunnel(
                gateway,
                https.config(),
                &request,
                events,
                outbound,
                inner,
            ))
        },
    )
}

/// A TLS connection to a server, as the tunnels open them, checked as the sign-in was.
async fn tls_connect(
    server: &gp::Server,
    config: Arc<rustls::ClientConfig>,
) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>, String> {
    let within = Duration::from_secs(20);
    let target = tokio::net::lookup_host((server.host.as_str(), server.port))
        .await
        .map_err(|e| format!("cannot find {}: {e}", server.host))?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| format!("{} has no IPv4 address", server.host))?;
    let tcp = tokio::time::timeout(within, tokio::net::TcpStream::connect(target))
        .await
        .map_err(|_| "no answer in time".to_string())?
        .map_err(|e| format!("cannot reach it: {e}"))?;
    tcp.set_nodelay(true).ok();
    let name = rustls::pki_types::ServerName::try_from(server.host.clone())
        .map_err(|_| "a bad name".to_string())?;
    tokio::time::timeout(
        within,
        tokio_rustls::TlsConnector::from(config).connect(name, tcp),
    )
    .await
    .map_err(|_| "no answer in time".to_string())?
    .map_err(|e| format!("cannot talk securely: {e}"))
}

/// Marks the tunnel open: counted, and connected since now if it was not before.
fn tunnel_up(inner: &Inner, shown: &str) {
    {
        let mut status = inner.status.lock().unwrap();
        status.tunnel_opened += 1;
        if status.connected_since == 0 {
            status.connected_since = now();
        }
    }
    let address = inner.status.lock().unwrap().address.clone();
    inner.set(
        Phase::Connected,
        format!("Connected to {shown} as {address} in the VPN."),
    );
}

/// The stack, the SOCKS port and the tries, for any protocol: `session` opens one tunnel and
/// carries packets both ways until it ends, Ok when stopped.
fn carry_tunnel(
    config: StackConfig,
    profile: &Profile,
    inner: &Arc<Inner>,
    shown: &str,
    session: impl FnMut(
        &tokio::runtime::Runtime,
        &Sender<Event>,
        &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    ) -> Result<(), String>,
) -> Result<(), gp::Problem> {
    let runtime = new_runtime()?;
    carry_tunnel_on(runtime, config, profile, inner, shown, session)
}

fn new_runtime() -> Result<tokio::runtime::Runtime, gp::Problem> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| gp::Problem::Other(e.to_string()))
}

/// As [`carry_tunnel`], on a runtime the caller made: a tunnel the caller opened on it already
/// can be the first one carried (AnyConnect reads its addresses from the tunnel's
/// own answer, and must not open a second session for them).
fn carry_tunnel_on(
    runtime: tokio::runtime::Runtime,
    config: StackConfig,
    profile: &Profile,
    inner: &Arc<Inner>,
    shown: &str,
    mut session: impl FnMut(
        &tokio::runtime::Runtime,
        &Sender<Event>,
        &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    ) -> Result<(), String>,
) -> Result<(), gp::Problem> {
    let (events, from_programs) = mpsc::channel::<Event>();
    let (to_tunnel, mut outbound) = tokio::sync::mpsc::channel::<Vec<u8>>(1024);
    let counters = inner.counters.clone();
    let stack = std::thread::Builder::new()
        .name("vpn-stack".into())
        .spawn(move || stack::run(config, from_programs, to_tunnel, counters))
        .map_err(|e| e.to_string())?;
    let mut socks = match stack::socks(profile.socks_port, events.clone(), inner.ids.clone()) {
        Ok(listener) => listener,
        Err(e) => {
            events.send(Event::Stop).ok();
            stack.join().ok();
            return Err(gp::Problem::Other(e));
        }
    };
    *inner.events.lock().unwrap() = Some(events.clone());
    inner.status.lock().unwrap().socks_port = socks.port;
    let mut tries = 0;
    let mut outcome = Ok(());
    while !inner.stopped() {
        inner.set(
            if tries == 0 {
                Phase::Connecting
            } else {
                Phase::Reconnecting
            },
            format!("Opening the tunnel to {shown}."),
        );
        let opened = std::time::Instant::now();
        let carried = session(&runtime, &events, &mut outbound);
        match carried {
            Ok(()) => break,
            Err(problem) if inner.stopped() => {
                let _ = problem;
                break;
            }
            Err(problem) => {
                if opened.elapsed() > Duration::from_secs(30) {
                    tries = 0;
                }
                tries += 1;
                if tries >= TUNNEL_TRIES {
                    outcome = Err(gp::Problem::Other(format!(
                        "The tunnel could not be kept open: {problem}"
                    )));
                    break;
                }
                inner.set(
                    Phase::Reconnecting,
                    format!("The tunnel dropped ({problem}); opening it again."),
                );
                for _ in 0..(tries * 8) {
                    if inner.stopped() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }
    inner.set(Phase::Stopping, "Disconnecting.");
    inner.events.lock().unwrap().take();
    inner.forwards.lock().unwrap().clear();
    socks.stop();
    events.send(Event::Stop).ok();
    drop(events);
    stack.join().ok();
    outcome
}

async fn run_tunnel(
    gateway: &gp::Server,
    config: Arc<rustls::ClientConfig>,
    request: &str,
    events: &Sender<Event>,
    outbound: &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    inner: &Arc<Inner>,
) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let within = Duration::from_secs(20);
    let target = tokio::net::lookup_host((gateway.host.as_str(), gateway.port))
        .await
        .map_err(|e| format!("cannot find {}: {e}", gateway.host))?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| format!("{} has no IPv4 address", gateway.host))?;
    let tcp = tokio::time::timeout(within, tokio::net::TcpStream::connect(target))
        .await
        .map_err(|_| "no answer in time".to_string())?
        .map_err(|e| format!("cannot reach it: {e}"))?;
    tcp.set_nodelay(true).ok();
    let name = rustls::pki_types::ServerName::try_from(gateway.host.clone())
        .map_err(|_| "a bad name".to_string())?;
    let mut tls = tokio::time::timeout(
        within,
        tokio_rustls::TlsConnector::from(config).connect(name, tcp),
    )
    .await
    .map_err(|_| "no answer in time".to_string())?
    .map_err(|e| format!("cannot talk securely: {e}"))?;
    tls.write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    tls.flush().await.map_err(|e| e.to_string())?;
    let mut start = [0u8; 12];
    tokio::time::timeout(within, tls.read_exact(&mut start))
        .await
        .map_err(|_| "the tunnel did not start in time".to_string())?
        .map_err(|e| format!("the tunnel did not start: {e}"))?;
    if &start != gp::START {
        let shown = String::from_utf8_lossy(&start)
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        return Err(if shown.starts_with("HTTP/") {
            "the gateway refused the tunnel; the sign-in may have ended".to_string()
        } else {
            format!("the gateway answered \"{shown}\" instead of starting the tunnel")
        });
    }
    tunnel_up(inner, &gateway.shown());
    let address = inner.status.lock().unwrap().address.clone();
    let (mut reader, mut writer) = tokio::io::split(tls);
    let heard = Arc::new(AtomicU64::new(0));
    // When a packet (not a keepalive) last came back, to tell a tunnel that carries nothing.
    let heard_packet = Arc::new(AtomicU64::new(0));
    let begun = std::time::Instant::now();
    let (heard_by_reader, packet_by_reader, events) =
        (heard.clone(), heard_packet.clone(), events.clone());
    let mut reading = tokio::spawn(async move {
        let mut header = [0u8; gp::HEADER];
        loop {
            reader
                .read_exact(&mut header)
                .await
                .map_err(|e| format!("the gateway closed the tunnel: {e}"))?;
            let (kind, len) = gp::read_header(&header)?;
            let mut packet = vec![0u8; len];
            reader
                .read_exact(&mut packet)
                .await
                .map_err(|e| format!("the gateway closed the tunnel: {e}"))?;
            heard_by_reader.store(begun.elapsed().as_millis() as u64, Ordering::Relaxed);
            if kind == gp::IPV4 && !packet.is_empty() {
                packet_by_reader.store(begun.elapsed().as_millis() as u64, Ordering::Relaxed);
            }
            if kind == gp::IPV4 && !packet.is_empty() && events.send(Event::Packet(packet)).is_err()
            {
                return Ok::<(), String>(());
            }
        }
    });
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut last_sent = std::time::Instant::now();
    // Since when packets have gone out with nothing coming back, and whether that was said.
    let mut unanswered_since: Option<u64> = None;
    let mut said_unanswered = false;
    let result = loop {
        tokio::select! {
            packet = outbound.recv() => {
                let Some(packet) = packet else { break Ok(()) };
                let mut packets = vec![packet];
                while packets.len() < 64 {
                    match outbound.try_recv() {
                        Ok(more) => packets.push(more),
                        Err(_) => break,
                    }
                }
                if let Err(e) = send_frames(&mut writer, packets).await {
                    break Err(format!("cannot send into the tunnel: {e}"));
                }
                last_sent = std::time::Instant::now();
                let now_ms = begun.elapsed().as_millis() as u64;
                if unanswered_since.is_none_or(|since| heard_packet.load(Ordering::Relaxed) >= since) {
                    unanswered_since = Some(now_ms);
                }
            }
            _ = tick.tick() => {
                if inner.stopped() {
                    break Ok(());
                }
                if last_sent.elapsed() >= KEEPALIVE {
                    if let Err(e) = async { writer.write_all(&gp::keepalive()).await?; writer.flush().await }.await {
                        break Err(format!("cannot send into the tunnel: {e}"));
                    }
                    last_sent = std::time::Instant::now();
                }
                let now_ms = begun.elapsed().as_millis() as u64;
                let quiet = now_ms - heard.load(Ordering::Relaxed);
                if quiet > 60_000 {
                    break Err("the gateway stopped answering".to_string());
                }
                // Packets out and nothing back: the gateway may have stopped passing traffic while
                // the tunnel itself stays up. Said once, in the log and the status, not acted on:
                // a host that never answers looks the same.
                match unanswered_since {
                    Some(since) if heard_packet.load(Ordering::Relaxed) >= since => {
                        unanswered_since = None;
                        if said_unanswered {
                            said_unanswered = false;
                            inner.set(Phase::Connected, format!("Connected to {} as {address} in the VPN; traffic comes back again.", gateway.shown()));
                        }
                    }
                    Some(since) if !said_unanswered && now_ms - since >= UNANSWERED.as_millis() as u64 => {
                        said_unanswered = true;
                        inner.set(Phase::Connected, format!(
                            "Nothing has come back through the VPN for {} seconds while sending. If connections hang, disconnect and connect it again.",
                            UNANSWERED.as_secs()
                        ));
                    }
                    _ => {}
                }
            }
            ended = &mut reading => {
                break match ended {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(e)) => Err(e),
                    Err(e) => Err(e.to_string()),
                };
            }
        }
    };
    reading.abort();
    let _ = writer.shutdown().await;
    result
}
