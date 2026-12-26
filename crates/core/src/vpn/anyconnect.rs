//! Cisco AnyConnect, as OpenConnect speaks it: an XML sign-in that asks for its
//! fields (a user name, a password, a group, then any second factor) until it hands out a session
//! token, and a tunnel over TLS (CSTP) carrying packets in 8-byte frames. DTLS, the protocol's
//! faster second channel over UDP, is not used: every packet goes over the TLS tunnel, which every
//! AnyConnect server also offers.
use super::globalprotect::{self as gp, Problem, Server};
use super::stack::{Event, StackConfig};
use super::xml::{self, Element};
use super::{ask, carry_tunnel_on, tunnel_up, Inner, Phase, Profile};
use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

pub const VERSION: &str = "4.10.07061";
pub const USER_AGENT: &str = "AnyConnect Linux_64 4.10.07061";
/// A CSTP frame's header: "STF", 1, the length, the kind, 0.
pub const HEADER: usize = 8;
pub const DATA: u8 = 0x00;
pub const DPD_REQUEST: u8 = 0x03;
pub const DPD_RESPONSE: u8 = 0x04;
pub const DISCONNECT: u8 = 0x05;
pub const KEEPALIVE: u8 = 0x07;
pub const TERMINATE: u8 = 0x09;
const MOST_ROUNDS: usize = 6;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The first request, naming the group's address when one is chosen.
pub fn init_request(server: &Server, group: &str) -> String {
    let access = if group.is_empty() {
        format!("https://{}/", server.shown())
    } else {
        format!("https://{}/{}", server.shown(), escape(group))
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config-auth client=\"vpn\" type=\"init\" aggregate-auth-version=\"2\"><version who=\"vpn\">{VERSION}</version><device-id>linux-64</device-id><group-access>{access}</group-access></config-auth>"
    )
}

/// A form the server asked to have filled: its message and inputs, and what to send back with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub message: String,
    pub error: String,
    /// Each input's name and kind (text, password), and its label.
    pub inputs: Vec<(String, String, String)>,
    /// The group list's name and its choices.
    pub groups: Option<(String, Vec<String>)>,
    /// Sent back as it came.
    pub opaque: String,
}

/// What a sign-in answer says: fill in a form, or here is the session's token.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Form(Form),
    Token(String),
}

fn write_element(e: &Element) -> String {
    let attributes: String = e
        .attributes
        .iter()
        .map(|(n, v)| format!(" {n}=\"{}\"", escape(v)))
        .collect();
    let inner: String = e.children.iter().map(write_element).collect();
    format!(
        "<{}{attributes}>{}{inner}</{}>",
        e.name,
        escape(&e.text),
        e.name
    )
}

pub fn read_reply(body: &str) -> Result<Reply, String> {
    let root = xml::parse(body)
        .map_err(|e| format!("the server's answer is not XML it understands: {e}"))?;
    let auth = root.find("config-auth").unwrap_or(&root);
    if let Some(token) = auth.find("session-token") {
        let token = token.text.trim().to_string();
        if token.is_empty()
            || token.len() > 4096
            || token.chars().any(|c| c.is_control() || c == ';')
        {
            return Err("the server gave a session token LinXTerm cannot use".into());
        }
        return Ok(Reply::Token(token));
    }
    let Some(form_element) = auth.find("form") else {
        let error = auth
            .find("error")
            .map(|e| e.text.trim().to_string())
            .unwrap_or_default();
        return Err(if error.is_empty() {
            "the server asked for nothing LinXTerm understands".into()
        } else {
            error
        });
    };
    let mut form = Form {
        message: auth
            .find("message")
            .map(|m| m.text.trim().to_string())
            .unwrap_or_default(),
        error: auth
            .find("error")
            .map(|e| e.text.trim().to_string())
            .unwrap_or_default(),
        opaque: auth.find("opaque").map(write_element).unwrap_or_default(),
        ..Form::default()
    };
    for input in form_element.children_named("input") {
        let name = input.attribute("name").unwrap_or("").to_string();
        let kind = input.attribute("type").unwrap_or("text").to_string();
        if name.is_empty() || kind == "hidden" || kind == "submit" {
            continue;
        }
        let label = input.attribute("label").unwrap_or(&name).to_string();
        form.inputs.push((name, kind, label));
    }
    if let Some(select) = form_element.child("select") {
        let name = select.attribute("name").unwrap_or("group_list").to_string();
        let choices = select
            .children_named("option")
            .map(|o| {
                o.attribute("value")
                    .map(str::to_string)
                    .unwrap_or_else(|| o.text.trim().to_string())
            })
            .filter(|o| !o.is_empty())
            .collect();
        form.groups = Some((name, choices));
    }
    Ok(Reply::Form(form))
}

