//! The GlobalProtect protocol, built into LinXTerm: a portal's sign-in and its list of gateways, a
//! gateway's sign-in and the tunnel's settings, and the tunnel itself, which carries IP packets in
//! small frames over HTTPS. Only the HTTPS tunnel is used, never IPsec, and no host information
//! report is sent. Written from the protocol's observed messages; no other client's code is used.
use super::xml;
use crate::database::tls::{self, Seen};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The client version GlobalProtect gateways expect in sign-in requests.
pub const CLIENT_VERSION: &str = "4100";
/// The app version reported when asking for the tunnel's settings.
pub const APP_VERSION: &str = "6.0.0-0";
pub const USER_AGENT: &str = "PAN GlobalProtect";
const MOST_ANSWER: usize = 1 << 20;
/// The longest header line taken: sign-in tokens come in them.
const MOST_LINE: u64 = 1 << 16;
const MOST_HEADER_LINES: usize = 200;
/// What a tunnel frame starts with.
pub const MAGIC: [u8; 4] = [0x1a, 0x2b, 0x3c, 0x4d];
pub const IPV4: u16 = 0x0800;
pub const HEADER: usize = 16;
/// The tunnel's answer when it opens, before the first frame.
pub const START: &[u8; 12] = b"START_TUNNEL";

/// A portal's or gateway's address: a name or IPv4 address, and a port (443 unless given).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
}

impl Server {
    /// Reads `vpn.example.com`, `vpn.example.com:8443` or `https://vpn.example.com/`.
    pub fn parse(text: &str) -> Result<Server, String> {
        let text = text.trim();
        let rest = text.strip_prefix("https://").unwrap_or(text);
        if rest.contains("://") {
            return Err("Enter the portal's name, or an https address.".into());
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (
                host,
                port.parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or("Enter a port from 1 to 65535 after the colon.")?,
            ),
            None => (authority, 443),
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let good = !host.is_empty()
            && host.len() <= 253
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && !label.starts_with('-')
            });
        if !good {
            return Err(format!(
                "\"{}\" is not a name or IPv4 address.",
                authority
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(80)
                    .collect::<String>()
            ));
        }
        Ok(Server { host, port })
    }
    /// As a person writes it: the name, with the port when it is not 443.
    pub fn shown(&self) -> String {
        if self.port == 443 {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// What went wrong asking a portal or gateway.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The certificate is not trusted by this computer nor accepted by a person.
    Untrusted {
        fingerprint: String,
    },
    Other(String),
}

impl Problem {
    pub fn text(&self, server: &Server) -> String {
        match self {
            Problem::Untrusted { fingerprint } => format!(
                "The certificate of {} is not trusted by this computer ({fingerprint}). Check this fingerprint with whoever runs the VPN before trusting it.",
                server.shown()
            ),
            Problem::Other(text) => text.clone(),
        }
    }
}

impl From<String> for Problem {
    fn from(text: String) -> Self {
        Problem::Other(text)
    }
}

/// Talks HTTPS to a portal or gateway, trusting what this computer trusts and a certificate a
/// person accepted by its fingerprint.
#[derive(Clone)]
pub struct Https {
    config: Arc<rustls::ClientConfig>,
    seen: Arc<Mutex<Seen>>,
    accepted: String,
}

impl Https {
    pub fn new(accepted: &str) -> Result<Https, String> {
        let (config, seen) = tls::accepting_config(accepted)?;
        Ok(Https {
            config: Arc::new(config),
            seen,
            accepted: accepted.to_string(),
        })
    }
    pub fn config(&self) -> Arc<rustls::ClientConfig> {
        self.config.clone()
    }
    /// The certificate last shown, when it was refused.
    fn refused(&self) -> Option<Problem> {
        let seen = self.seen.lock().ok()?.clone();
        (!seen.fingerprint.is_empty() && !seen.trusted && seen.fingerprint != self.accepted)
            .then_some(Problem::Untrusted {
                fingerprint: seen.fingerprint,
            })
    }
    fn connect(
        &self,
        server: &Server,
    ) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, Problem> {
        let target = (server.host.as_str(), server.port)
            .to_socket_addrs()
            .map_err(|e| format!("Cannot find {}: {e}", server.host))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| format!("{} has no IPv4 address.", server.host))?;
        let tcp = TcpStream::connect_timeout(&target, Duration::from_secs(20))
            .map_err(|e| format!("Cannot reach {}: {e}", server.shown()))?;
        tcp.set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(|e| e.to_string())?;
        tcp.set_write_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;
        tcp.set_nodelay(true).ok();
        let name = rustls::pki_types::ServerName::try_from(server.host.clone())
            .map_err(|_| format!("{} is not a name a certificate can carry.", server.host))?;
        let connection =
            rustls::ClientConnection::new(self.config.clone(), name).map_err(|e| e.to_string())?;
        let mut stream = rustls::StreamOwned::new(connection, tcp);
        // The handshake now, so a refused certificate is told apart from other failures.
        while stream.conn.is_handshaking() {
            if let Err(error) = stream.conn.complete_io(&mut stream.sock) {
                return Err(self.refused().unwrap_or_else(|| {
                    Problem::Other(format!(
                        "Cannot talk securely to {}: {error}",
                        server.shown()
                    ))
                }));
            }
        }
        Ok(stream)
    }
    /// POSTs `form` to `path` and returns the status and the answer, at most 1 MiB.
    pub fn post(
        &self,
        server: &Server,
        path: &str,
        form: &[(&str, &str)],
    ) -> Result<(u16, String), Problem> {
        let mut stream = self.connect(server)?;
        // It may carry a password.
        let body = zeroize::Zeroizing::new(encode_form(form));
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {USER_AGENT}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
            server.shown(),
            body.len()
        );
        stream
            .write_all(request.as_bytes())
            .and_then(|_| stream.write_all(body.as_bytes()))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("Cannot ask {}: {e}", server.shown()))?;
        let mut reader = BufReader::new(stream);
        read_answer(&mut reader).map_err(|e| Problem::Other(format!("{}: {e}", server.shown())))
    }
}

