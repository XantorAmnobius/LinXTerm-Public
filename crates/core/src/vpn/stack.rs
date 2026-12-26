//! A VPN's own TCP/IP stack, in user space: the packets the tunnel carries are taken apart and put
//! together here, never by this computer's own network stack, so its routes do not change and no
//! administrator is needed. Programs reach the VPN through a SOCKS5 port, or a forwarded port, on
//! 127.0.0.1 alone. Names are looked up through the VPN's own name servers. IPv4 only.
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::{dns, tcp};
use smoltcp::time::Instant;
use smoltcp::wire::{DnsQueryType, HardwareAddress, IpAddress, IpCidr};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// How many connections may be open through one VPN at once.
pub const MOST_CONNECTIONS: usize = 256;
const BUFFER: usize = 128 * 1024;
const CHUNK: usize = 16 * 1024;
/// Bytes a program may have sent that the stack has not yet taken.
const MOST_IN_FLIGHT: usize = 256 * 1024;
const MOST_QUEUED_PACKETS: usize = 4096;
const CONNECT_WITHIN: Duration = Duration::from_secs(20);
const LOOKUP_WITHIN: Duration = Duration::from_secs(15);

/// Where a program asked to go.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Ip(Ipv4Addr),
    Name(String),
}

impl Target {
    pub fn parse(text: &str) -> Result<Target, String> {
        let text = text.trim();
        if let Ok(ip) = text.parse::<Ipv4Addr>() {
            return Ok(Target::Ip(ip));
        }
        let good = !text.is_empty()
            && text.len() <= 253
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_');
        if good {
            Ok(Target::Name(text.to_ascii_lowercase()))
        } else {
            Err(format!(
                "\"{}\" is not a name or IPv4 address.",
                text.chars()
                    .filter(|c| !c.is_control())
                    .take(80)
                    .collect::<String>()
            ))
        }
    }
    pub fn shown(&self) -> String {
        match self {
            Target::Ip(ip) => ip.to_string(),
            Target::Name(name) => name.clone(),
        }
    }
}

pub enum Event {
    /// A packet the tunnel brought in.
    Packet(Vec<u8>),
    Open {
        id: u64,
        target: Target,
        port: u16,
        reply: Sender<Result<(), String>>,
        /// What the far end sends; an empty part means it finished sending.
        to_client: SyncSender<Vec<u8>>,
        in_flight: Arc<AtomicUsize>,
    },
    Data {
        id: u64,
        bytes: Vec<u8>,
    },
    /// The program finished sending.
    Shut {
        id: u64,
    },
    /// The program went away.
    Gone {
        id: u64,
    },
    Stop,
}

/// What the stack has carried, for the window.
#[derive(Default)]
pub struct Counters {
    pub sent: AtomicU64,
    pub received: AtomicU64,
    pub open: AtomicUsize,
    pub opened: AtomicU64,
    pub packets_in: AtomicU64,
    pub packets_out: AtomicU64,
}

#[derive(Clone, Debug)]
pub struct StackConfig {
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub mtu: u16,
    pub dns: Vec<Ipv4Addr>,
}

struct Queues {
    rx: VecDeque<Vec<u8>>,
    tx: tokio::sync::mpsc::Sender<Vec<u8>>,
    mtu: usize,
    counters: Arc<Counters>,
}

struct Rx(Vec<u8>);
struct Tx<'a>(&'a tokio::sync::mpsc::Sender<Vec<u8>>, &'a Counters);

impl RxToken for Rx {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(&self.0)
    }
}

impl TxToken for Tx<'_> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let mut packet = vec![0; len];
        let result = f(&mut packet);
        // A full tunnel drops the packet, as a busy link would; TCP sends it again.
        if self.0.try_send(packet).is_ok() {
            self.1.packets_out.fetch_add(1, Ordering::Relaxed);
        }
        result
    }
}