/// The reply to a form: each input's answer, and the group chosen.
pub fn auth_reply(form: &Form, answers: &[(String, String)], group: &str) -> Zeroizing<String> {
    let fields: String = answers
        .iter()
        .map(|(name, value)| format!("<{name}>{}</{name}>", escape(value)))
        .collect();
    let group = if group.is_empty() {
        String::new()
    } else {
        format!("<group-select>{}</group-select>", escape(group))
    };
    Zeroizing::new(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config-auth client=\"vpn\" type=\"auth-reply\" aggregate-auth-version=\"2\"><version who=\"vpn\">{VERSION}</version><device-id>linux-64</device-id>{}<auth>{fields}</auth>{group}</config-auth>",
        form.opaque
    ))
}

/// The tunnel's request, with the session's token.
pub fn tunnel_request(server: &Server, token: &str) -> Zeroizing<String> {
    Zeroizing::new(format!(
        "CONNECT /CSCOSSLC/tunnel HTTP/1.1\r\nHost: {}\r\nUser-Agent: {USER_AGENT}\r\nCookie: webvpn={token}\r\nX-CSTP-Version: 1\r\nX-CSTP-Hostname: linxterm\r\nX-CSTP-Accept-Encoding: identity\r\nX-CSTP-Base-MTU: 1406\r\nX-CSTP-MTU: 1406\r\nX-CSTP-Address-Type: IPv4\r\nX-CSTP-Full-IPv6-Capability: false\r\n\r\n",
        server.shown()
    ))
}

/// What the tunnel's answer gives: the address inside, the mask, the name servers and the MTU.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunnel {
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub dns: Vec<Ipv4Addr>,
    pub mtu: u16,
    pub routes: Vec<String>,
    pub domain: Vec<String>,
}

pub fn read_tunnel(headers: &[(String, String)]) -> Result<Tunnel, String> {
    let all = |name: &'static str| {
        headers
            .iter()
            .filter(move |(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
    };
    let address = all("X-CSTP-Address")
        .next()
        .and_then(|a| a.parse().ok())
        .ok_or("the server gave no IPv4 address for this computer")?;
    Ok(Tunnel {
        address,
        netmask: all("X-CSTP-Netmask")
            .next()
            .and_then(|a| a.parse().ok())
            .unwrap_or(Ipv4Addr::new(255, 255, 255, 255)),
        dns: all("X-CSTP-DNS").filter_map(|a| a.parse().ok()).collect(),
        mtu: all("X-CSTP-MTU")
            .next()
            .and_then(|m| m.parse().ok())
            .filter(|m| (576..=9000).contains(m))
            .unwrap_or(1400),
        routes: all("X-CSTP-Split-Include").collect(),
        domain: all("X-CSTP-Default-Domain").collect(),
    })
}

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend_from_slice(b"STF\x01");
    out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    out.push(kind);
    out.push(0);
    out.extend_from_slice(payload);
    out
}

