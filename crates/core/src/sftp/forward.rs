//! Local, remote and dynamic (SOCKS5) port forwards on the existing authenticated SSH owner.
//!
//! Forwards run beside file jobs and end with the connection. Listeners default to loopback;
//! anything else needs an explicit choice.
use super::transport::Verifier;
use super::*;
use russh::{client, Channel};
use std::net::IpAddr;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
};

pub const MAX_FORWARDS: usize = 16;
const MAX_CONNECTIONS: u64 = 128;
const BUFFER: usize = 32768;
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const SOCKS_TIMEOUT: Duration = Duration::from_secs(10);

fn loopback() -> String {
    "127.0.0.1".into()
}
/// `Local` listens here and connects out from the server. `Remote` listens on the server and
/// connects out from here. `Dynamic` listens here and asks each client where to connect.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ForwardSpec {
    Local {
        #[serde(default = "loopback")]
        bind: String,
        port: u16,
        target_host: String,
        target_port: u16,
        #[serde(default)]
        allow_external: bool,
    },
    Remote {
        #[serde(default = "loopback")]
        bind: String,
        port: u16,
        target_host: String,
        target_port: u16,
        #[serde(default)]
        allow_external: bool,
    },
    Dynamic {
        #[serde(default = "loopback")]
        bind: String,
        port: u16,
        #[serde(default)]
        allow_external: bool,
    },
}
fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && !host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/')
}
fn is_loopback(bind: &str) -> bool {
    bind.eq_ignore_ascii_case("localhost") || bind.parse::<IpAddr>().is_ok_and(|a| a.is_loopback())
}
impl ForwardSpec {
    pub(super) fn parts(&self) -> (&'static str, &str, u16, Option<(&str, u16)>, bool) {
        match self {
            Self::Local {
                bind,
                port,
                target_host,
                target_port,
                allow_external,
            } => (
                "local",
                bind,
                *port,
                Some((target_host, *target_port)),
                *allow_external,
            ),
            Self::Remote {
                bind,
                port,
                target_host,
                target_port,
                allow_external,
            } => (
                "remote",
                bind,
                *port,
                Some((target_host, *target_port)),
                *allow_external,
            ),
            Self::Dynamic {
                bind,
                port,
                allow_external,
            } => ("dynamic", bind, *port, None, *allow_external),
        }
    }
    /// True when the listener would accept connections from other machines.
    pub fn external(&self) -> bool {
        !is_loopback(self.parts().1)
    }
    pub fn validate(&self) -> Result<()> {
        let (_, bind, _, target, allow_external) = self.parts();
        if !valid_host(bind) {
            return Err("Enter a valid listening address.".into());
        }
        if !is_loopback(bind) && !allow_external {
            return Err(
                "Listening on a non-loopback address lets other machines use this tunnel. Allow it explicitly or use 127.0.0.1."
                    .into(),
            );
        }
        if let Some((host, port)) = target {
            if !valid_host(host) {
                return Err("Enter a valid destination host.".into());
            }
            if port == 0 {
                return Err("Enter a destination port from 1 to 65535.".into());
            }
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Default)]
pub struct Forward {
    pub id: u64,
    pub kind: String,
    pub bind: String,
    pub port: u16,
    pub target: String,
    pub external: bool,
    /// starting, active, failed or stopped.
    pub state: String,
    pub error: String,
    pub connections: u64,
    pub active_connections: u64,
    pub refused_connections: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub last_connection_error: String,
}
pub(super) enum Command {
    Add(u64, ForwardSpec),
    Remove(u64),
}
pub(super) struct Incoming {
    pub channel: Channel<client::Msg>,
    pub port: u32,
}
fn update(shared: &Shared, id: u64, change: impl FnOnce(&mut Forward)) {
    shared.update(|s| {
        if let Some(forward) = s.forwards.iter_mut().find(|f| f.id == id) {
            change(forward);
        }
    });
}
fn describe(error: impl std::fmt::Display) -> String {
    error.to_string().chars().take(300).collect()
}
/// Records an accepted connection and whether it may proceed under the limit.
fn admit(shared: &Shared, id: u64) -> bool {
    let mut allowed = false;
    update(shared, id, |f| {
        if f.active_connections >= MAX_CONNECTIONS {
            f.refused_connections += 1;
        } else {
            f.connections += 1;
            f.active_connections += 1;
            allowed = true;
        }
    });
    allowed
}
async fn stopped(stop: &mut watch::Receiver<bool>) {
    while !*stop.borrow() {
        if stop.changed().await.is_err() {
            return;
        }
    }
}
async fn copy<R, W>(mut from: R, mut to: W, count: impl Fn(u64))
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = vec![0u8; BUFFER];
    loop {
        match from.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if to.write_all(&buffer[..n]).await.is_err() {
                    break;
                }
                count(n as u64);
            }
        }
    }
    // Passes on a half-close, so a client can finish sending and still read the reply.
    let _ = to.shutdown().await;
}
/// Moves bytes both ways until both directions end or the forward stops.
async fn pump<A, B>(
    client_side: A,
    server_side: B,
    shared: &Shared,
    id: u64,
    mut stop: watch::Receiver<bool>,
) where
    A: AsyncRead + AsyncWrite,
    B: AsyncRead + AsyncWrite,
{
    let (client_read, client_write) = tokio::io::split(client_side);
    let (server_read, server_write) = tokio::io::split(server_side);
    let sending = copy(client_read, server_write, |n| {
        update(shared, id, |f| {
            f.bytes_sent = f.bytes_sent.saturating_add(n)
        })
    });
    let receiving = copy(server_read, client_write, |n| {
        update(shared, id, |f| {
            f.bytes_received = f.bytes_received.saturating_add(n)
        })
    });
    tokio::select! {
        _=stopped(&mut stop)=>(),
        _=async {tokio::join!(sending,receiving);}=>(),
    }
}
fn finish_connection(shared: &Shared, id: u64, error: Option<String>) {
    update(shared, id, |f| {
        f.active_connections = f.active_connections.saturating_sub(1);
        if let Some(error) = error {
            f.last_connection_error = error;
        }
    });
}
enum SocksRequest {
    Connect(String, u16),
    Refused,
}
/// The no-authentication CONNECT subset of RFC 1928. Anything else gets its proper refusal.
async fn socks_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
) -> Result<SocksRequest> {
    let invalid = |e: std::io::Error| format!("SOCKS handshake failed: {e}");
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).await.map_err(invalid)?;
    if head[0] != 5 {
        return Err("Only SOCKS5 clients are supported.".into());
    }
    let mut methods = vec![0u8; head[1] as usize];
    stream.read_exact(&mut methods).await.map_err(invalid)?;
    if !methods.contains(&0) {
        let _ = stream.write_all(&[5, 0xff]).await;
        return Err("The SOCKS client requires authentication, which is not offered.".into());
    }
    stream.write_all(&[5, 0]).await.map_err(invalid)?;
    let mut request = [0u8; 4];
    stream.read_exact(&mut request).await.map_err(invalid)?;
    if request[0] != 5 {
        return Err("Invalid SOCKS5 request.".into());
    }
    let host = match request[3] {
        1 => {
            let mut bytes = [0u8; 4];
            stream.read_exact(&mut bytes).await.map_err(invalid)?;
            IpAddr::from(bytes).to_string()
        }
        3 => {
            let mut length = [0u8; 1];
            stream.read_exact(&mut length).await.map_err(invalid)?;
            let mut bytes = vec![0u8; length[0] as usize];
            stream.read_exact(&mut bytes).await.map_err(invalid)?;
            String::from_utf8(bytes)
                .ok()
                .filter(|host| valid_host(host))
                .ok_or("Invalid SOCKS5 destination name.")?
        }
        4 => {
            let mut bytes = [0u8; 16];
            stream.read_exact(&mut bytes).await.map_err(invalid)?;
            IpAddr::from(bytes).to_string()
        }
        _ => {
            socks_reply(stream, 8).await;
            return Ok(SocksRequest::Refused);
        }
    };
    let mut port = [0u8; 2];
    stream.read_exact(&mut port).await.map_err(invalid)?;
    let port = u16::from_be_bytes(port);
    if request[1] != 1 || port == 0 {
        // BIND and UDP ASSOCIATE are not offered.
        socks_reply(stream, 7).await;
        return Ok(SocksRequest::Refused);
    }
    Ok(SocksRequest::Connect(host, port))
}
async fn socks_reply<S: AsyncWrite + Unpin>(stream: &mut S, code: u8) {
    let _ = stream.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await;
}
struct Owner {
    handle: Arc<client::Handle<Verifier>>,
    shared: Arc<Shared>,
}
/// Client side of one local or dynamic connection: ask the server for a channel, then pump.
async fn serve_outbound(
    owner: Arc<Owner>,
    id: u64,
    mut socket: TcpStream,
    target: Option<(String, u16)>,
    stop: watch::Receiver<bool>,
) {
    let shared = owner.shared.clone();
    let origin = socket.peer_addr().ok();
    let socks = target.is_none();
    let destination = match target {
        Some(target) => target,
        None => match tokio::time::timeout(SOCKS_TIMEOUT, socks_handshake(&mut socket)).await {
            Ok(Ok(SocksRequest::Connect(host, port))) => (host, port),
            Ok(Ok(SocksRequest::Refused)) => {
                finish_connection(
                    &shared,
                    id,
                    Some("A SOCKS client asked for an unsupported command.".into()),
                );
                return;
            }
            Ok(Err(error)) => {
                finish_connection(&shared, id, Some(error));
                return;
            }
            Err(_) => {
                finish_connection(
                    &shared,
                    id,
                    Some("A SOCKS client did not finish its request in time.".into()),
                );
                return;
            }
        },
    };
    let opened = tokio::time::timeout(
        OPEN_TIMEOUT,
        owner.handle.channel_open_direct_tcpip(
            destination.0.clone(),
            u32::from(destination.1),
            origin.map_or_else(|| "127.0.0.1".to_string(), |a| a.ip().to_string()),
            u32::from(origin.map_or(0, |a| a.port())),
        ),
    )
    .await;
    let channel = match opened {
        Ok(Ok(channel)) => channel,
        Ok(Err(error)) => {
            if socks {
                socks_reply(&mut socket, 5).await;
            }
            finish_connection(
                &shared,
                id,
                Some(format!(
                    "The server refused {}:{}: {}",
                    destination.0,
                    destination.1,
                    describe(error)
                )),
            );
            return;
        }
        Err(_) => {
            if socks {
                socks_reply(&mut socket, 4).await;
            }
            finish_connection(
                &shared,
                id,
                Some(format!(
                    "The server did not reach {}:{} in time.",
                    destination.0, destination.1
                )),
            );
            return;
        }
    };
    if socks {
        socks_reply(&mut socket, 0).await;
    }
    pump(socket, channel.into_stream(), &shared, id, stop).await;
    finish_connection(&shared, id, None);
}
async fn listen(
    owner: Arc<Owner>,
    id: u64,
    listener: TcpListener,
    target: Option<(String, u16)>,
    mut stop: watch::Receiver<bool>,
) {
    let shared = owner.shared.clone();
    loop {
        let accepted = tokio::select! {
            _=stopped(&mut stop)=>return,
            accepted=listener.accept()=>accepted,
        };
        match accepted {
            Ok((socket, _)) => {
                if admit(&shared, id) {
                    tokio::spawn(serve_outbound(
                        owner.clone(),
                        id,
                        socket,
                        target.clone(),
                        stop.clone(),
                    ));
                }
            }
            Err(error) => {
                update(&shared, id, |f| f.last_connection_error = describe(error));
                // A failing accept usually means running out of descriptors; do not spin.
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}
/// Dropping an unused channel does not close it, which would leave the server's client hanging.
async fn close_channel(channel: Channel<client::Msg>) {
    let _ = tokio::time::timeout(Duration::from_secs(5), channel.close()).await;
}
/// Server side of one remote connection: this machine connects to the destination.
async fn serve_inbound(
    shared: Arc<Shared>,
    id: u64,
    channel: Channel<client::Msg>,
    target: (String, u16),
    stop: watch::Receiver<bool>,
) {
    let connected = tokio::time::timeout(
        OPEN_TIMEOUT,
        TcpStream::connect((target.0.as_str(), target.1)),
    )
    .await;
    match connected {
        Ok(Ok(socket)) => {
            pump(socket, channel.into_stream(), &shared, id, stop).await;
            finish_connection(&shared, id, None);
        }
        Ok(Err(error)) => {
            close_channel(channel).await;
            finish_connection(
                &shared,
                id,
                Some(format!(
                    "Cannot reach {}:{}: {}",
                    target.0,
                    target.1,
                    describe(error)
                )),
            );
        }
        Err(_) => {
            close_channel(channel).await;
            finish_connection(
                &shared,
                id,
                Some(format!("{}:{} did not answer in time.", target.0, target.1)),
            );
        }
    }
}
struct Running {
    stop: watch::Sender<bool>,
    /// Remote forwards only: what to cancel on the server and where connections go.
    remote: Option<(String, u32, (String, u16))>,
}
/// Starts one forward without holding up the manager, which also routes inbound channels.
async fn start(
    owner: &Arc<Owner>,
    id: u64,
    spec: ForwardSpec,
    stop: watch::Receiver<bool>,
) -> Result<Option<(String, u32, (String, u16))>> {
    let shared = owner.shared.clone();
    let (_, bind, port, target, _) = spec.parts();
    let target = target.map(|(host, port)| (host.to_string(), port));
    match spec {
        ForwardSpec::Remote { .. } => {
            let bind = bind.to_string();
            let bound = tokio::time::timeout(
                OPEN_TIMEOUT,
                owner.handle.tcpip_forward(bind.clone(), u32::from(port)),
            )
            .await
            .map_err(|_| "The server did not answer the forwarding request in time.".to_string())?
            .map_err(|e| {
                format!(
                    "The server refused to listen on {bind}:{port}: {}",
                    describe(e)
                )
            })?;
            // A server reports the port only when it chose one.
            let actual = if port == 0 { bound } else { u32::from(port) };
            update(&shared, id, |f| {
                f.port = actual as u16;
                f.state = "active".into();
            });
            Ok(Some((bind, actual, target.unwrap_or_default())))
        }
        _ => {
            let address = if bind.eq_ignore_ascii_case("localhost") {
                "127.0.0.1"
            } else {
                bind
            };
            let listener = TcpListener::bind((address, port))
                .await
                .map_err(|e| format!("Cannot listen on {bind}:{port}: {}", describe(e)))?;
            let actual = listener.local_addr().map_err(describe)?.port();
            update(&shared, id, |f| {
                f.port = actual;
                f.state = "active".into();
            });
            tokio::spawn(listen(owner.clone(), id, listener, target, stop));
            Ok(None)
        }
    }
}
/// Owns every forward on one SSH connection until the connection ends.
pub(super) async fn manage(
    handle: Arc<client::Handle<Verifier>>,
    shared: Arc<Shared>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    mut incoming: mpsc::UnboundedReceiver<Incoming>,
) {
    let owner = Arc::new(Owner {
        handle,
        shared: shared.clone(),
    });
    let mut running: std::collections::BTreeMap<u64, Running> = Default::default();
    loop {
        tokio::select! {
            command=commands.recv()=>match command {
                Some(Command::Add(id,spec))=>{
                    let (stop,stopper)=watch::channel(false);
                    match start(&owner,id,spec,stopper).await {
                        Ok(remote)=>{running.insert(id,Running{stop,remote});}
                        Err(error)=>update(&shared,id,|f|{f.state="failed".into();f.error=error;}),
                    }
                }
                Some(Command::Remove(id))=>{
                    if let Some(forward)=running.remove(&id) {
                        let _=forward.stop.send(true);
                        if let Some((bind,port,_))=forward.remote {
                            let _=tokio::time::timeout(Duration::from_secs(5),owner.handle.cancel_tcpip_forward(bind,port)).await;
                        }
                    }
                }
                None=>return,
            },
            channel=incoming.recv()=>{
                let Some(channel)=channel else {return};
                let found=running.iter().find_map(|(id,forward)|forward.remote.as_ref().filter(|r|r.1==channel.port).map(|r|(*id,r.2.clone(),forward.stop.subscribe())));
                match found {
                    Some((id,target,stop)) if admit(&shared,id) => {
                        tokio::spawn(serve_inbound(shared.clone(),id,channel.channel,target,stop));
                    }
                    _ => {tokio::spawn(close_channel(channel.channel));}
                }
            },
        }
    }
}