/// An answer with its headers, for sign-ins that keep their state in cookies.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Answer {
    /// Each cookie the answer sets, by name, with its value.
    pub fn cookies(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
            .filter_map(|(_, v)| {
                let pair = v.split(';').next()?;
                let (name, value) = pair.split_once('=')?;
                Some((name.trim().to_string(), value.trim().to_string()))
            })
            .collect()
    }
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

impl Https {
    /// Any request, with headers of its own and a body (which may carry a password), and the
    /// answer with its headers, at most 1 MiB.
    pub fn request(
        &self,
        server: &Server,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Answer, Problem> {
        let mut stream = self.connect(server)?;
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
            server.shown()
        );
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        if !body.is_empty() || method == "POST" {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        let head = zeroize::Zeroizing::new(head);
        stream
            .write_all(head.as_bytes())
            .and_then(|_| stream.write_all(body))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("Cannot ask {}: {e}", server.shown()))?;
        let mut reader = BufReader::new(stream);
        read_full_answer(&mut reader)
            .map_err(|e| Problem::Other(format!("{}: {e}", server.shown())))
    }
}

/// One line of an answer's head. A server that never ends its line must not fill the memory.
fn head_line(reader: &mut impl BufRead, line: &mut String) -> Result<(), String> {
    line.clear();
    reader
        .by_ref()
        .take(MOST_LINE)
        .read_line(line)
        .map_err(|e| format!("it stopped answering: {e}"))?;
    if line.len() as u64 >= MOST_LINE && !line.ends_with('\n') {
        return Err("it sent a line that is too long".into());
    }
    Ok(())
}