pub fn read_header(header: &[u8; HEADER]) -> Result<(u8, usize), String> {
    if &header[..4] != b"STF\x01" {
        return Err("the server sent something other than a tunnel frame".into());
    }
    Ok((
        header[6],
        u16::from_be_bytes([header[4], header[5]]) as usize,
    ))
}

/// Signs in, asking a person what the server's forms ask beyond the user name and password, and
/// carries the tunnel until stopped.
pub(super) fn run(
    profile: &Profile,
    user: &str,
    password: Zeroizing<String>,
    inner: &Arc<Inner>,
    questions: &Receiver<Zeroizing<String>>,
) -> Result<(), Problem> {
    let https = gp::Https::new(&profile.accepted_certificate)?;
    let server = Server::parse(&profile.address)?;
    let headers = [
        ("User-Agent", USER_AGENT),
        ("X-Transcend-Version", "1"),
        ("X-Aggregate-Auth", "1"),
        ("Content-Type", "application/x-www-form-urlencoded"),
    ];
    inner.set(
        Phase::SigningIn,
        format!("Signing in to {} as {user}.", server.shown()),
    );
    let mut answer = https.request(
        &server,
        "POST",
        "/",
        &headers,
        init_request(&server, &profile.group).as_bytes(),
    )?;
    let mut used_password = false;
    let mut token = None;
    for _ in 0..MOST_ROUNDS {
        if answer.status != 200 {
            return Err(Problem::Other(format!(
                "{} refused the sign-in (HTTP {}).",
                server.shown(),
                answer.status
            )));
        }
        let form = match read_reply(&answer.body).map_err(|e| format!("{}: {e}", server.shown()))? {
            Reply::Token(found) => {
                token = Some(Zeroizing::new(found));
                break;
            }
            Reply::Form(form) => form,
        };
        if !form.error.is_empty() && used_password {
            return Err(Problem::Other(format!(
                "{} said: {}",
                server.shown(),
                gp::clean(&form.error)
            )));
        }
        let mut answers = Vec::new();
        for (name, kind, label) in &form.inputs {
            let value: Zeroizing<String> = if name == "username" && !user.is_empty() {
                Zeroizing::new(user.to_string())
            } else if kind == "password" && !used_password && !password.is_empty() {
                used_password = true;
                password.clone()
            } else {
                let text = if form.message.is_empty() {
                    gp::clean(label)
                } else {
                    format!("{} {}", gp::clean(&form.message), gp::clean(label))
                };
                ask(inner, questions, &text, kind == "password")?
            };
            answers.push((name.clone(), value.to_string()));
        }
        let group = match (&form.groups, profile.group.as_str()) {
            (Some((_, choices)), "") => choices.first().cloned().unwrap_or_default(),
            (_, chosen) => chosen.to_string(),
        };
        let reply = auth_reply(&form, &answers, &group);
        answer = https.request(&server, "POST", "/", &headers, reply.as_bytes())?;
    }
    drop(password);
    let token = token.ok_or("The server kept asking without signing in.".to_string())?;
    if inner.stopped() {
        return Ok(());
    }
    let request = tunnel_request(&server, &token);
    // The tunnel's answer gives the addresses, so the first tunnel is opened here and carried as it
    // is: opening another for the packets would be a second session at the gateway. It is opened on
    // the runtime that carries it, which a stream cannot leave.
    let runtime = super::new_runtime()?;
    let (stream, headers) = runtime
        .block_on(open_tunnel(&server, https.config(), &request))
        .map_err(Problem::Other)?;
    let first = read_tunnel(&headers).map_err(|e| format!("{}: {e}", server.shown()))?;
    let mut opened = Some(stream);
    {
        let mut status = inner.status.lock().unwrap();
        status.gateway = server.shown();
        status.address = first.address.to_string();
        status.dns = first.dns.iter().map(|d| d.to_string()).collect();
        status.dns_suffix = first.domain.clone();
        status.routes = first.routes.clone();
    }
    let config = StackConfig {
        address: first.address,
        netmask: first.netmask,
        mtu: first.mtu,
        dns: first.dns.clone(),
    };
    carry_tunnel_on(
        runtime,
        config,
        profile,
        inner,
        &server.shown(),
        |runtime, events, outbound| {
            runtime.block_on(carry(
                &server,
                https.config(),
                &request,
                opened.take(),
                events,
                outbound,
                inner,
            ))
        },
    )
}

