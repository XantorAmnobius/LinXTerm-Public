//! Small network and file utilities for the Tools panel. They run only when asked.
use serde::Serialize;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Whether this build has the full port scan (ranges of up to 4096 ports), the `port-scan` feature. Normal
/// builds, the ones that are signed, only verify the ports a person names: a scanner is left out of
/// them for security reasons.
pub const FULL_PORT_SCAN: bool = cfg!(feature = "port-scan");
/// The most ports one check tries: named ports in a normal build, ranges as well with the full port scan.
pub const MOST_PORTS: usize = if FULL_PORT_SCAN { 4096 } else { 32 };
const WORKERS: usize = 48;
const CONNECT_WAIT: Duration = Duration::from_millis(800);

/// `22,80,443` as a sorted list without repeats; with the full port scan also ranges such as `8000-8100`.
pub fn parse_ports(text: &str) -> Result<Vec<u16>, String> {
    let mut ports = std::collections::BTreeSet::new();
    for part in text.split([',', ' ', ';']).filter(|p| !p.is_empty()) {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        if !FULL_PORT_SCAN && from != to {
            return Err(format!(
                "{part} is a range: name each port to check, such as 22, 443, 3389. Port ranges are left out of \
                 this build for security reasons."
            ));
        }
        let bad = || {
            if FULL_PORT_SCAN {
                format!("{part} is not a port or a range of ports.")
            } else {
                format!("{part} is not a port number from 1 to 65535.")
            }
        };
        let from: u16 = from.trim().parse().map_err(|_| bad())?;
        let to: u16 = to.trim().parse().map_err(|_| bad())?;
        if from == 0 || from > to {
            return Err(bad());
        }
        for port in from..=to {
            ports.insert(port);
            if ports.len() > MOST_PORTS {
                return Err(format!("Check at most {MOST_PORTS} ports at a time."));
            }
        }
    }
    if ports.is_empty() {
        return Err("Enter the ports to check.".into());
    }
    Ok(ports.into_iter().collect())
}

/// A MAC address written `aa:bb:cc:dd:ee:ff`, `aa-bb-cc-dd-ee-ff`, `aabb.ccdd.eeff` or `aabbccddeeff`.
pub fn parse_mac(text: &str) -> Result<[u8; 6], String> {
    let digits: String = text
        .trim()
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | '.'))
        .collect();
    let bad = || {
        format!(
            "{} is not a MAC address such as 00:11:22:33:44:55.",
            text.trim()
        )
    };
    if digits.len() != 12 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut mac = [0u8; 6];
    for (index, byte) in mac.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(mac)
}

/// Six bytes of 0xFF, then the address sixteen times: what a network card waits for to wake.
pub fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut packet = vec![0xff; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&mac);
    }
    packet
}

/// Sends a Wake-on-LAN packet to a network's broadcast address (all of this one's by default), or to
/// one address. Says where it went.
pub fn wake(mac: &str, target: &str, port: u16) -> Result<String, String> {
    let address = parse_mac(mac)?;
    let target = target.trim();
    let destination: std::net::Ipv4Addr = if target.is_empty() {
        std::net::Ipv4Addr::BROADCAST
    } else {
        target
            .parse()
            .map_err(|_| format!("{target} is not an IPv4 address such as 192.168.1.255."))?
    };
    if port == 0 {
        return Err("Choose a port, usually 9.".into());
    }
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket
        .send_to(&magic_packet(address), (destination, port))
        .map_err(|e| format!("The packet could not be sent: {e}"))?;
    Ok(format!(
        "Sent a wake-up packet for {} to {destination}, port {port}.",
        address.map(|b| format!("{b:02x}")).join(":")
    ))
}

/// A host for ping or trace route, which reach the system's own programs: a name or an address, never
/// something those programs would read as an option.
pub fn checked_host(text: &str) -> Result<String, String> {
    let host = text.trim().trim_matches(['[', ']']);
    if host.is_empty()
        || host.len() > 253
        || host.starts_with('-')
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_' | '%'))
    {
        return Err("Enter a host name or address.".into());
    }
    Ok(host.to_string())
}

/// The program that traces the route to a host here, and its arguments before the host.
pub fn route_tracer() -> Option<(&'static str, Vec<&'static str>)> {
    if cfg!(windows) {
        return Some(("tracert.exe", vec!["-d", "-h", "30"]));
    }
    let found = |name: &str| {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|folder| folder.join(name).is_file())
        })
    };
    if found("traceroute") {
        Some(("traceroute", vec!["-n", "-m", "30"]))
    } else if found("tracepath") {
        Some(("tracepath", vec!["-n", "-m", "30"]))
    } else {
        None
    }
}