/// Reads an HTTP answer with its headers.
pub fn read_full_answer(reader: &mut impl BufRead) -> Result<Answer, String> {
    let mut line = String::new();
    head_line(reader, &mut line)?;
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("it did not answer as a web server")?;
    let mut headers = Vec::new();
    for _ in 0..MOST_HEADER_LINES {
        head_line(reader, &mut line)?;
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        if let Some((name, value)) = text.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    // The rest as read_answer reads it, from a head made again of what was taken.
    let mut again = format!("HTTP/1.1 {status} X\r\n");
    for (name, value) in &headers {
        again.push_str(&format!("{name}: {value}\r\n"));
    }
    again.push_str("\r\n");
    let mut joined = std::io::Cursor::new(again.into_bytes()).chain(reader);
    let mut buffered = BufReader::new(&mut joined);
    let (_, body) = read_answer(&mut buffered)?;
    Ok(Answer {
        status,
        headers,
        body,
    })
}

/// Encodes a form as browsers do: letters, digits and `-._~` as they are, spaces as `+`.
pub fn encode_form(form: &[(&str, &str)]) -> String {
    form.iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Reverses [`encode`]; used by the stand-in gateway.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads an HTTP answer: its status and body, by length, in chunks, or to the end.
pub fn read_answer(reader: &mut impl BufRead) -> Result<(u16, String), String> {
    let mut line = String::new();
    head_line(reader, &mut line)?;
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("it did not answer as a web server")?;
    let mut length = None;
    let mut chunked = false;
    for _ in 0..MOST_HEADER_LINES {
        head_line(reader, &mut line)?;
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        if let Some((name, value)) = text.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse::<usize>().ok();
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            head_line(reader, &mut line)?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16)
                .map_err(|_| "it sent a bad chunk")?;
            if size == 0 {
                break;
            }
            if size > MOST_ANSWER - body.len() {
                return Err("the answer is too long".into());
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader
                .read_exact(&mut body[start..])
                .map_err(|e| format!("it stopped answering: {e}"))?;
            head_line(reader, &mut line)?;
        }
    } else if let Some(length) = length {
        if length > MOST_ANSWER {
            return Err("the answer is too long".into());
        }
        body.resize(length, 0);
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("it stopped answering: {e}"))?;
    } else {
        reader
            .take(MOST_ANSWER as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|e| format!("it stopped answering: {e}"))?;
        if body.len() > MOST_ANSWER {
            return Err("the answer is too long".into());
        }
    }
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

/// The client details every request carries.
#[derive(Clone, Debug)]
pub struct Client {
    /// `Windows`, `Linux` or `Mac`, as GlobalProtect names them.
    pub os: String,
    pub os_version: String,
    pub computer: String,
}

impl Client {
    /// For `os` as the profile chooses it, or this computer's own when empty.
    pub fn new(os: &str) -> Client {
        let os = match os {
            "Windows" | "Linux" | "Mac" => os,
            _ if cfg!(windows) => "Windows",
            _ if cfg!(target_os = "macos") => "Mac",
            _ => "Linux",
        };
        let os_version = match os {
            "Windows" => "Microsoft Windows 11 , 64-bit",
            "Mac" => "Apple Mac OS X 14.0",
            _ => "Linux",
        };
        Client {
            os: os.into(),
            os_version: os_version.into(),
            computer: crate::x11::hostname(),
        }
    }
}

/// The web page a portal or gateway signs in through (SAML): an address to open, or a page that
/// sends itself on to the company's sign-in.
#[derive(Clone, Debug, PartialEq)]
pub enum SamlStart {
    Redirect(String),
    Post(String),
}

/// How a portal or gateway asks to be signed in to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prelogin {
    /// It signs in through a web page (SAML), not with a password.
    pub saml: Option<SamlStart>,
    pub user_label: String,
    pub password_label: String,
    pub message: String,
}

pub fn prelogin_form(client: &Client) -> Vec<(&'static str, String)> {
    vec![
        ("tmp", "tmp".into()),
        ("clientVer", CLIENT_VERSION.into()),
        ("clientos", client.os.clone()),
        ("os-version", client.os_version.clone()),
        ("ipv6-support", "no".into()),
        ("default-browser", "0".into()),
        ("cas-support", "yes".into()),
    ]
}