type Stream = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

async fn open_tunnel(
    server: &Server,
    config: Arc<rustls::ClientConfig>,
    request: &str,
) -> Result<(Stream, Vec<(String, String)>), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tls = super::tls_connect(server, config).await?;
    tls.write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    tls.flush().await.map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 65536 {
            return Err("the tunnel's answer was too long".into());
        }
        let n = tokio::time::timeout(Duration::from_secs(20), tls.read(&mut byte))
            .await
            .map_err(|_| "the tunnel did not start in time".to_string())?
            .map_err(|e| format!("the tunnel did not start: {e}"))?;
        if n == 0 {
            return Err("the server closed the connection instead of starting the tunnel".into());
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut lines = text.split("\r\n");
    let status = lines.next().unwrap_or("");
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return Err(format!(
            "the server refused the tunnel ({}); the sign-in may have ended",
            gp::clean(status)
        ));
    }
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        .collect();
    Ok((tls, headers))
}

async fn carry(
    server: &Server,
    config: Arc<rustls::ClientConfig>,
    request: &str,
    opened: Option<Stream>,
    events: &Sender<Event>,
    outbound: &mut tokio::sync::mpsc::Receiver<Vec<u8>>,
    inner: &Arc<Inner>,
) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let tls = match opened {
        Some(tls) => tls,
        None => open_tunnel(server, config, request).await?.0,
    };
    tunnel_up(inner, &server.shown());
    let (mut reader, mut writer) = tokio::io::split(tls);
    let (replies, mut to_send) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
    let events = events.clone();
    let mut reading = tokio::spawn(async move {
        let mut header = [0u8; HEADER];
        loop {
            reader
                .read_exact(&mut header)
                .await
                .map_err(|e| format!("the server closed the tunnel: {e}"))?;
            let (kind, len) = read_header(&header)?;
            let mut payload = vec![0u8; len];
            reader
                .read_exact(&mut payload)
                .await
                .map_err(|e| format!("the server closed the tunnel: {e}"))?;
            match kind {
                DPD_REQUEST => {
                    let _ = replies.send(frame(DPD_RESPONSE, &payload)).await;
                }
                DISCONNECT | TERMINATE => return Err("the server ended the tunnel".into()),
                DATA if !payload.is_empty() && events.send(Event::Packet(payload)).is_err() => {
                    return Ok::<(), String>(());
                }
                _ => {}
            }
        }
    });
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut last_sent = std::time::Instant::now();
    let result = loop {
        tokio::select! {
            packet = outbound.recv() => {
                let Some(packet) = packet else { break Ok(()) };
                if let Err(e) = async { writer.write_all(&frame(DATA, &packet)).await?; writer.flush().await }.await {
                    break Err(format!("cannot send into the tunnel: {e}"));
                }
                last_sent = std::time::Instant::now();
            }
            reply = to_send.recv() => {
                if let Some(reply) = reply {
                    if writer.write_all(&reply).await.is_err() || writer.flush().await.is_err() {
                        break Err("cannot answer the server".into());
                    }
                }
            }
            _ = tick.tick() => {
                if inner.stopped() {
                    // Said to the server, so it forgets the session at once.
                    let _ = writer.write_all(&frame(DISCONNECT, b"\xb0")).await;
                    let _ = writer.flush().await;
                    break Ok(());
                }
                if last_sent.elapsed() >= super::KEEPALIVE {
                    if writer.write_all(&frame(KEEPALIVE, &[])).await.is_err() || writer.flush().await.is_err() {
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
