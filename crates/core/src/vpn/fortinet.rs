//! FortiGate SSL VPN, as OpenConnect speaks it: a form sign-in that gives a cookie,
//! asking for a one-time code when the server wants one; the tunnel's settings as XML; and a tunnel
//! over TLS carrying PPP, which LinXTerm brings up itself: the link (LCP) and the address inside
//! (IPCP), each frame behind a 6-byte header. DTLS is not used.
use super::globalprotect::{self as gp, Problem, Server};
use super::stack::{Event, StackConfig};
use super::xml;
use super::{ask, carry_tunnel, tunnel_up, Inner, Phase, Profile};
use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

pub const USER_AGENT: &str = "Mozilla/5.0 SV1";
pub const HEADER: usize = 6;
pub const MAGIC: [u8; 2] = [0x50, 0x50];
pub const LCP: u16 = 0xc021;
pub const IPCP: u16 = 0x8021;
pub const IPV4: u16 = 0x0021;
const CONFIGURE_REQUEST: u8 = 1;
const CONFIGURE_ACK: u8 = 2;
const CONFIGURE_NAK: u8 = 3;
const CONFIGURE_REJECT: u8 = 4;
const TERMINATE_REQUEST: u8 = 5;
const TERMINATE_ACK: u8 = 6;
const ECHO_REQUEST: u8 = 9;
const ECHO_REPLY: u8 = 10;
const MAGIC_NUMBER: u8 = 5;
const IP_ADDRESS: u8 = 3;

/// The sign-in's form; a realm only when one is chosen.
pub fn login_form(user: &str, password: &str, realm: &str) -> Zeroizing<String> {
    let mut form = vec![("ajax", "1"), ("username", user), ("credential", password)];
    if !realm.is_empty() {
        form.push(("realm", realm));
    }
    Zeroizing::new(gp::encode_form(&form))
}

/// What the sign-in's answer says: the fields the server wants back with a one-time code, when it
/// asks for one ("ret=2,...,tokeninfo=..."), or none.
pub fn read_login(body: &str) -> Result<Option<Vec<(String, String)>>, String> {
    let fields: Vec<(String, String)> = body
        .trim()
        .split(',')
        .filter_map(|p| {
            p.split_once('=')
                .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        })
        .collect();
    match fields
        .iter()
        .find(|(n, _)| n == "ret")
        .map(|(_, v)| v.as_str())
    {
        Some("1") => Ok(None),
        Some("2") if fields.iter().any(|(n, _)| n == "tokeninfo" || n == "reqid") => {
            Ok(Some(fields))
        }
        _ => Err("the user name or password was refused".into()),
    }
}

/// The one-time code's form, with what the server sent back.
pub fn code_form(
    user: &str,
    realm: &str,
    asked: &[(String, String)],
    code: &str,
) -> Zeroizing<String> {
    let mut form: Vec<(&str, &str)> = vec![
        ("username", user),
        ("realm", realm),
        ("code", code),
        ("code2", ""),
    ];
    for name in ["reqid", "polid", "grp", "portal", "peer", "magic"] {
        if let Some((_, v)) = asked.iter().find(|(n, _)| n == name) {
            form.push((name, v));
        }
    }
    Zeroizing::new(gp::encode_form(&form))
}

/// The tunnel's settings from `/remote/fortisslvpn_xml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub address: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    pub suffix: Vec<String>,
    pub routes: Vec<String>,
}