pub fn read_prelogin(body: &str) -> Result<Prelogin, String> {
    let doc = xml::parse(body)?;
    if doc.name != "prelogin-response" {
        return Err("It did not answer as a GlobalProtect portal or gateway.".into());
    }
    let status = doc.text_at(&["status"]).unwrap_or_default();
    if !status.eq_ignore_ascii_case("success") {
        return Err(doc
            .text_at(&["msg"])
            .map(|m| format!("It refused to sign in: {}", clean(&m)))
            .unwrap_or_else(|| "It refused to sign in.".into()));
    }
    Ok(Prelogin {
        saml: read_saml_start(
            doc.text_at(&["saml-auth-method"]).as_deref(),
            doc.text_at(&["saml-request"]).as_deref(),
        )?,
        user_label: doc
            .text_at(&["username-label"])
            .map(|t| clean(&t))
            .unwrap_or_else(|| "User name".into()),
        password_label: doc
            .text_at(&["password-label"])
            .map(|t| clean(&t))
            .unwrap_or_else(|| "Password".into()),
        message: doc
            .text_at(&["authentication-message"])
            .map(|t| clean(&t))
            .unwrap_or_default(),
    })
}

/// Reads base64, as a portal sends its sign-in page: spaces and line breaks are left out, and the
/// padding may be missing.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0u32);
    for b in text.bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

/// The most of a sign-in page a portal may send, as it arrives in its prelogin answer.
const MOST_SAML_PAGE: usize = 256 * 1024;

fn read_saml_start(
    method: Option<&str>,
    request: Option<&str>,
) -> Result<Option<SamlStart>, String> {
    let (method, request) = (method.unwrap_or("").trim(), request.unwrap_or("").trim());
    if method.is_empty() && request.is_empty() {
        return Ok(None);
    }
    let page = decode_base64(request)
        .filter(|p| !p.is_empty() && p.len() <= MOST_SAML_PAGE)
        .and_then(|p| String::from_utf8(p).ok())
        .ok_or("It signs in through a web page but did not say which.")?;
    if method.eq_ignore_ascii_case("POST") {
        Ok(Some(SamlStart::Post(page)))
    } else if method.eq_ignore_ascii_case("REDIRECT") || method.is_empty() {
        let url = page.trim().to_string();
        let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
        if !(scheme == "https" || scheme == "http") || url.chars().any(char::is_control) {
            return Err("Its web sign-in page has an address LinXTerm does not open.".into());
        }
        Ok(Some(SamlStart::Redirect(url)))
    } else {
        Err(format!(
            "It signs in through a web page in a way LinXTerm does not know (\"{}\").",
            clean(method).chars().take(40).collect::<String>()
        ))
    }
}

/// What a portal's or gateway's own page says when its web sign-in has finished.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SamlResult {
    pub user: String,
    /// Signs in once, in place of a password.
    pub prelogin_cookie: String,
    /// Some portals give their own cookie instead.
    pub user_cookie: String,
}

/// The text of `<tag>…</tag>`, as GlobalProtect writes it inside a comment of its last page.
fn marker(page: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let at = page.find(&open)? + open.len();
    let end = page[at..].find(&format!("</{tag}>"))?;
    Some(page[at..at + end].trim().to_string())
}

/// Reads the page a web sign-in ends on: nothing while the page is still the company's.
pub fn read_saml_result(page: &str) -> Result<Option<SamlResult>, String> {
    let Some(status) = marker(page, "saml-auth-status") else {
        return Ok(None);
    };
    if status != "1" {
        return Err("The web sign-in did not succeed.".into());
    }
    let cookie = |tag: &str| -> Result<String, String> {
        let value = marker(page, tag).unwrap_or_default();
        let value = if value == "empty" {
            String::new()
        } else {
            value
        };
        if value.len() > 4096 || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("The web sign-in gave a cookie LinXTerm cannot use.".into());
        }
        Ok(value)
    };
    let result = SamlResult {
        user: marker(page, "saml-username")
            .map(|u| clean(&u))
            .unwrap_or_default()
            .chars()
            .take(128)
            .collect(),
        prelogin_cookie: cookie("prelogin-cookie")?,
        user_cookie: cookie("portal-userauthcookie")?,
    };
    if result.user.is_empty() {
        return Err("The web sign-in did not say who signed in.".into());
    }
    if result.prelogin_cookie.is_empty() && result.user_cookie.is_empty() {
        return Err("The web sign-in gave no cookie to sign in with.".into());
    }
    Ok(Some(result))
}

