//! Reaching a host through a SOCKS or HTTP proxy, for SSH terminals, file connections and tunnels.
//! A proxy password is never saved: it is asked for each time and only ever sent to the proxy.
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyKind {
    Socks5,
    Socks4,
    Http,
}

impl ProxyKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Socks5 => "socks5",
            Self::Socks4 => "socks4",
            Self::Http => "http",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "socks5" => Some(Self::Socks5),
            "socks4" => Some(Self::Socks4),
            "http" => Some(Self::Http),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proxy {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
}

const MOST_REPLY_BYTES: usize = 8192;

impl Proxy {
    pub fn validate(&self) -> Result<(), String> {
        if self.host.is_empty()
            || self.host.len() > 255
            || self.host.starts_with('-')
            || !self
                .host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c))
        {
            return Err("Enter a proxy host such as proxy.example.".into());
        }
        if self.port == 0 {
            return Err("Enter the proxy's port.".into());
        }
        if self.username.len() > 255
            || !self
                .username
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-@".contains(&c))
        {
            return Err("The proxy username contains unsupported characters.".into());
        }
        if self.kind == ProxyKind::Socks4
            && !self.username.is_empty()
            && self.username.contains('@')
        {
            return Err("A SOCKS4 user name cannot contain @.".into());
        }
        Ok(())
    }
    /// Whether a password is needed. SOCKS4 has no passwords.
    pub fn needs_password(&self) -> bool {
        !self.username.is_empty() && self.kind != ProxyKind::Socks4
    }
    pub fn prompt(&self) -> String {
        format!(
            "Password for proxy user {} at {}:{}",
            self.username, self.host, self.port
        )
    }
}

fn io(text: impl Into<String>) -> String {
    text.into()
}

/// Opens a connection to `host:port` through the proxy.
pub async fn connect(
    proxy: &Proxy,
    host: &str,
    port: u16,
    password: Option<&str>,
) -> Result<TcpStream, String> {
    let address = proxy.host.trim_matches(['[', ']']);
    let mut stream = TcpStream::connect((address, proxy.port))
        .await
        .map_err(|e| {
            format!(
                "Could not reach the proxy {}:{}: {e}",
                proxy.host, proxy.port
            )
        })?;
    let _ = stream.set_nodelay(true);
    handshake(&mut stream, proxy, host, port, password).await?;
    Ok(stream)
}

pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    proxy: &Proxy,
    host: &str,
    port: u16,
    password: Option<&str>,
) -> Result<(), String> {
    let host = host.trim_matches(['[', ']']);
    if host.is_empty() || host.len() > 255 {
        return Err("The destination host cannot be sent through a proxy.".into());
    }
    match proxy.kind {
        ProxyKind::Socks5 => socks5(stream, proxy, host, port, password).await,
        ProxyKind::Socks4 => socks4(stream, proxy, host, port).await,
        ProxyKind::Http => http(stream, proxy, host, port, password).await,
    }
}

async fn send<S: AsyncWrite + Unpin>(stream: &mut S, bytes: &[u8]) -> Result<(), String> {
    stream
        .write_all(bytes)
        .await
        .and(stream.flush().await)
        .map_err(|e| format!("The proxy connection failed: {e}"))
}

async fn take<S: AsyncRead + Unpin, const N: usize>(stream: &mut S) -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(|_| io("The proxy closed the connection."))?;
    Ok(bytes)
}

async fn socks5<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    proxy: &Proxy,
    host: &str,
    port: u16,
    password: Option<&str>,
) -> Result<(), String> {
    let with_login = !proxy.username.is_empty();
    send(
        stream,
        if with_login {
            &[5, 2, 0, 2]
        } else {
            &[5, 1, 0]
        },
    )
    .await?;
    let [version, method] = take::<_, 2>(stream).await?;
    if version != 5 {
        return Err("That proxy did not answer as SOCKS5.".into());
    }
    match method {
        0 => {}
        2 if with_login => {
            let secret = password.ok_or("This proxy needs a password.")?;
            if secret.len() > 255 {
                return Err("The proxy password is limited to 255 bytes.".into());
            }
            let mut login = vec![1, proxy.username.len() as u8];
            login.extend_from_slice(proxy.username.as_bytes());
            login.push(secret.len() as u8);
            login.extend_from_slice(secret.as_bytes());
            send(stream, &login).await?;
            let [_, status] = take::<_, 2>(stream).await?;
            if status != 0 {
                return Err("The proxy refused the username or password.".into());
            }
        }
        0xff | 2 => return Err("This proxy needs a sign-in LinXTerm cannot give it.".into()),
        other => {
            return Err(format!(
                "This proxy asked for an unknown sign-in ({other})."
            ))
        }
    }
    let mut request = vec![5, 1, 0];
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            request.push(1);
            request.extend_from_slice(&ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            request.push(4);
            request.extend_from_slice(&ip.octets());
        }
        Err(_) => {
            request.push(3);
            request.push(host.len() as u8);
            request.extend_from_slice(host.as_bytes());
        }
    }
    request.extend_from_slice(&port.to_be_bytes());
    send(stream, &request).await?;
    let [_, status, _, kind] = take::<_, 4>(stream).await?;
    if status != 0 {
        let reason = match status {
            1 => "general failure",
            2 => "not allowed by its rules",
            3 => "network unreachable",
            4 => "host unreachable",
            5 => "connection refused",
            6 => "time to live expired",
            7 => "command not supported",
            8 => "address type not supported",
            _ => "unknown reason",
        };
        return Err(format!("The proxy could not connect: {reason}."));
    }
    // The address it reports is of no use here, but has to be read past.
    let remaining = match kind {
        1 => 4,
        4 => 16,
        3 => usize::from(take::<_, 1>(stream).await?[0]),
        _ => return Err("The proxy gave an unreadable answer.".into()),
    } + 2;
    let mut rest = vec![0; remaining];
    stream
        .read_exact(&mut rest)
        .await
        .map_err(|_| io("The proxy closed the connection."))?;
    Ok(())
}

