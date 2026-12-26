//! WireGuard, in LinXTerm's own network stack like the other VPNs: packets go to
//! the peer over UDP through Cloudflare's BoringTun, and this computer's routes do not change. The
//! profile keeps the peer's public key and endpoint and this computer's address inside; this
//! computer's private key (and a preshared key, when there is one) is the VPN's secret, kept in the
//! vault like a password and never in the profile: its first line the private key, its second the
//! preshared key.
use super::globalprotect::Problem;
use super::stack::{Event, StackConfig};
use super::{carry_tunnel, tunnel_up, Inner, Phase, Profile};
use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

/// The peer, and this computer inside the VPN.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    /// The peer's public key, in base64.
    pub public_key: String,
    /// This computer's address inside, such as 10.99.0.2/32.
    pub address: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dns: Vec<Ipv4Addr>,
    /// What goes through the peer, as the configuration names it; shown, since only the SOCKS port's
    /// connections go through the VPN in any case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_ips: Vec<String>,
    /// Seconds between keepalives through firewalls; 0 for none.
    #[serde(default)]
    pub keepalive: u16,
    /// 0 for WireGuard's usual 1420.
    #[serde(default)]
    pub mtu: u16,
}

pub fn decode_key(text: &str) -> Result<[u8; 32], String> {
    let bytes = super::globalprotect::decode_base64(text.trim())
        .ok_or("A WireGuard key is 32 bytes in base64.")?;
    <[u8; 32]>::try_from(bytes.as_slice())
        .map_err(|_| "A WireGuard key is 32 bytes in base64.".to_string())
}

fn encode_key(key: &[u8; 32]) -> String {
    use base64_engine::encode;
    encode(key)
}

/// Base64 for keys, as WireGuard writes them.
mod base64_engine {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    pub fn encode(bytes: &[u8]) -> String {
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
}

/// The address and its prefix: 10.99.0.2/32, or a bare address as /32.
fn address_of(text: &str) -> Result<(Ipv4Addr, u8), String> {
    let (ip, prefix) = text.trim().split_once('/').unwrap_or((text.trim(), "32"));
    let ip: Ipv4Addr = ip
        .parse()
        .map_err(|_| format!("{ip} is not an IPv4 address."))?;
    let prefix: u8 = prefix
        .parse()
        .ok()
        .filter(|p| *p <= 32)
        .ok_or("A prefix is 0 to 32.")?;
    Ok((ip, prefix))
}

impl Peer {
    pub fn validate(&self) -> Result<(), String> {
        decode_key(&self.public_key).map_err(|e| format!("The peer's key: {e}"))?;
        address_of(&self.address).map_err(|e| format!("This computer's address inside: {e}"))?;
        if self.allowed_ips.len() > 64
            || self
                .allowed_ips
                .iter()
                .any(|a| a.len() > 64 || a.chars().any(char::is_control))
        {
            return Err("At most 64 allowed addresses, each a network such as 10.0.0.0/8.".into());
        }
        if self.dns.len() > 8 {
            return Err("At most 8 name servers.".into());
        }
        if self.mtu != 0 && !(576..=9000).contains(&self.mtu) {
            return Err("The MTU is 576 to 9000, or 0 for 1420.".into());
        }
        Ok(())
    }
}

/// The endpoint, host:port.
pub fn parse_endpoint(text: &str) -> Result<(String, u16), String> {
    let text = text.trim();
    let (host, port) = text
        .rsplit_once(':')
        .ok_or("Give the endpoint as host:port, such as vpn.example.com:51820.")?;
    let host = host.trim_matches(['[', ']']);
    if host.is_empty()
        || host.len() > 253
        || host.starts_with('-')
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Give the endpoint's host name or address.".into());
    }
    let port: u16 = port
        .parse()
        .ok()
        .filter(|p| *p > 0)
        .ok_or("The endpoint's port is 1 to 65535.")?;
    Ok((host.to_string(), port))
}