/// Whether a page is the portal's or gateway's own, whose word on a web sign-in is taken: on its
/// host, over https, or plain http on this computer alone.
pub fn saml_page_is_from(address: &str, server: &Server) -> bool {
    let Some((scheme, rest)) = address.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => authority,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let local = host == "127.0.0.1" || host == "localhost";
    host == server.host
        && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") && local)
}

/// Text from the server as it may be shown: no control characters, at most 300 characters.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

/// The sign-in form for a portal's configuration or a gateway's login. `password` may be a
/// one-time code answering a challenge, with `input` from that challenge.
pub struct SignIn<'a> {
    pub user: &'a str,
    pub password: &'a str,
    pub input: &'a str,
    pub user_cookie: &'a str,
    pub prelogon_cookie: &'a str,
    /// From a web sign-in, in place of the password.
    pub prelogin_cookie: &'a str,
    pub server: &'a Server,
}

pub fn sign_in_form(client: &Client, s: &SignIn) -> Vec<(&'static str, String)> {
    vec![
        ("prot", "https:".into()),
        ("server", s.server.host.clone()),
        ("inputStr", s.input.into()),
        ("jnlpReady", "jnlpReady".into()),
        ("user", s.user.into()),
        ("passwd", s.password.into()),
        ("computer", client.computer.clone()),
        ("ok", "Login".into()),
        ("direct", "yes".into()),
        ("clientVer", CLIENT_VERSION.into()),
        ("os-version", client.os_version.clone()),
        ("clientos", client.os.clone()),
        ("portal-userauthcookie", s.user_cookie.into()),
        ("portal-prelogonuserauthcookie", s.prelogon_cookie.into()),
        ("prelogin-cookie", s.prelogin_cookie.into()),
        ("ipv6-support", "no".into()),
    ]
}

/// A gateway the portal offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Gateway {
    pub address: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortalConfig {
    pub gateways: Vec<Gateway>,
    pub user_cookie: String,
    pub prelogon_cookie: String,
}

pub fn read_portal_config(body: &str) -> Result<PortalConfig, String> {
    let doc = xml::parse(body)?;
    if doc.name != "policy" {
        return Err("The portal did not answer with its configuration.".into());
    }
    let mut gateways = Vec::new();
    for side in ["external", "internal"] {
        if let Some(list) = doc.path(&["gateways", side, "list"]) {
            for entry in list.children_named("entry") {
                let Some(address) = entry
                    .attribute("name")
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                else {
                    continue;
                };
                if gateways.iter().any(|g: &Gateway| g.address == address) {
                    continue;
                }
                gateways.push(Gateway {
                    address: address.to_string(),
                    name: entry
                        .text_at(&["description"])
                        .map(|t| clean(&t))
                        .unwrap_or_else(|| address.to_string()),
                });
            }
        }
    }
    Ok(PortalConfig {
        gateways,
        user_cookie: doc
            .text_at(&["portal-userauthcookie"])
            .filter(|c| c != "empty")
            .unwrap_or_default(),
        prelogon_cookie: doc
            .text_at(&["portal-prelogonuserauthcookie"])
            .filter(|c| c != "empty")
            .unwrap_or_default(),
    })
}