pub fn lookup(name: &str) -> Result<Vec<String>, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 253 {
        return Err("Enter a host name.".into());
    }
    let found = (name, 0)
        .to_socket_addrs()
        .map_err(|e| format!("{name} could not be found: {e}"))?;
    let mut addresses: Vec<String> = found.map(|a| a.ip().to_string()).collect();
    addresses.sort();
    addresses.dedup();
    Ok(addresses)
}

#[derive(Default, Serialize, Clone)]
pub struct ScanStatus {
    pub total: usize,
    pub tried: usize,
    pub open: Vec<u16>,
    pub done: bool,
    pub stopped: bool,
    pub error: String,
}

pub struct Scan {
    status: Arc<Mutex<ScanStatus>>,
    stop: Arc<AtomicBool>,
}

impl Scan {
    pub fn start(host: &str, ports: Vec<u16>) -> Result<Self, String> {
        let address: IpAddr = (host.trim(), 0)
            .to_socket_addrs()
            .map_err(|e| format!("{} could not be found: {e}", host.trim()))?
            .next()
            .ok_or("That name has no address.")?
            .ip();
        let total = ports.len();
        let status = Arc::new(Mutex::new(ScanStatus {
            total,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let ports = Arc::new(ports);
        let next = Arc::new(AtomicUsize::new(0));
        let live = Arc::new(AtomicUsize::new(WORKERS));
        for _ in 0..WORKERS {
            let (status, stop, ports, next, live) = (
                status.clone(),
                stop.clone(),
                ports.clone(),
                next.clone(),
                live.clone(),
            );
            std::thread::spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::SeqCst);
                    let Some(&port) = ports.get(at) else { break };
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let open =
                        TcpStream::connect_timeout(&SocketAddr::new(address, port), CONNECT_WAIT)
                            .is_ok();
                    let mut state = status.lock().unwrap();
                    state.tried += 1;
                    if open {
                        state.open.push(port);
                        state.open.sort_unstable();
                    }
                }
                if live.fetch_sub(1, Ordering::SeqCst) == 1 {
                    let mut state = status.lock().unwrap();
                    state.stopped = stop.load(Ordering::SeqCst);
                    state.done = true;
                }
            });
        }
        Ok(Self { status, stop })
    }
    pub fn status(&self) -> ScanStatus {
        self.status.lock().unwrap().clone()
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// `same`, `left` (only in the first) or `right` (only in the second).
    pub kind: &'static str,
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub text: String,
}

const MOST_COMPARED: usize = 8000;

/// A line-by-line comparison. Lines common to both ends are set aside first, which is most of them
/// in the usual case, and what remains is matched by longest common subsequence.
pub fn compare(left: &str, right: &str) -> Result<Vec<DiffLine>, String> {
    let a: Vec<&str> = left.lines().collect();
    let b: Vec<&str> = right.lines().collect();
    let mut start = 0;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let mut end = 0;
    while end < a.len() - start
        && end < b.len() - start
        && a[a.len() - 1 - end] == b[b.len() - 1 - end]
    {
        end += 1;
    }
    let (x, y) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    if x.len() > MOST_COMPARED || y.len() > MOST_COMPARED {
        return Err(format!(
            "These files differ in more than {MOST_COMPARED} lines, too many to compare here."
        ));
    }
    let mut table = vec![0u32; (x.len() + 1) * (y.len() + 1)];
    let width = y.len() + 1;
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            table[i * width + j] = if x[i] == y[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let mut push = |kind, left, right, text: &str| {
        out.push(DiffLine {
            kind,
            left,
            right,
            text: text.chars().take(2000).collect(),
        })
    };
    for (n, line) in a[..start].iter().enumerate() {
        push("same", Some(n + 1), Some(n + 1), line);
    }
    let (mut i, mut j) = (0, 0);
    while i < x.len() || j < y.len() {
        if i < x.len() && j < y.len() && x[i] == y[j] {
            push("same", Some(start + i + 1), Some(start + j + 1), x[i]);
            i += 1;
            j += 1;
        } else if j < y.len()
            && (i == x.len() || table[i * width + j + 1] >= table[(i + 1) * width + j])
        {
            push("right", None, Some(start + j + 1), y[j]);
            j += 1;
        } else {
            push("left", Some(start + i + 1), None, x[i]);
            i += 1;
        }
    }
    for n in 0..end {
        push(
            "same",
            Some(a.len() - end + n + 1),
            Some(b.len() - end + n + 1),
            a[a.len() - end + n],
        );
    }
    Ok(out)
}