/// A WireGuard configuration file, as `wg-quick` reads it: the profile's peer and endpoint, and
/// the secret (the private key, and the preshared key on a second line) for the vault.
#[derive(Debug)]
pub struct Imported {
    pub endpoint: String,
    pub peer: Peer,
    pub secret: Zeroizing<String>,
}

pub fn read_conf(text: &str) -> Result<Imported, String> {
    let mut section = String::new();
    let mut private = Zeroizing::new(String::new());
    let mut preshared = Zeroizing::new(String::new());
    let mut peer = Peer::default();
    let mut endpoint = String::new();
    let mut peers = 0;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']).to_ascii_lowercase();
            if section == "peer" {
                peers += 1;
            }
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
        let list = || {
            value
                .split(',')
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        match (section.as_str(), name.as_str()) {
            ("interface", "privatekey") => private = Zeroizing::new(value.to_string()),
            ("interface", "address") => {
                peer.address = list()
                    .find(|a| address_of(a).is_ok())
                    .ok_or("The configuration gives no IPv4 address for this computer.")?
            }
            ("interface", "dns") => peer.dns = list().filter_map(|d| d.parse().ok()).collect(),
            ("interface", "mtu") => {
                peer.mtu = value.parse().map_err(|_| "The MTU is not a number.")?
            }
            ("peer", "publickey") => peer.public_key = value.to_string(),
            ("peer", "presharedkey") => preshared = Zeroizing::new(value.to_string()),
            ("peer", "endpoint") => endpoint = value.to_string(),
            ("peer", "allowedips") => peer.allowed_ips = list().collect(),
            ("peer", "persistentkeepalive") => {
                peer.keepalive = value
                    .parse()
                    .map_err(|_| "The keepalive is not a number.")?
            }
            _ => {}
        }
    }
    if peers != 1 {
        return Err("LinXTerm takes a configuration with exactly one peer.".into());
    }
    decode_key(&private).map_err(|e| format!("The private key: {e}"))?;
    if !preshared.is_empty() {
        decode_key(&preshared).map_err(|e| format!("The preshared key: {e}"))?;
    }
    parse_endpoint(&endpoint)?;
    peer.validate()?;
    let secret = if preshared.is_empty() {
        Zeroizing::new(private.to_string())
    } else {
        Zeroizing::new(format!("{}\n{}", private.as_str(), preshared.as_str()))
    };
    Ok(Imported {
        endpoint,
        peer,
        secret,
    })
}

/// This computer's public key, from the secret, for the peer's administrator.
pub fn public_key_of(secret: &str) -> Result<String, String> {
    let private = decode_key(secret.lines().next().unwrap_or(""))?;
    Ok(encode_key(
        PublicKey::from(&StaticSecret::from(private)).as_bytes(),
    ))
}

/// A new private key, for a person setting up a peer.
pub fn new_private_key() -> Result<Zeroizing<String>, String> {
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| e.to_string())?;
    Ok(Zeroizing::new(encode_key(
        &StaticSecret::from(key).to_bytes(),
    )))
}

pub(super) fn run(
    profile: &Profile,
    secret: Zeroizing<String>,
    inner: &Arc<Inner>,
) -> Result<(), Problem> {
    let peer = profile
        .wireguard
        .clone()
        .ok_or("This VPN has no WireGuard peer.".to_string())?;
    let mut lines = secret.lines();
    let private = decode_key(lines.next().unwrap_or(""))
        .map_err(|e| format!("This computer's private key: {e}"))?;
    let preshared = match lines.next().map(str::trim).filter(|l| !l.is_empty()) {
        Some(text) => Some(decode_key(text).map_err(|e| format!("The preshared key: {e}"))?),
        None => None,
    };
    drop(secret);
    let public = decode_key(&peer.public_key)?;
    let (host, port) = parse_endpoint(&profile.address)?;
    let (address, prefix) = address_of(&peer.address)?;
    let endpoint: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("Cannot find {host}: {e}"))?
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| format!("{host} has no IPv4 address."))?;
    let shown = format!("{host}:{port}");
    {
        let mut status = inner.status.lock().unwrap();
        status.gateway = shown.clone();
        status.address = address.to_string();
        status.dns = peer.dns.iter().map(|d| d.to_string()).collect();
        status.routes = peer.allowed_ips.clone();
    }
    inner.set(Phase::SigningIn, format!("Greeting the peer {shown}."));
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(prefix))
    };
    let config = StackConfig {
        address,
        netmask: Ipv4Addr::from(mask),
        mtu: if peer.mtu == 0 { 1420 } else { peer.mtu },
        dns: peer.dns.clone(),
    };
    let keepalive = (peer.keepalive > 0).then_some(peer.keepalive);
    carry_tunnel(
        config,
        profile,
        inner,
        &shown,
        |runtime, events, outbound| {
            let tunn = Tunn::new(
                StaticSecret::from(private),
                PublicKey::from(public),
                preshared,
                keepalive,
                1,
                None,
            );
            runtime.block_on(carry(tunn, endpoint, &shown, events, outbound, inner))
        },
    )
}