/// A challenge for a second answer, often a one-time code: its message and the token to send back.
pub fn read_challenge(body: &str) -> Option<(String, String)> {
    let quoted = |key: &str| -> Option<String> {
        let at = body.find(key)? + key.len();
        let rest = body[at..].trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = rest[1..].find(quote)?;
        Some(rest[1..1 + end].to_string())
    };
    let status = quoted("respStatus")?;
    if !status.eq_ignore_ascii_case("challenge") {
        return None;
    }
    let message = quoted("respMsg").map(|m| clean(&m)).unwrap_or_default();
    let input = quoted("inputStr.value").unwrap_or_default();
    Some((
        if message.is_empty() {
            "Enter the code you were sent.".into()
        } else {
            message
        },
        input,
    ))
}

/// Why a request was refused, in words.
pub fn refusal(status: u16, body: &str) -> String {
    let quoted = body
        .find("respMsg")
        .and_then(|i| body[i..].split(['"', '\'']).nth(1))
        .map(clean)
        .filter(|m| !m.is_empty());
    let from_xml = xml::parse(body).ok().and_then(|d| {
        d.find("error")
            .or_else(|| d.find("msg"))
            .map(|e| clean(&e.text))
            .filter(|m| !m.is_empty())
    });
    let plain = || {
        let mut text = String::new();
        let mut in_tag = false;
        for c in body.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        clean(&text)
    };
    let reason = quoted.or(from_xml).unwrap_or_else(plain);
    let reason = if reason.is_empty() {
        "no reason given".to_string()
    } else {
        reason
    };
    if status == 200 {
        format!("Refused: {reason}")
    } else {
        format!("Refused ({status}): {reason}")
    }
}

/// What a gateway's login gives: the cookie for its tunnel, and who it names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Login {
    pub authcookie: String,
    pub portal: String,
    pub user: String,
    pub domain: String,
    pub preferred_ip: String,
    pub password_expires_days: String,
}