impl Device for Queues {
    type RxToken<'a>
        = Rx
    where
        Self: 'a;
    type TxToken<'a>
        = Tx<'a>
    where
        Self: 'a;
    fn receive(&mut self, _: Instant) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        let packet = self.rx.pop_front()?;
        Some((Rx(packet), Tx(&self.tx, &self.counters)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Self::TxToken<'_>> {
        Some(Tx(&self.tx, &self.counters))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ip;
        caps.max_transmission_unit = self.mtu;
        caps
    }
}

enum Phase {
    Resolving(dns::QueryHandle, String),
    Connecting,
    Open,
}

struct Connection {
    phase: Phase,
    port: u16,
    local_port: u16,
    socket: Option<SocketHandle>,
    reply: Option<Sender<Result<(), String>>>,
    to_client: Option<SyncSender<Vec<u8>>>,
    held: Option<Vec<u8>>,
    pending: Vec<u8>,
    in_flight: Arc<AtomicUsize>,
    client_done: bool,
    closing: bool,
    started: std::time::Instant,
}

fn prefix(netmask: Ipv4Addr) -> u8 {
    let bits = u32::from(netmask);
    if bits.leading_ones() + bits.trailing_zeros() == 32 {
        bits.leading_ones() as u8
    } else {
        32
    }
}

/// Runs the stack until it is told to stop or every sender is gone. Packets for the tunnel go
/// to `tx`.
pub fn run(
    config: StackConfig,
    events: Receiver<Event>,
    tx: tokio::sync::mpsc::Sender<Vec<u8>>,
    counters: Arc<Counters>,
) {
    let mut device = Queues {
        rx: VecDeque::new(),
        tx,
        mtu: config.mtu as usize,
        counters: counters.clone(),
    };
    let mut iface_config = Config::new(HardwareAddress::Ip);
    let mut seed = [0u8; 8];
    getrandom::fill(&mut seed).ok();
    iface_config.random_seed = u64::from_le_bytes(seed);
    let mut iface = Interface::new(iface_config, &mut device, Instant::now());
    iface.update_ip_addrs(|addresses| {
        addresses
            .push(IpCidr::new(
                IpAddress::Ipv4(config.address),
                prefix(config.netmask),
            ))
            .ok();
    });
    // Everything goes into the tunnel: on a link of its own the next hop is never asked for.
    iface
        .routes_mut()
        .add_default_ipv4_route(config.address)
        .ok();
    let mut sockets = SocketSet::new(vec![]);
    let servers: Vec<IpAddress> = config.dns.iter().map(|d| IpAddress::Ipv4(*d)).collect();
    let lookups = (!servers.is_empty()).then(|| {
        let slots: Vec<Option<dns::DnsQuery>> = (0..32).map(|_| None).collect();
        sockets.add(dns::Socket::new(&servers, slots))
    });
    let mut connections: BTreeMap<u64, Connection> = BTreeMap::new();
    let mut next_port: u16 = 49152 + (seed[0] as u16) * 64;
    let mut stopping = false;
    // Sockets aborted: kept for one more poll, so their reset is sent.
    let mut dying: Vec<SocketHandle> = Vec::new();
    while !stopping {
        let now = Instant::now();
        let busy = connections
            .values()
            .any(|c| c.held.is_some() || !c.pending.is_empty());
        let wait = iface
            .poll_delay(now, &sockets)
            .map(Duration::from)
            .unwrap_or(Duration::from_millis(100))
            .min(Duration::from_millis(if busy { 5 } else { 100 }));
        let mut handle = |event: Event,
                          iface: &mut Interface,
                          sockets: &mut SocketSet,
                          device: &mut Queues|
         -> bool {
            match event {
                Event::Packet(packet) => {
                    counters.packets_in.fetch_add(1, Ordering::Relaxed);
                    if device.rx.len() < MOST_QUEUED_PACKETS {
                        device.rx.push_back(packet);
                    }
                }
                Event::Open {
                    id,
                    target,
                    port,
                    reply,
                    to_client,
                    in_flight,
                } => {
                    if connections.len() >= MOST_CONNECTIONS {
                        reply
                            .send(Err(format!(
                                "{MOST_CONNECTIONS} connections are open through this VPN already."
                            )))
                            .ok();
                        return true;
                    }
                    let mut connection = Connection {
                        phase: Phase::Connecting,
                        port,
                        local_port: 0,
                        socket: None,
                        reply: Some(reply),
                        to_client: Some(to_client),
                        held: None,
                        pending: Vec::new(),
                        in_flight,
                        client_done: false,
                        closing: false,
                        started: std::time::Instant::now(),
                    };
                    match target {
                        Target::Ip(ip) => {
                            let used: BTreeSet<u16> =
                                connections.values().map(|o| o.local_port).collect();
                            if let Err(e) = open_socket(
                                iface,
                                sockets,
                                &mut connection,
                                ip,
                                &mut next_port,
                                &used,
                            ) {
                                connection.reply.take().map(|r| r.send(Err(e)));
                                return true;
                            }
                        }
                        Target::Name(name) => {
                            let Some(lookups) = lookups else {
                                connection.reply.take().map(|r| r.send(Err(format!("The VPN names no name servers, so {name} cannot be looked up through it: use its address."))));
                                return true;
                            };
                            match sockets.get_mut::<dns::Socket>(lookups).start_query(
                                iface.context(),
                                &name,
                                DnsQueryType::A,
                            ) {
                                Ok(query) => connection.phase = Phase::Resolving(query, name),
                                Err(_) => {
                                    connection.reply.take().map(|r| {
                                        r.send(Err(format!(
                                            "Cannot look up {name} through the VPN now."
                                        )))
                                    });
                                    return true;
                                }
                            }
                        }
                    }
                    counters.opened.fetch_add(1, Ordering::Relaxed);
                    connections.insert(id, connection);
                }
                Event::Data { id, bytes } => {
                    if let Some(c) = connections.get_mut(&id) {
                        c.pending.extend_from_slice(&bytes);
                    }
                }
                Event::Shut { id } => {
                    if let Some(c) = connections.get_mut(&id) {
                        c.client_done = true;
                    }
                }
                Event::Gone { id } => {
                    if let Some(c) = connections.remove(&id) {
                        dying.extend(forget(sockets, c, lookups, true));
                    }
                }
                Event::Stop => return false,
            }
            true
        };
        match events.recv_timeout(wait) {
            Ok(event) => {
                if !handle(event, &mut iface, &mut sockets, &mut device) {
                    stopping = true;
                }
                for _ in 0..4096 {
                    match events.try_recv() {
                        Ok(event) => {
                            if !handle(event, &mut iface, &mut sockets, &mut device) {
                                stopping = true;
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => stopping = true,
        }
        if stopping {
            break;
        }
        iface.poll(Instant::now(), &mut device, &mut sockets);
        for handle in dying.drain(..) {
            sockets.remove(handle);
        }
        let used: BTreeSet<u16> = connections.values().map(|o| o.local_port).collect();
        let ids: Vec<u64> = connections.keys().copied().collect();
        for id in ids {
            let done = {
                let c = connections.get_mut(&id).unwrap();
                service(
                    &mut iface,
                    &mut sockets,
                    c,
                    lookups,
                    &mut next_port,
                    &used,
                    &counters,
                )
            };
            if done {
                let c = connections.remove(&id).unwrap();
                dying.extend(forget(&mut sockets, c, lookups, false));
            }
        }
        iface.poll(Instant::now(), &mut device, &mut sockets);
        counters.open.store(connections.len(), Ordering::Relaxed);
    }
    for (_, c) in std::mem::take(&mut connections) {
        forget(&mut sockets, c, lookups, true);
    }
    iface.poll(Instant::now(), &mut device, &mut sockets);
    counters.open.store(0, Ordering::Relaxed);
}

fn open_socket(
    iface: &mut Interface,
    sockets: &mut SocketSet,
    c: &mut Connection,
    ip: Ipv4Addr,
    next_port: &mut u16,
    used: &BTreeSet<u16>,
) -> Result<(), String> {
    let mut socket = tcp::Socket::new(
        tcp::SocketBuffer::new(vec![0; BUFFER]),
        tcp::SocketBuffer::new(vec![0; BUFFER]),
    );
    socket.set_nagle_enabled(false);
    socket.set_keep_alive(Some(smoltcp::time::Duration::from_secs(60)));
    let mut local = 0;
    for _ in 0..16384 {
        *next_port = if *next_port == u16::MAX {
            49152
        } else {
            *next_port + 1
        };
        if !used.contains(next_port) {
            local = *next_port;
            break;
        }
    }
    if local == 0 {
        return Err("No local port is free in the VPN.".into());
    }
    socket
        .connect(iface.context(), (IpAddress::Ipv4(ip), c.port), local)
        .map_err(|e| format!("Cannot connect to {ip}:{} through the VPN: {e}", c.port))?;
    c.local_port = local;
    c.socket = Some(sockets.add(socket));
    c.phase = Phase::Connecting;
    c.started = std::time::Instant::now();
    Ok(())
}

fn fail(c: &mut Connection, why: String) {
    if let Some(reply) = c.reply.take() {
        reply.send(Err(why)).ok();
    }
    c.to_client = None;
}

/// Moves what can be moved for one connection. True when it is finished with.
fn service(
    iface: &mut Interface,
    sockets: &mut SocketSet,
    c: &mut Connection,
    lookups: Option<SocketHandle>,
    next_port: &mut u16,
    used: &BTreeSet<u16>,
    counters: &Counters,
) -> bool {
    if let Phase::Resolving(query, name) = &c.phase {
        let query = *query;
        let name = name.clone();
        let lookups = lookups.expect("a lookup needs its socket");
        let result = sockets
            .get_mut::<dns::Socket>(lookups)
            .get_query_result(query);
        if !matches!(result, Err(dns::GetQueryResultError::Pending)) {
            // The answer frees the query's slot.
            c.phase = Phase::Connecting;
        }
        match result {
            Ok(addresses) => {
                let ip = addresses.iter().find_map(|a| match a {
                    IpAddress::Ipv4(ip) => Some(*ip),
                    #[allow(unreachable_patterns)]
                    _ => None,
                });
                let Some(ip) = ip else {
                    fail(c, format!("{name} has no IPv4 address in the VPN."));
                    return true;
                };
                if let Err(e) = open_socket(iface, sockets, c, ip, next_port, used) {
                    fail(c, e);
                    return true;
                }
            }
            Err(dns::GetQueryResultError::Pending) => {
                if c.started.elapsed() > LOOKUP_WITHIN {
                    sockets.get_mut::<dns::Socket>(lookups).cancel_query(query);
                    c.phase = Phase::Connecting;
                    fail(
                        c,
                        format!("The VPN's name servers did not find {name} in time."),
                    );
                    return true;
                }
                return false;
            }
            Err(_) => {
                fail(c, format!("The VPN's name servers do not know {name}."));
                return true;
            }
        }
    }
    let Some(handle) = c.socket else { return true };
    let socket = sockets.get_mut::<tcp::Socket>(handle);
    if let Phase::Connecting = c.phase {
        match socket.state() {
            tcp::State::Established => {
                c.phase = Phase::Open;
                if let Some(reply) = c.reply.take() {
                    reply.send(Ok(())).ok();
                }
            }
            tcp::State::Closed | tcp::State::TimeWait => {
                fail(
                    c,
                    format!("Port {} refused the connection through the VPN.", c.port),
                );
                return true;
            }
            _ if c.started.elapsed() > CONNECT_WITHIN => {
                socket.abort();
                fail(c, "No answer through the VPN in time.".into());
                return true;
            }
            _ => return false,
        }
    }
    // To the far end.
    while !c.pending.is_empty() && socket.can_send() {
        match socket.send_slice(&c.pending) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                c.pending.drain(..n);
                c.in_flight.fetch_sub(n, Ordering::AcqRel);
                counters.sent.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
    }
    if c.client_done && c.pending.is_empty() && !c.closing {
        socket.close();
        c.closing = true;
    }
    // From the far end, as fast as the program takes it.
    while let Some(to_client) = &c.to_client {
        if let Some(part) = c.held.take() {
            let finished = part.is_empty();
            match to_client.try_send(part) {
                Ok(()) if finished => {
                    c.to_client = None;
                    break;
                }
                Ok(()) => continue,
                Err(TrySendError::Full(part)) => {
                    c.held = Some(part);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    c.to_client = None;
                    c.closing = true;
                    socket.abort();
                    return true;
                }
            }
        }
        if socket.can_recv() {
            let mut part = vec![0; CHUNK];
            match socket.recv_slice(&mut part) {
                Ok(n) if n > 0 => {
                    part.truncate(n);
                    counters.received.fetch_add(n as u64, Ordering::Relaxed);
                    c.held = Some(part);
                }
                _ => break,
            }
        } else if !socket.may_recv() && !socket.can_recv() {
            // The far end finished sending: an empty part says so, once the rest is through.
            let reset = matches!(socket.state(), tcp::State::Closed) && !c.closing;
            if reset {
                c.to_client = None;
            } else {
                c.held = Some(Vec::new());
            }
            if c.to_client.is_none() {
                break;
            }
        } else {
            break;
        }
    }
    let state = socket.state();
    let gone = matches!(state, tcp::State::Closed | tcp::State::TimeWait);
    if gone && c.to_client.is_none() {
        return true;
    }
    // A reset from the far end while the program still sends.
    if matches!(state, tcp::State::Closed) && !c.closing {
        c.to_client = None;
        return true;
    }
    false
}

/// Lets a connection go. An aborted socket is returned, to be removed after its reset is sent.
fn forget(
    sockets: &mut SocketSet,
    mut c: Connection,
    lookups: Option<SocketHandle>,
    abort: bool,
) -> Option<SocketHandle> {
    if let (Phase::Resolving(query, _), Some(lookups)) = (&c.phase, lookups) {
        sockets.get_mut::<dns::Socket>(lookups).cancel_query(*query);
    }
    fail(&mut c, "The VPN connection ended.".into());
    let handle = c.socket.take()?;
    let socket = sockets.get_mut::<tcp::Socket>(handle);
    if abort || !matches!(socket.state(), tcp::State::Closed | tcp::State::TimeWait) {
        socket.abort();
        return Some(handle);
    }
    sockets.remove(handle);
    None
}

/// A port on 127.0.0.1 that programs connect to: SOCKS5, or forwarded to one place.
pub struct Listener {
    pub port: u16,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().ok();
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Clone)]
enum Mode {
    Socks,
    Forward(Target, u16),
}

/// Listens on 127.0.0.1:`port` (any free port when 0) for SOCKS5 clients.
pub fn socks(port: u16, events: Sender<Event>, ids: Arc<AtomicU64>) -> Result<Listener, String> {
    listen(port, Mode::Socks, events, ids)
}

/// Listens on 127.0.0.1:`port` and joins each connection to `target`:`to` through the VPN.
pub fn forward(
    port: u16,
    target: Target,
    to: u16,
    events: Sender<Event>,
    ids: Arc<AtomicU64>,
) -> Result<Listener, String> {
    listen(port, Mode::Forward(target, to), events, ids)
}

fn listen(
    port: u16,
    mode: Mode,
    events: Sender<Event>,
    ids: Arc<AtomicU64>,
) -> Result<Listener, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("Cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let worker = std::thread::Builder::new()
        .name("vpn-listener".into())
        .spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (mode, events, id) = (
                            mode.clone(),
                            events.clone(),
                            ids.fetch_add(1, Ordering::Relaxed),
                        );
                        let stopped = stopped.clone();
                        std::thread::Builder::new()
                            .name("vpn-client".into())
                            .spawn(move || client(stream, mode, events, id, stopped))
                            .ok();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(40))
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Listener {
        port,
        stop,
        worker: Some(worker),
    })
}

/// SOCKS5 replies.
const SUCCEEDED: u8 = 0;
const FAILED: u8 = 1;
const UNREACHABLE: u8 = 4;
const REFUSED: u8 = 5;
const NO_COMMAND: u8 = 7;
const NO_ADDRESS_KIND: u8 = 8;

fn socks_reply(stream: &mut TcpStream, code: u8) -> std::io::Result<()> {
    stream.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0])
}

/// The SOCKS5 greeting and request, without sign-in: only this computer reaches the port.
fn handshake(stream: &mut TcpStream) -> Result<(Target, u16), String> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).map_err(|e| e.to_string())?;
    if head[0] != 5 {
        return Err("Not a SOCKS5 client.".into());
    }
    let mut methods = vec![0u8; head[1] as usize];
    stream.read_exact(&mut methods).map_err(|e| e.to_string())?;
    if !methods.contains(&0) {
        stream.write_all(&[5, 0xff]).ok();
        return Err("The SOCKS client wants a sign-in.".into());
    }
    stream.write_all(&[5, 0]).map_err(|e| e.to_string())?;
    let mut request = [0u8; 4];
    stream.read_exact(&mut request).map_err(|e| e.to_string())?;
    if request[0] != 5 {
        return Err("A bad SOCKS request.".into());
    }
    let target = match request[3] {
        1 => {
            let mut ip = [0u8; 4];
            stream.read_exact(&mut ip).map_err(|e| e.to_string())?;
            Target::Ip(Ipv4Addr::from(ip))
        }
        3 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).map_err(|e| e.to_string())?;
            let mut name = vec![0u8; len[0] as usize];
            stream.read_exact(&mut name).map_err(|e| e.to_string())?;
            match Target::parse(&String::from_utf8_lossy(&name)) {
                Ok(target) => target,
                Err(e) => {
                    socks_reply(stream, UNREACHABLE).ok();
                    return Err(e);
                }
            }
        }
        _ => {
            socks_reply(stream, NO_ADDRESS_KIND).ok();
            return Err("Only IPv4 addresses and names go through the VPN.".into());
        }
    };
    let mut port = [0u8; 2];
    stream.read_exact(&mut port).map_err(|e| e.to_string())?;
    if request[1] != 1 {
        socks_reply(stream, NO_COMMAND).ok();
        return Err("Only SOCKS CONNECT goes through the VPN.".into());
    }
    Ok((target, u16::from_be_bytes(port)))
}