const MOST_DATAGRAM: usize = 65536;

async fn carry(
    mut tunn: Tunn,
    endpoint: SocketAddr,
    shown: &str,
    events: &Sender<Event>,
    outbound: &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    inner: &Arc<Inner>,
) -> Result<(), String> {
    let socket = tokio::net::UdpSocket::bind(("0.0.0.0", 0))
        .await
        .map_err(|e| format!("cannot open a UDP port: {e}"))?;
    socket
        .connect(endpoint)
        .await
        .map_err(|e| format!("cannot reach {shown}: {e}"))?;
    let mut out = vec![0u8; MOST_DATAGRAM];
    let mut buffer = vec![0u8; MOST_DATAGRAM];
    if let TunnResult::WriteToNetwork(first) = tunn.format_handshake_initiation(&mut out, false) {
        socket
            .send(first)
            .await
            .map_err(|e| format!("cannot send to {shown}: {e}"))?;
    }
    let started = std::time::Instant::now();
    let mut up = false;
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            packet = outbound.recv() => {
                let Some(packet) = packet else { return Ok(()) };
                match tunn.encapsulate(&packet, &mut out) {
                    TunnResult::WriteToNetwork(datagram) => {
                        socket.send(datagram).await.map_err(|e| format!("cannot send to {shown}: {e}"))?;
                    }
                    TunnResult::Err(e) => return Err(format!("WireGuard refused a packet: {e:?}")),
                    _ => {}
                }
            }
            got = socket.recv(&mut buffer) => {
                let n = got.map_err(|e| format!("{shown} cannot be reached: {e}"))?;
                let mut datagram: &[u8] = &buffer[..n];
                // A handshake answer can free packets that waited for it: taken until there are none.
                loop {
                    match tunn.decapsulate(Some(endpoint.ip()), datagram, &mut out) {
                        TunnResult::WriteToNetwork(reply) => {
                            socket.send(reply).await.map_err(|e| format!("cannot send to {shown}: {e}"))?;
                            datagram = &[];
                            continue;
                        }
                        TunnResult::WriteToTunnelV4(packet, _)
                            if events.send(Event::Packet(packet.to_vec())).is_err() =>
                        {
                            return Ok(());
                        }
                        TunnResult::Err(e) => inner.note(format!("A packet from {shown} was refused: {e:?}")),
                        _ => {}
                    }
                    break;
                }
                if !up && tunn.stats().0.is_some() {
                    up = true;
                    tunnel_up(inner, shown);
                }
            }
            _ = tick.tick() => {
                if inner.stopped() {
                    return Ok(());
                }
                if !up && started.elapsed() > Duration::from_secs(20) {
                    return Err(format!("{shown} did not answer the greeting; check its key, and that this computer's public key is its peer"));
                }
                match tunn.update_timers(&mut out) {
                    TunnResult::WriteToNetwork(datagram) => {
                        socket.send(datagram).await.map_err(|e| format!("cannot send to {shown}: {e}"))?;
                    }
                    TunnResult::Err(boringtun::noise::errors::WireGuardError::ConnectionExpired) => {
                        return Err("the peer stopped answering".into());
                    }
                    _ => {}
                }
            }
        }
    }
}