async fn socks4<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    proxy: &Proxy,
    host: &str,
    port: u16,
) -> Result<(), String> {
    let mut request = vec![4, 1];
    request.extend_from_slice(&port.to_be_bytes());
    let literal = host.parse::<std::net::Ipv4Addr>().ok();
    if host.parse::<std::net::Ipv6Addr>().is_ok() {
        return Err("SOCKS4 cannot reach an IPv6 address.".into());
    }
    // SOCKS4a: an address of 0.0.0.x asks the proxy to look the name up.
    request.extend_from_slice(&literal.map_or([0, 0, 0, 1], |ip| ip.octets()));
    request.extend_from_slice(proxy.username.as_bytes());
    request.push(0);
    if literal.is_none() {
        request.extend_from_slice(host.as_bytes());
        request.push(0);
    }
    send(stream, &request).await?;
    let [_, status, _, _, _, _, _, _] = take::<_, 8>(stream).await?;
    if status != 90 {
        return Err(format!("The proxy could not connect (status {status})."));
    }
    Ok(())
}

async fn http<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    proxy: &Proxy,
    host: &str,
    port: u16,
    password: Option<&str>,
) -> Result<(), String> {
    let target = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if !proxy.username.is_empty() {
        let secret = password.ok_or("This proxy needs a password.")?;
        let login = zeroize::Zeroizing::new(format!("{}:{secret}", proxy.username));
        request.push_str("Proxy-Authorization: Basic ");
        request.push_str(&crate::vnc::base64(login.as_bytes()));
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    let request = zeroize::Zeroizing::new(request);
    send(stream, request.as_bytes()).await?;
    // One byte at a time, so nothing after the header is taken from what SSH will read.
    let mut reply = Vec::new();
    while !reply.ends_with(b"\r\n\r\n") {
        if reply.len() >= MOST_REPLY_BYTES {
            return Err("The proxy's answer is too long.".into());
        }
        reply.push(take::<_, 1>(stream).await?[0]);
    }
    let text = String::from_utf8_lossy(&reply);
    let status = text.split_ascii_whitespace().nth(1).unwrap_or("");
    if !text.starts_with("HTTP/1.") || !status.starts_with('2') {
        return Err(match status {
            "407" => "The proxy refused the username or password.".to_string(),
            "" => "That proxy did not answer as HTTP.".to_string(),
            other => format!("The proxy would not connect (HTTP {other})."),
        });
    }
    Ok(())
}

/// What a relay has carried, for the tab that uses it.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RelayStatus {
    pub connections: u64,
    /// The last connection the proxy would not make, if any.
    pub error: String,
}

/// A port on this computer that carries each connection made to it through a proxy to one host,
/// for a client with no proxy setting of its own, such as Windows' RDP control. It
/// listens on 127.0.0.1 only, the proxy may not ask for a password, and it stops when dropped,
/// closing the connections it carries.
pub struct Relay {
    port: u16,
    status: std::sync::Arc<std::sync::Mutex<RelayStatus>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Relay {
    pub fn start(proxy: Proxy, host: &str, port: u16) -> Result<Self, String> {
        if proxy.needs_password() {
            return Err("A relay cannot ask for a proxy password.".into());
        }
        let opened =
            |e: std::io::Error| format!("Cannot open a port on this computer for the proxy: {e}");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(opened)?;
        listener.set_nonblocking(true).map_err(opened)?;
        let local = listener.local_addr().map_err(opened)?.port();
        let status = std::sync::Arc::new(std::sync::Mutex::new(RelayStatus::default()));
        let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
        let (target, shared) = (host.to_string(), status.clone());
        let worker = std::thread::Builder::new()
            .name("linxterm-proxy-relay".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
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
                                let Ok((mut inbound, _)) = accepted else {
                                    // One that failed; should all of them, this must not spin.
                                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                    continue;
                                };
                                let (proxy, target, shared) = (proxy.clone(), target.clone(), shared.clone());
                                tokio::spawn(async move {
                                    match connect(&proxy, &target, port, None).await {
                                        Ok(mut outbound) => {
                                            if let Ok(mut s) = shared.lock() {
                                                s.connections += 1;
                                            }
                                            let _ = inbound.set_nodelay(true);
                                            let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                                        }
                                        Err(error) => {
                                            if let Ok(mut s) = shared.lock() {
                                                s.error = error;
                                            }
                                        }
                                    }
                                });
                            }
                        }
                    }
                });
            })
            .map_err(|e| format!("Cannot start the proxy relay: {e}"))?;
        Ok(Self {
            port: local,
            status,
            stop: Some(stop),
            worker: Some(worker),
        })
    }
    /// The port on 127.0.0.1 a client connects to.
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn status(&self) -> RelayStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
