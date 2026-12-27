//! Proxies for LinXTerm's built-in browser. Its engine, Chromium, takes one proxy for
//! the whole program, chosen when it starts. So LinXTerm gives it this router instead: an HTTP proxy
//! on 127.0.0.1 that picks each connection's way by the host asked for. A browser session's own site,
//! and the names below it, go through that session's proxy; everything else goes through the proxy
//! chosen for the whole browser in Settings, or straight out. Sites on this computer always go
//! straight. The routes can change while the router runs; the router itself starts with LinXTerm,
//! and only when some proxy is chosen, so turning proxies on for the first time needs a restart.
//!
//! A proxy that asks for a password is not used here: a page has no one to ask.
use crate::proxy::{self, Proxy};
use serde::Serialize;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// One session's site and the proxy it goes through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The site's host name, in small letters, without a final dot.
    pub host: String,
    /// The session it came from, for what the window shows.
    pub session: String,
    pub proxy: Proxy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Routes {
    pub sessions: Vec<Route>,
    /// The browser's own proxy, from Settings, for everything else.
    pub everything: Option<Proxy>,
}

/// The hosts this computer answers on: never sent to a proxy.
fn local(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host.to_ascii_lowercase().ends_with(".localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether a page is on this computer, and so goes straight whatever proxy its session has.
pub fn on_this_computer(url: &str) -> bool {
    crate::browser::parse_address(url).is_ok_and(|address| local(&plain(&address.host)))
}

fn plain(host: &str) -> String {
    host.trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

impl Routes {
    /// The routes of the saved sessions that open in the built-in browser with a proxy, and the
    /// browser's own proxy. Those that ask for a password are left out.
    pub fn from_sessions(sessions: &[crate::Session], everything: Option<&Proxy>) -> Self {
        let mut routes = Vec::new();
        for session in sessions {
            let crate::Settings::Browser {
                url,
                open_in: None,
                proxy: Some(proxy),
                chrome: false,
                ..
            } = &session.settings
            else {
                continue;
            };
            let Ok(address) = crate::browser::parse_address(url) else {
                continue;
            };
            let host = plain(&address.host);
            if proxy.needs_password()
                || local(&host)
                || routes.iter().any(|r: &Route| r.host == host)
            {
                continue;
            }
            routes.push(Route {
                host,
                session: session.name.clone(),
                proxy: proxy.clone(),
            });
        }
        Self {
            sessions: routes,
            everything: everything.filter(|p| !p.needs_password()).cloned(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.everything.is_none()
    }

    /// The way to `host`: a session's proxy when the host is its site or a name below it, the
    /// longest such site first; the browser's own proxy otherwise; none for this computer.
    pub fn route(&self, host: &str) -> Option<(&Proxy, Option<&str>)> {
        let host = plain(host);
        if local(&host) {
            return None;
        }
        let found = self
            .sessions
            .iter()
            .filter(|r| host == r.host || host.ends_with(&format!(".{}", r.host)))
            .max_by_key(|r| r.host.len());
        match found {
            Some(route) => Some((&route.proxy, Some(route.session.as_str()))),
            None => self.everything.as_ref().map(|p| (p, None)),
        }
    }
}

/// What the router has carried, for the window and agents.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub port: u16,
    /// Connections carried through a session's proxy, the browser's own, and straight out.
    pub through_sessions: u64,
    pub through_browser_proxy: u64,
    pub direct: u64,
    /// The last connection that could not be made, if any.
    pub error: String,
}

pub struct Router {
    routes: Arc<RwLock<Routes>>,
    status: Arc<Mutex<Status>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

/// The most a request's head may hold before the router gives up on it.
const MOST_HEAD: usize = 32 * 1024;

impl Router {
    pub fn start(routes: Routes) -> Result<Self, String> {
        let opened = |e: std::io::Error| {
            format!("Cannot open a port on this computer for the browser's proxies: {e}")
        };
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(opened)?;
        listener.set_nonblocking(true).map_err(opened)?;
        let port = listener.local_addr().map_err(opened)?.port();
        let routes = Arc::new(RwLock::new(routes));
        let status = Arc::new(Mutex::new(Status {
            port,
            ..Status::default()
        }));
        let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
        let (shared_routes, shared_status) = (routes.clone(), status.clone());
        let worker = std::thread::Builder::new()
            .name("linxterm-browser-router".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                else {
                    return;
                };
                runtime.block_on(async move {
                    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                        return;
                    };
                    loop {
                        tokio::select! {
                            _ = &mut stopped => break,
                            accepted = listener.accept() => {
                                let Ok((inbound, _)) = accepted else {
                                    // One that failed; should all of them, this must not spin.
                                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                    continue;
                                };
                                let (routes, status) = (shared_routes.clone(), shared_status.clone());
                                tokio::spawn(async move {
                                    if let Err(error) = carry(inbound, &routes, &status).await {
                                        if let Ok(mut s) = status.lock() {
                                            s.error = error;
                                        }
                                    }
                                });
                            }
                        }
                    }
                });
            })
            .map_err(|e| format!("Cannot start the browser's proxy router: {e}"))?;
        Ok(Self {
            routes,
            status,
            stop: Some(stop),
            worker: Some(worker),
        })
    }

    pub fn port(&self) -> u16 {
        self.status.lock().map(|s| s.port).unwrap_or(0)
    }
    pub fn set_routes(&self, routes: Routes) {
        if let Ok(mut current) = self.routes.write() {
            *current = routes;
        }
    }
    pub fn routes(&self) -> Routes {
        self.routes.read().map(|r| r.clone()).unwrap_or_default()
    }
    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
    /// The engine's switches that send every page to this router, sites on this computer included,
    /// which the router then sends straight on.
    pub fn engine_flags(&self) -> String {
        format!(
            "--proxy-server=http://127.0.0.1:{} --proxy-bypass-list=<-loopback>",
            self.port()
        )
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The router LinXTerm started for its browser, if any: one per program.
static RUNNING: OnceLock<Router> = OnceLock::new();

/// Starts the program's router when there is a route to carry; its engine switches, or none.
pub fn start_for_browser(routes: Routes) -> Result<Option<String>, String> {
    if routes.is_empty() || RUNNING.get().is_some() {
        return Ok(RUNNING.get().map(Router::engine_flags));
    }
    let router = Router::start(routes)?;
    let flags = router.engine_flags();
    let _ = RUNNING.set(router);
    Ok(Some(flags))
}

/// The routes after a change to the sessions or Settings; false when no router runs, so the change
/// waits for LinXTerm to start again.
pub fn update(routes: Routes) -> bool {
    match RUNNING.get() {
        Some(router) => {
            router.set_routes(routes);
            true
        }
        None => false,
    }
}

pub fn running() -> Option<&'static Router> {
    RUNNING.get()
}

/// A request's target: CONNECT's "host:port", or an absolute http:// address.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    host: String,
    port: u16,
    /// For plain HTTP: the request head to send on, in origin form, closing after one request.
    head: Option<Vec<u8>>,
}

fn split_host_port(text: &str, default: u16) -> Option<(String, u16)> {
    let (host, port) = if let Some(rest) = text.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        (host, after.strip_prefix(':'))
    } else {
        match text.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            _ => (text, None),
        }
    };
    let port = match port {
        None => default,
        Some(p) => p.parse().ok().filter(|p| *p > 0)?,
    };
    (!host.is_empty() && host.len() <= 255).then(|| (host.to_string(), port))
}

fn parse_head(head: &[u8]) -> Result<Target, String> {
    let text = std::str::from_utf8(head).map_err(|_| "The request was not text.".to_string())?;
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut words = first.split(' ');
    let (method, target, version) = (
        words.next().unwrap_or(""),
        words.next().unwrap_or(""),
        words.next().unwrap_or(""),
    );
    if method.is_empty() || !version.starts_with("HTTP/1.") {
        return Err("The browser sent a request the router does not know.".into());
    }
    if method == "CONNECT" {
        let (host, port) =
            split_host_port(target, 443).ok_or("The browser asked for no valid host.")?;
        return Ok(Target {
            host,
            port,
            head: None,
        });
    }
    let rest = target
        .strip_prefix("http://")
        .ok_or("Only http:// addresses come to the router without CONNECT.")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let (host, port) =
        split_host_port(authority, 80).ok_or("The browser asked for no valid host.")?;
    let path = if path.is_empty() { "/" } else { path };
    let mut out = format!("{method} {path} {version}\r\n");
    for line in lines.take_while(|l| !l.is_empty()) {
        let name = line
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            name.as_str(),
            "proxy-connection" | "proxy-authorization" | "connection" | "keep-alive"
        ) {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out.push_str("Connection: close\r\n\r\n");
    Ok(Target {
        host,
        port,
        head: Some(out.into_bytes()),
    })
}

async fn refuse(inbound: &mut TcpStream, why: &str) {
    let body = format!("LinXTerm could not reach this site: {why}\n");
    let reply = format!(
        "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = inbound.write_all(reply.as_bytes()).await;
}

/// Kept before the page is answered, so that whoever reads the status after the page sees it.
fn note(status: &Mutex<Status>, error: &str) {
    if let Ok(mut s) = status.lock() {
        s.error = error.to_string();
    }
}

async fn carry(
    mut inbound: TcpStream,
    routes: &RwLock<Routes>,
    status: &Mutex<Status>,
) -> Result<(), String> {
    let _ = inbound.set_nodelay(true);
    let mut buffer = Vec::with_capacity(4096);
    let end = loop {
        if let Some(at) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if buffer.len() > MOST_HEAD {
            return Err("A request's head was too long.".into());
        }
        let mut chunk = [0u8; 4096];
        let n = inbound
            .read(&mut chunk)
            .await
            .map_err(|e| format!("The browser's connection failed: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..n]);
    };
    let target = match parse_head(&buffer[..end]) {
        Ok(target) => target,
        Err(error) => {
            note(status, &error);
            refuse(&mut inbound, &error).await;
            return Ok(());
        }
    };
    let way = routes
        .read()
        .ok()
        .and_then(|r| r.route(&target.host).map(|(p, s)| (p.clone(), s.is_some())));
    let outbound = match &way {
        Some((proxy, _)) => proxy::connect(proxy, &target.host, target.port, None).await,
        None => TcpStream::connect((target.host.trim_matches(['[', ']']), target.port))
            .await
            .map_err(|e| format!("Could not reach {}:{}: {e}", target.host, target.port)),
    };
    let mut outbound = match outbound {
        Ok(stream) => stream,
        Err(error) => {
            note(status, &error);
            refuse(&mut inbound, &error).await;
            return Ok(());
        }
    };
    if let Ok(mut s) = status.lock() {
        match way {
            Some((_, true)) => s.through_sessions += 1,
            Some((_, false)) => s.through_browser_proxy += 1,
            None => s.direct += 1,
        }
    }
    let _ = outbound.set_nodelay(true);
    match &target.head {
        None => inbound
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .map_err(|e| format!("The browser's connection failed: {e}"))?,
        Some(head) => outbound
            .write_all(head)
            .await
            .map_err(|e| format!("The site's connection failed: {e}"))?,
    }
    // Anything the browser sent after the head: a request's body, or the start of TLS.
    if end < buffer.len() {
        outbound
            .write_all(&buffer[end..])
            .await
            .map_err(|e| format!("The site's connection failed: {e}"))?;
    }
    let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
    Ok(())
}