pub fn read_login(body: &str) -> Result<Login, String> {
    let doc = xml::parse(body)?;
    if doc.name != "jnlp" {
        return Err("The gateway did not answer its sign-in.".into());
    }
    // By position, empty ones included.
    let arguments: Vec<String> = doc
        .path(&["application-desc"])
        .map(|a| {
            a.children_named("argument")
                .map(|e| e.text.trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    let at = |i: usize| {
        arguments
            .get(i)
            .filter(|t| t.as_str() != "(null)" && t.as_str() != "-1")
            .cloned()
            .unwrap_or_default()
    };
    let login = Login {
        authcookie: at(1),
        portal: at(3),
        user: at(4),
        domain: at(7),
        password_expires_days: at(13),
        preferred_ip: at(15),
    };
    if login.authcookie.is_empty() || !login.authcookie.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("The gateway's sign-in gave no usable cookie.".into());
    }
    if !at(12).is_empty() && at(12) != "tunnel" {
        return Err(format!(
            "The gateway offers a \"{}\" connection, not a tunnel.",
            clean(&at(12))
        ));
    }
    Ok(login)
}

impl Login {
    /// The fields that name this sign-in in later requests.
    pub fn fields(&self, client: &Client) -> Vec<(&'static str, String)> {
        vec![
            ("user", self.user.clone()),
            ("authcookie", self.authcookie.clone()),
            ("portal", self.portal.clone()),
            ("domain", self.domain.clone()),
            ("computer", client.computer.clone()),
            ("preferred-ip", self.preferred_ip.clone()),
        ]
    }
}

pub fn config_form(client: &Client, login: &Login) -> Vec<(&'static str, String)> {
    let mut form = vec![
        ("client-type", "1".to_string()),
        ("protocol-version", "p1".into()),
        ("internal", "no".into()),
        ("app-version", APP_VERSION.into()),
        ("ipv6-support", "no".into()),
        ("clientos", client.os.clone()),
        ("os-version", client.os_version.clone()),
        ("hmac-algo", "sha1,md5,sha256".into()),
        ("enc-algo", "aes-128-cbc,aes-256-cbc".into()),
    ];
    form.extend(login.fields(client));
    form
}

pub fn logout_form(client: &Client, login: &Login) -> Vec<(&'static str, String)> {
    let mut form = login.fields(client);
    form.extend([
        ("clientos", client.os.clone()),
        ("os-version", client.os_version.clone()),
        ("protocol-version", "p1".into()),
    ]);
    form
}

/// The tunnel's settings from the gateway.
#[derive(Clone, Debug, PartialEq)]
pub struct TunnelConfig {
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub mtu: u16,
    pub dns: Vec<Ipv4Addr>,
    pub dns_suffix: Vec<String>,
    pub routes: Vec<String>,
    pub tunnel_path: String,
    /// Seconds the gateway keeps the sign-in.
    pub lifetime: Option<u64>,
}

pub fn read_tunnel_config(body: &str) -> Result<TunnelConfig, String> {
    let doc = xml::parse(body)?;
    if doc.name != "response" {
        return Err("The gateway did not answer with the tunnel's settings.".into());
    }
    if doc
        .attribute("status")
        .is_some_and(|s| s.eq_ignore_ascii_case("error"))
    {
        return Err(refusal(200, body));
    }
    let address: Ipv4Addr = doc
        .text_at(&["ip-address"])
        .and_then(|a| a.parse().ok())
        .ok_or("The gateway gave this computer no IPv4 address in the VPN.")?;
    let netmask = doc
        .text_at(&["netmask"])
        .and_then(|a| a.parse().ok())
        .unwrap_or(Ipv4Addr::new(255, 255, 255, 255));
    let mtu = doc
        .text_at(&["mtu"])
        .and_then(|m| m.parse::<u16>().ok())
        .filter(|m| (576..=9000).contains(m))
        .unwrap_or(1400);
    let tunnel_path = doc
        .text_at(&["ssl-tunnel-url"])
        .unwrap_or_else(|| "/ssl-tunnel-connect.sslvpn".into());
    if !tunnel_path.starts_with('/') || tunnel_path.bytes().any(|b| !b.is_ascii_graphic()) {
        return Err("The gateway gave a bad tunnel address.".into());
    }
    if doc
        .text_at(&["need-tunnel"])
        .is_some_and(|n| n.eq_ignore_ascii_case("no"))
    {
        return Err("The gateway says no tunnel is needed.".into());
    }
    Ok(TunnelConfig {
        address,
        netmask,
        mtu,
        dns: doc
            .members(&["dns"], "member")
            .iter()
            .filter_map(|d| d.parse().ok())
            .take(4)
            .collect(),
        dns_suffix: doc
            .members(&["dns-suffix"], "member")
            .into_iter()
            .map(|s| clean(&s))
            .take(8)
            .collect(),
        routes: doc
            .members(&["access-routes"], "member")
            .into_iter()
            .map(|s| clean(&s))
            .take(500)
            .collect(),
        tunnel_path,
        lifetime: doc.text_at(&["lifetime"]).and_then(|l| l.parse().ok()),
    })
}

/// The request that opens the tunnel; the gateway answers [`START`] with no headers.
pub fn tunnel_request(server: &Server, path: &str, login: &Login) -> String {
    format!(
        "GET {path}?user={}&authcookie={} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {USER_AGENT}\r\n\r\n",
        encode(&login.user),
        encode(&login.authcookie),
        server.shown()
    )
}

/// An IPv4 packet in its frame.
pub fn frame(packet: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + packet.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&IPV4.to_be_bytes());
    out.extend_from_slice(&(packet.len() as u16).to_be_bytes());
    out.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(packet);
    out
}

/// The empty frame either end sends to show it is still there.
pub fn keepalive() -> [u8; HEADER] {
    let mut out = [0u8; HEADER];
    out[..4].copy_from_slice(&MAGIC);
    out
}

/// A frame's kind and how long its packet is.
pub fn read_header(header: &[u8; HEADER]) -> Result<(u16, usize), String> {
    if header[..4] != MAGIC {
        return Err("The tunnel sent something that is not a frame.".into());
    }
    let kind = u16::from_be_bytes([header[4], header[5]]);
    let len = u16::from_be_bytes([header[6], header[7]]) as usize;
    if kind == 0 && len != 0 {
        return Err("The tunnel sent a bad keepalive.".into());
    }
    Ok((kind, len))
}