fn client(
    mut stream: TcpStream,
    mode: Mode,
    events: Sender<Event>,
    id: u64,
    stopped: Arc<AtomicBool>,
) {
    stream.set_nonblocking(false).ok();
    stream.set_nodelay(true).ok();
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    let socks = matches!(mode, Mode::Socks);
    let (target, port) = match mode {
        Mode::Socks => match handshake(&mut stream) {
            Ok(asked) => asked,
            Err(_) => return,
        },
        Mode::Forward(target, port) => (target, port),
    };
    let (reply, answer) = mpsc::channel();
    let (to_client, from_vpn) = mpsc::sync_channel::<Vec<u8>>(32);
    let in_flight = Arc::new(AtomicUsize::new(0));
    if events
        .send(Event::Open {
            id,
            target,
            port,
            reply,
            to_client,
            in_flight: in_flight.clone(),
        })
        .is_err()
    {
        return;
    }
    let opened = answer
        .recv_timeout(CONNECT_WITHIN + LOOKUP_WITHIN + Duration::from_secs(5))
        .unwrap_or_else(|_| Err("No answer through the VPN in time.".into()));
    if socks {
        let code = match &opened {
            Ok(()) => SUCCEEDED,
            Err(e) if e.contains("refused") => REFUSED,
            Err(e) if e.contains("name") || e.contains("address") || e.contains("in time") => {
                UNREACHABLE
            }
            Err(_) => FAILED,
        };
        if socks_reply(&mut stream, code).is_err() {
            events.send(Event::Gone { id }).ok();
            return;
        }
    }
    if opened.is_err() {
        events.send(Event::Gone { id }).ok();
        return;
    }
    stream.set_read_timeout(None).ok();
    let writer_done = Arc::new(AtomicBool::new(false));
    let Ok(mut writer) = stream.try_clone() else {
        events.send(Event::Gone { id }).ok();
        return;
    };
    let done = writer_done.clone();
    let writing = std::thread::Builder::new()
        .name("vpn-client-write".into())
        .spawn(move || {
            let mut finished = false;
            for part in from_vpn {
                if part.is_empty() {
                    finished = true;
                    break;
                }
                if writer.write_all(&part).is_err() {
                    break;
                }
            }
            writer
                .shutdown(if finished {
                    Shutdown::Write
                } else {
                    Shutdown::Both
                })
                .ok();
            done.store(true, Ordering::Release);
        });
    let mut part = vec![0u8; CHUNK];
    let mut ended_well = false;
    'reading: loop {
        while in_flight.load(Ordering::Acquire) > MOST_IN_FLIGHT {
            if writer_done.load(Ordering::Acquire) || stopped.load(Ordering::Acquire) {
                break 'reading;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        match stream.read(&mut part) {
            Ok(0) => {
                ended_well = true;
                break;
            }
            Ok(n) => {
                in_flight.fetch_add(n, Ordering::AcqRel);
                if events
                    .send(Event::Data {
                        id,
                        bytes: part[..n].to_vec(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    events
        .send(if ended_well {
            Event::Shut { id }
        } else {
            Event::Gone { id }
        })
        .ok();
    if let Ok(writing) = writing {
        writing.join().ok();
    }
}