pub fn read_settings(body: &str) -> Result<Settings, String> {
    let root = xml::parse(body)
        .map_err(|e| format!("the tunnel's settings are not XML it understands: {e}"))?;
    let ipv4 = root
        .find("ipv4")
        .ok_or("the tunnel's settings have no IPv4 part")?;
    Ok(Settings {
        address: ipv4
            .find("assigned-addr")
            .and_then(|a| a.attribute("ipv4"))
            .and_then(|a| a.parse().ok()),
        dns: ipv4
            .children_named("dns")
            .filter_map(|d| d.attribute("ip").and_then(|a| a.parse().ok()))
            .collect(),
        suffix: ipv4
            .children_named("dns-suffix")
            .filter_map(|d| d.attribute("suffix").map(str::to_string))
            .collect(),
        routes: ipv4
            .find("split-tunnel-info")
            .map(|s| {
                s.children_named("addr")
                    .filter_map(|a| {
                        Some(format!("{}/{}", a.attribute("ip")?, a.attribute("mask")?))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// A PPP frame for the tunnel: the header, then the address and control fields, the protocol and
/// the packet.
pub fn frame(protocol: u16, packet: &[u8]) -> Vec<u8> {
    let ppp = 4 + packet.len();
    let mut out = Vec::with_capacity(HEADER + ppp);
    out.extend_from_slice(&((HEADER + ppp) as u16).to_be_bytes());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(ppp as u16).to_be_bytes());
    out.extend_from_slice(&[0xff, 0x03]);
    out.extend_from_slice(&protocol.to_be_bytes());
    out.extend_from_slice(packet);
    out
}

/// The PPP frame's length after the header.
pub fn read_header(header: &[u8; HEADER]) -> Result<usize, String> {
    if header[2..4] != MAGIC {
        return Err("the server sent something other than a tunnel frame".into());
    }
    let total = u16::from_be_bytes([header[0], header[1]]) as usize;
    let ppp = u16::from_be_bytes([header[4], header[5]]) as usize;
    if total != ppp + HEADER {
        return Err("the server sent a frame whose lengths disagree".into());
    }
    Ok(ppp)
}

/// A PPP frame's protocol and packet, with or without its address and control fields.
pub fn read_ppp(frame: &[u8]) -> Option<(u16, &[u8])> {
    let rest = frame.strip_prefix(&[0xff, 0x03]).unwrap_or(frame);
    (rest.len() >= 2).then(|| (u16::from_be_bytes([rest[0], rest[1]]), &rest[2..]))
}

fn control(code: u8, id: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![code, id];
    out.extend_from_slice(&((4 + data.len()) as u16).to_be_bytes());
    out.extend_from_slice(data);
    out
}

/// PPP brought up from this side: LinXTerm asks for the link with a magic number and for the
/// address it was given, agrees to what the server asks, and takes the address the server says.
#[derive(Debug)]
pub struct Ppp {
    pub address: Ipv4Addr,
    magic: [u8; 4],
    next_id: u8,
    lcp_ours: bool,
    lcp_theirs: bool,
    ipcp_ours: bool,
    ipcp_theirs: bool,
    ended: bool,
}

impl Ppp {
    pub fn new(address: Option<Ipv4Addr>) -> Ppp {
        let mut magic = [0u8; 4];
        let _ = getrandom::fill(&mut magic);
        Ppp {
            address: address.unwrap_or(Ipv4Addr::UNSPECIFIED),
            magic,
            next_id: 1,
            lcp_ours: false,
            lcp_theirs: false,
            ipcp_ours: false,
            ipcp_theirs: false,
            ended: false,
        }
    }
    pub fn up(&self) -> bool {
        self.lcp_ours && self.lcp_theirs && self.ipcp_ours && self.ipcp_theirs
    }
    pub fn ended(&self) -> bool {
        self.ended
    }
    fn id(&mut self) -> u8 {
        self.next_id = self.next_id.wrapping_add(1);
        self.next_id
    }
    /// The first frames: asking for the link.
    pub fn start(&mut self) -> Vec<Vec<u8>> {
        let mut option = vec![MAGIC_NUMBER, 6];
        option.extend_from_slice(&self.magic);
        let id = self.id();
        vec![frame(LCP, &control(CONFIGURE_REQUEST, id, &option))]
    }
    fn ask_address(&mut self) -> Vec<u8> {
        let mut option = vec![IP_ADDRESS, 6];
        option.extend_from_slice(&self.address.octets());
        let id = self.id();
        frame(IPCP, &control(CONFIGURE_REQUEST, id, &option))
    }
    /// Takes a control packet; returns what to send back.
    pub fn take(&mut self, protocol: u16, packet: &[u8]) -> Vec<Vec<u8>> {
        if packet.len() < 4 {
            return Vec::new();
        }
        let (code, id) = (packet[0], packet[1]);
        let length = (u16::from_be_bytes([packet[2], packet[3]]) as usize).clamp(4, packet.len());
        let data = &packet[4..length];
        let mut out = Vec::new();
        match (protocol, code) {
            (LCP | IPCP, CONFIGURE_REQUEST) => {
                out.push(frame(protocol, &control(CONFIGURE_ACK, id, data)));
                if protocol == LCP {
                    self.lcp_theirs = true;
                } else {
                    self.ipcp_theirs = true;
                }
            }
            (LCP, CONFIGURE_ACK) => {
                self.lcp_ours = true;
                out.push(self.ask_address());
            }
            (IPCP, CONFIGURE_ACK) => self.ipcp_ours = true,
            (IPCP, CONFIGURE_NAK) => {
                // The server names the address to ask for.
                let mut options = data;
                while options.len() >= 2
                    && options[1] as usize >= 2
                    && options.len() >= options[1] as usize
                {
                    if options[0] == IP_ADDRESS && options[1] == 6 {
                        self.address =
                            Ipv4Addr::new(options[2], options[3], options[4], options[5]);
                    }
                    options = &options[options[1] as usize..];
                }
                out.push(self.ask_address());
            }
            (LCP, CONFIGURE_NAK | CONFIGURE_REJECT) => {
                // Asked again with nothing: a link with every option at its default.
                let id = self.id();
                out.push(frame(LCP, &control(CONFIGURE_REQUEST, id, &[])));
            }
            (LCP, ECHO_REQUEST) => {
                let mut reply = self.magic.to_vec();
                reply.extend_from_slice(data.get(4..).unwrap_or(&[]));
                out.push(frame(LCP, &control(ECHO_REPLY, id, &reply)));
            }
            (LCP, TERMINATE_REQUEST) => {
                self.ended = true;
                out.push(frame(LCP, &control(TERMINATE_ACK, id, &[])));
            }
            _ => {}
        }
        out
    }
    /// Ends the link from this side.
    pub fn terminate(&mut self) -> Vec<u8> {
        let id = self.id();
        frame(LCP, &control(TERMINATE_REQUEST, id, &[]))
    }
    pub fn echo(&mut self) -> Vec<u8> {
        let id = self.id();
        frame(LCP, &control(ECHO_REQUEST, id, &self.magic.clone()))
    }
}

pub(super) fn run(
    profile: &Profile,
    user: &str,
    password: Zeroizing<String>,
    inner: &Arc<Inner>,
    questions: &Receiver<Zeroizing<String>>,
) -> Result<(), Problem> {
    let https = gp::Https::new(&profile.accepted_certificate)?;
    let server = Server::parse(&profile.address)?;
    if user.is_empty() {
        return Err(Problem::Other(
            "Enter the user name to sign in with.".into(),
        ));
    }
    let headers = [
        ("User-Agent", USER_AGENT),
        ("Content-Type", "application/x-www-form-urlencoded"),
    ];
    inner.set(
        Phase::SigningIn,
        format!("Signing in to {} as {user}.", server.shown()),
    );
    let form = login_form(user, &password, &profile.group);
    let mut answer = https.request(
        &server,
        "POST",
        "/remote/logincheck",
        &headers,
        form.as_bytes(),
    )?;
    drop(password);
    let asked = read_login(&answer.body).map_err(|e| format!("{}: {e}", server.shown()))?;
    if let Some(asked) = asked {
        let code = ask(
            inner,
            questions,
            "Enter the one-time code the VPN asks for.",
            true,
        )?;
        let form = code_form(user, &profile.group, &asked, &code);
        answer = https.request(
            &server,
            "POST",
            "/remote/logincheck",
            &headers,
            form.as_bytes(),
        )?;
        read_login(&answer.body)
            .map_err(|_| format!("{} refused the one-time code.", server.shown()))?;
    }
    let cookie = answer
        .cookies()
        .into_iter()
        .find(|(n, v)| n == "SVPNCOOKIE" && !v.is_empty())
        .map(|(_, v)| Zeroizing::new(v))
        .ok_or_else(|| {
            format!(
                "{} signed in without giving the tunnel's cookie.",
                server.shown()
            )
        })?;
    let with_cookie = format!("SVPNCOOKIE={}", cookie.as_str());
    let got = https.request(
        &server,
        "GET",
        "/remote/fortisslvpn_xml",
        &[("User-Agent", USER_AGENT), ("Cookie", &with_cookie)],
        b"",
    )?;
    if got.status != 200 {
        return Err(Problem::Other(format!(
            "{} gave no tunnel settings (HTTP {}).",
            server.shown(),
            got.status
        )));
    }
    let settings = read_settings(&got.body).map_err(|e| format!("{}: {e}", server.shown()))?;
    {
        let mut status = inner.status.lock().unwrap();
        status.gateway = server.shown();
        status.dns = settings.dns.iter().map(|d| d.to_string()).collect();
        status.dns_suffix = settings.suffix.clone();
        status.routes = settings.routes.clone();
    }
    if inner.stopped() {
        return Ok(());
    }
    let request = Zeroizing::new(format!(
        "GET /remote/sslvpn-tunnel HTTP/1.1\r\nHost: {}\r\nUser-Agent: {USER_AGENT}\r\nCookie: {with_cookie}\r\n\r\n",
        server.shown()
    ));
    // The address inside is the one PPP settles, first asked as the settings give it.
    let first = settings.address;
    let address = settings.address.unwrap_or(Ipv4Addr::new(169, 254, 0, 2));
    inner.status.lock().unwrap().address = address.to_string();
    let config = StackConfig {
        address,
        netmask: Ipv4Addr::new(255, 255, 255, 255),
        mtu: 1354,
        dns: settings.dns.clone(),
    };
    carry_tunnel(
        config,
        profile,
        inner,
        &server.shown(),
        |runtime, events, outbound| {
            runtime.block_on(carry(
                &server,
                https.config(),
                &request,
                first,
                events,
                outbound,
                inner,
            ))
        },
    )
}

async fn carry(
    server: &Server,
    config: Arc<rustls::ClientConfig>,
    request: &str,
    address: Option<Ipv4Addr>,
    events: &Sender<Event>,
    outbound: &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    inner: &Arc<Inner>,
) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tls = super::tls_connect(server, config).await?;
    tls.write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    tls.flush().await.map_err(|e| e.to_string())?;
    let (mut reader, mut writer) = tokio::io::split(tls);
    let (frames, mut from_server) = tokio::sync::mpsc::channel::<Vec<u8>>(256);
    let mut reading = tokio::spawn(async move {
        let mut header = [0u8; HEADER];
        loop {
            reader
                .read_exact(&mut header)
                .await
                .map_err(|e| format!("the server closed the tunnel: {e}"))?;
            if &header[..4] == b"HTTP" {
                return Err("the server refused the tunnel; the sign-in may have ended".to_string());
            }
            let len = read_header(&header)?;
            let mut ppp = vec![0u8; len];
            reader
                .read_exact(&mut ppp)
                .await
                .map_err(|e| format!("the server closed the tunnel: {e}"))?;
            if frames.send(ppp).await.is_err() {
                return Ok(());
            }
        }
    });
    let mut ppp = Ppp::new(address);
    for f in ppp.start() {
        writer.write_all(&f).await.map_err(|e| e.to_string())?;
    }
    writer.flush().await.map_err(|e| e.to_string())?;
    let started = std::time::Instant::now();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut last_sent = std::time::Instant::now();
    let mut said_up = false;
    let result = loop {
        tokio::select! {
            got = from_server.recv() => {
                let Some(got) = got else { break Err("the tunnel ended".into()) };
                let Some((protocol, packet)) = read_ppp(&got) else { continue };
                if protocol == IPV4 {
                    if ppp.up() && !packet.is_empty() && events.send(Event::Packet(packet.to_vec())).is_err() {
                        break Ok(());
                    }
                    continue;
                }
                for reply in ppp.take(protocol, packet) {
                    if writer.write_all(&reply).await.is_err() {
                        break;
                    }
                }
                let _ = writer.flush().await;
                if ppp.ended() {
                    break Err("the server ended the link".into());
                }
                if ppp.up() && !said_up {
                    said_up = true;
                    inner.status.lock().unwrap().address = ppp.address.to_string();
                    tunnel_up(inner, &server.shown());
                }
            }
            packet = outbound.recv(), if ppp.up() => {
                let Some(packet) = packet else { break Ok(()) };
                if let Err(e) = async { writer.write_all(&frame(IPV4, &packet)).await?; writer.flush().await }.await {
                    break Err(format!("cannot send into the tunnel: {e}"));
                }
                last_sent = std::time::Instant::now();
            }
            _ = tick.tick() => {
                if inner.stopped() {
                    let _ = writer.write_all(&ppp.terminate()).await;
                    let _ = writer.flush().await;
                    break Ok(());
                }
                if !ppp.up() && started.elapsed() > Duration::from_secs(20) {
                    break Err("the link inside the tunnel did not come up".into());
                }
                if ppp.up() && last_sent.elapsed() >= super::KEEPALIVE {
                    let echo = ppp.echo();
                    if writer.write_all(&echo).await.is_err() || writer.flush().await.is_err() {
                        break Err("cannot send into the tunnel".into());
                    }
                    last_sent = std::time::Instant::now();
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
