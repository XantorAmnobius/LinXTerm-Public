//! Sending a polling report's alerts beyond this computer: an email through an SMTP server, or a
//! JSON POST to a webhook. A report keeps where to send, never a password: an email account's
//! password and a webhook's address, which often carries a token, are in the system's credential
//! store. Adding or changing a destination needs the master password, as it sends what the
//! systems report somewhere else. Mail and webhooks go encrypted; plain only to this computer.
use crate::reports::Alert;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

pub const MOST_DESTINATIONS: usize = 5;
pub const MOST_RECIPIENTS: usize = 10;
const WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    /// Plain first, then encrypted before signing in or sending (port 587, usually).
    Starttls,
    /// Encrypted from the start (port 465, usually).
    Tls,
    /// Not encrypted: only to a server on this computer.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Destination {
    Email {
        id: String,
        server: String,
        port: u16,
        security: Security,
        from: String,
        to: Vec<String>,
        /// Signs in with this account, whose password is in the credential store.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user: Option<String>,
    },
    /// The address is in the credential store; the host is kept to show.
    Webhook { id: String, host: String },
}

impl Destination {
    pub fn id(&self) -> &str {
        match self {
            Self::Email { id, .. } | Self::Webhook { id, .. } => id,
        }
    }
    /// What the window shows for it.
    pub fn label(&self) -> String {
        match self {
            Self::Email { to, server, .. } => format!("Email to {} via {server}", to.join(", ")),
            Self::Webhook { host, .. } => format!("Webhook at {host}"),
        }
    }
    /// The credential store's name for its secret: the account's password or the webhook's
    /// address.
    pub fn secret_key(&self) -> String {
        match self {
            Self::Email { id, .. } => format!("linxterm-report-email:{id}"),
            Self::Webhook { id, .. } => format!("linxterm-report-webhook:{id}"),
        }
    }
    /// Whether sending needs a secret from the store.
    pub fn needs_secret(&self) -> bool {
        matches!(
            self,
            Self::Webhook { .. } | Self::Email { user: Some(_), .. }
        )
    }
    pub fn validate(&self) -> Result<(), String> {
        let id = self.id();
        if id.is_empty()
            || id.len() > 40
            || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("A destination needs a short identifier.".into());
        }
        match self {
            Self::Email {
                server,
                port,
                security,
                from,
                to,
                user,
                ..
            } => {
                host_ok(server)?;
                if *port == 0 {
                    return Err("Give the mail server's port.".into());
                }
                if *security == Security::None && !loopback(server) {
                    return Err("Mail goes encrypted, with STARTTLS or TLS; plain only to a server on this computer.".into());
                }
                address_ok(from)?;
                if to.is_empty() || to.len() > MOST_RECIPIENTS {
                    return Err(format!("Send to from 1 to {MOST_RECIPIENTS} addresses."));
                }
                for a in to {
                    address_ok(a)?;
                }
                if let Some(user) = user {
                    if user.is_empty()
                        || user.chars().count() > 128
                        || user.chars().any(char::is_control)
                    {
                        return Err("The mail account's name is not valid.".into());
                    }
                }
                Ok(())
            }
            Self::Webhook { host, .. } => host_ok(host),
        }
    }
}

fn loopback(host: &str) -> bool {
    matches!(
        host.trim_start_matches('[').trim_end_matches(']'),
        "localhost" | "127.0.0.1" | "::1"
    )
}

fn host_ok(host: &str) -> Result<(), String> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if bare.is_empty()
        || bare.len() > 253
        || !bare
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:_".contains(c))
    {
        return Err(format!("“{}” is not a server name.", printable(host, 80)));
    }
    Ok(())
}

/// An address as name@domain, with nothing that could start another mail header or command.
pub fn address_ok(address: &str) -> Result<(), String> {
    let bad = |c: char| c.is_control() || c.is_whitespace() || "<>,;:\"()[]\\".contains(c);
    match address.split_once('@') {
        Some((local, domain))
            if !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && address.len() <= 254
                && !address.chars().any(bad)
                && host_ok(domain).is_ok() =>
        {
            Ok(())
        }
        _ => Err(format!(
            "“{}” is not an email address.",
            printable(address, 80)
        )),
    }
}

/// Text from elsewhere, shown in at most `most` characters without control characters.
fn printable(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

/// A webhook's address taken apart: whether encrypted, the host, the port and the path.
pub fn parse_webhook(url: &str) -> Result<(bool, String, u16, String), String> {
    let url = url.trim();
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("A webhook's address starts with https://.".into());
    };
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The webhook's address is not valid.".into());
    }
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], rest[at..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.contains('@') {
        return Err("Put a webhook's token in its path, not before the host.".into());
    }
    let (host, port) = if let Some(end) = authority.strip_prefix('[').and_then(|a| a.find(']')) {
        let host = &authority[1..end + 1];
        let port = authority[end + 2..].strip_prefix(':');
        (host.to_string(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (authority.to_string(), None),
        }
    };
    let port = match port {
        Some(p) => p
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("The webhook's port is not valid.")?,
        None if secure => 443,
        None => 80,
    };
    host_ok(&host)?;
    if !secure && !loopback(&host) {
        return Err("A webhook goes over https://; http:// only to this computer.".into());
    }
    Ok((secure, host, port, path))
}

/// The alerts of one report, as they are sent.
pub struct Outgoing<'a> {
    pub report: &'a str,
    pub alerts: &'a [Alert],
    /// A test sends no alerts and says so.
    pub test: bool,
}

impl Outgoing<'_> {
    pub fn subject(&self) -> String {
        if self.test {
            return format!("LinXTerm test: {}", self.report);
        }
        match self.alerts {
            [one] => format!("LinXTerm alert: {} on {}", one.subject(), one.system),
            many => format!("LinXTerm: {} alerts in {}", many.len(), self.report),
        }
    }
    pub fn text(&self) -> String {
        if self.test {
            return format!(
                "This is a test from LinXTerm's report “{}”. Its alerts will be sent here.\n",
                self.report
            );
        }
        let mut text = format!("Report: {}\n\n", self.report);
        for a in self.alerts {
            text.push_str(&format!(
                "{}: {} since {}\n",
                a.system,
                a.text,
                time(a.since)
            ));
        }
        text.push_str("\nSent by LinXTerm. The values are what the systems reported.\n");
        text
    }
    pub fn json(&self) -> String {
        serde_json::json!({
            "source": "LinXTerm",
            "report": self.report,
            "test": self.test,
            "text": self.text(),
            "alerts": self.alerts,
        })
        .to_string()
    }
}

/// Seconds since 1970 as the time in UTC, 2026-11-14 09:30:00 UTC.
fn time(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let (y, m, d) = crate::approvals::civil_from_days(days);
    let s = seconds % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

/// The mail Date header's form: Sat, 14 Nov 2026 09:30:00 +0000.
fn mail_date(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let (y, m, d) = crate::approvals::civil_from_days(days);
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days.rem_euclid(7)) as usize];
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][m as usize - 1];
    let s = seconds % 86_400;
    format!(
        "{weekday}, {d} {month} {y} {:02}:{:02}:{:02} +0000",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

pub fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(SET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The mail itself: headers and a plain UTF-8 body, lines ending CRLF, dots doubled at line starts.
pub fn mail(from: &str, to: &[String], subject: &str, body: &str, now: u64, id: &str) -> String {
    let subject = format!("=?UTF-8?B?{}?=", base64(subject.as_bytes()));
    let domain = from
        .rsplit_once('@')
        .map(|(_, d)| d)
        .unwrap_or("linxterm.invalid");
    let mut text = format!(
        "From: LinXTerm <{from}>\r\nTo: {}\r\nSubject: {subject}\r\nDate: {}\r\nMessage-ID: <{id}.{now}@{domain}>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\nAuto-Submitted: auto-generated\r\n\r\n",
        to.join(", "),
        mail_date(now)
    );
    for line in body.replace("\r\n", "\n").split('\n') {
        if line.starts_with('.') {
            text.push('.');
        }
        text.push_str(line);
        text.push_str("\r\n");
    }
    text
}

/// Where trust comes from: the system's certificates, and one more when it is given.
fn tls(extra_root: Option<&[u8]>) -> Result<Arc<ClientConfig>, String> {
    let provider = crate::web_fetch::tls_provider();
    let mut roots = RootCertStore::empty();
    let (_added, _ignored) =
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    if let Some(der) = extra_root {
        roots
            .add(CertificateDer::from(der.to_vec()))
            .map_err(|e| format!("The extra certificate is not valid: {e}"))?;
    }
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

fn connect(host: &str, port: u16) -> Result<TcpStream, String> {
    let stream = crate::reach::connect(host, port, WAIT)?;
    stream
        .set_read_timeout(Some(WAIT))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(WAIT))
        .map_err(|e| e.to_string())?;
    Ok(stream)
}

enum Conn {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Conn {
    fn secure(tcp: TcpStream, host: &str, config: Arc<ClientConfig>) -> Result<Self, String> {
        let name = ServerName::try_from(
            host.trim_start_matches('[')
                .trim_end_matches(']')
                .to_string(),
        )
        .map_err(|_| format!("“{}” is not a server name.", printable(host, 80)))?;
        let connection = ClientConnection::new(config, name).map_err(|e| e.to_string())?;
        let mut stream = StreamOwned::new(connection, tcp);
        // The handshake now, so that a certificate the system does not trust is named as such.
        while stream.conn.is_handshaking() {
            stream
                .conn
                .complete_io(&mut stream.sock)
                .map_err(|e| format!("The encrypted connection to {host} failed: {e}"))?;
        }
        Ok(Self::Tls(Box::new(stream)))
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(s) => s.flush(),
        }
    }
}

/// One line, without its CRLF, of at most 1000 bytes.
fn line(conn: &mut Conn) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut one = [0u8];
    loop {
        match conn.read(&mut one) {
            Ok(0) => return Err("The server closed the connection.".into()),
            Ok(_) if one[0] == b'\n' => break,
            Ok(_) if bytes.len() < 1000 => bytes.push(one[0]),
            Ok(_) => {}
            Err(e) => return Err(format!("The server did not answer: {e}")),
        }
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// An SMTP reply: its code and its lines.
fn reply(conn: &mut Conn) -> Result<(u16, Vec<String>), String> {
    let mut lines = Vec::new();
    for _ in 0..100 {
        let text = line(conn)?;
        let code = text
            .get(..3)
            .and_then(|c| c.parse::<u16>().ok())
            .ok_or_else(|| format!("The server answered “{}”.", printable(&text, 200)))?;
        let more = text.as_bytes().get(3) == Some(&b'-');
        lines.push(text.get(4..).unwrap_or("").to_string());
        if !more {
            return Ok((code, lines));
        }
    }
    Err("The server's answer was too long.".into())
}

fn expect(conn: &mut Conn, wanted: &[u16], doing: &str) -> Result<Vec<String>, String> {
    let (code, lines) = reply(conn)?;
    if wanted.contains(&code) {
        Ok(lines)
    } else {
        Err(format!(
            "The mail server refused {doing}: {code} {}",
            printable(&lines.join(" "), 200)
        ))
    }
}

fn send(conn: &mut Conn, text: &str) -> Result<(), String> {
    conn.write_all(text.as_bytes())
        .and_then(|_| conn.flush())
        .map_err(|e| format!("Sending to the server failed: {e}"))
}

/// Sends one email: `password` is the account's, where the destination signs in.
pub fn send_email(
    destination: &Destination,
    password: Option<&str>,
    message: &Outgoing,
    now: u64,
    extra_root: Option<&[u8]>,
) -> Result<(), String> {
    let Destination::Email {
        id,
        server,
        port,
        security,
        from,
        to,
        user,
    } = destination
    else {
        return Err("Not an email destination.".into());
    };
    destination.validate()?;
    let tcp = connect(server, *port)?;
    let mut conn = match security {
        Security::Tls => Conn::secure(tcp, server, tls(extra_root)?)?,
        _ => Conn::Plain(tcp),
    };
    expect(&mut conn, &[220], "the connection")?;
    send(&mut conn, "EHLO linxterm\r\n")?;
    let mut offered = expect(&mut conn, &[250], "the greeting")?;
    if *security == Security::Starttls {
        if !offered.iter().any(|l| l.eq_ignore_ascii_case("STARTTLS")) {
            return Err(format!(
                "{server} does not offer STARTTLS, so the mail would go unencrypted."
            ));
        }
        send(&mut conn, "STARTTLS\r\n")?;
        expect(&mut conn, &[220], "STARTTLS")?;
        let Conn::Plain(tcp) = conn else {
            unreachable!()
        };
        conn = Conn::secure(tcp, server, tls(extra_root)?)?;
        send(&mut conn, "EHLO linxterm\r\n")?;
        offered = expect(&mut conn, &[250], "the greeting")?;
    }
    if let Some(user) = user {
        let password =
            password.ok_or("The mail account's password is not in the credential store.")?;
        let auth = offered
            .iter()
            .find_map(|l| {
                l.to_ascii_uppercase()
                    .strip_prefix("AUTH")
                    .map(|m| m.split([' ', '=']).map(str::to_string).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        if auth.iter().any(|m| m == "PLAIN") {
            let token = zeroize::Zeroizing::new(base64(format!("\0{user}\0{password}").as_bytes()));
            send(&mut conn, &format!("AUTH PLAIN {}\r\n", token.as_str()))?;
        } else if auth.iter().any(|m| m == "LOGIN") {
            send(&mut conn, "AUTH LOGIN\r\n")?;
            expect(&mut conn, &[334], "signing in")?;
            send(&mut conn, &format!("{}\r\n", base64(user.as_bytes())))?;
            expect(&mut conn, &[334], "signing in")?;
            let token = zeroize::Zeroizing::new(base64(password.as_bytes()));
            send(&mut conn, &format!("{}\r\n", token.as_str()))?;
        } else {
            return Err(format!(
                "{server} offers no sign-in LinXTerm knows (PLAIN or LOGIN)."
            ));
        }
        expect(&mut conn, &[235], "the sign-in")?;
    }
    send(&mut conn, &format!("MAIL FROM:<{from}>\r\n"))?;
    expect(&mut conn, &[250], "the sender")?;
    for address in to {
        send(&mut conn, &format!("RCPT TO:<{address}>\r\n"))?;
        expect(&mut conn, &[250, 251], &format!("the address {address}"))?;
    }
    send(&mut conn, "DATA\r\n")?;
    expect(&mut conn, &[354], "the message")?;
    send(
        &mut conn,
        &mail(from, to, &message.subject(), &message.text(), now, id),
    )?;
    send(&mut conn, ".\r\n")?;
    expect(&mut conn, &[250], "the message")?;
    let _ = send(&mut conn, "QUIT\r\n");
    Ok(())
}

/// Posts the alerts as JSON to the webhook's address; any 2xx answer is success, and redirects are
/// not followed.
pub fn send_webhook(
    url: &str,
    message: &Outgoing,
    extra_root: Option<&[u8]>,
) -> Result<(), String> {
    let (secure, host, port, path) = parse_webhook(url)?;
    let tcp = connect(&host, port)?;
    let mut conn = if secure {
        Conn::secure(tcp, &host, tls(extra_root)?)?
    } else {
        Conn::Plain(tcp)
    };
    let body = message.json();
    let shown_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let default_port = if secure { 443 } else { 80 };
    let authority = if port == default_port {
        shown_host
    } else {
        format!("{shown_host}:{port}")
    };
    send(
        &mut conn,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: LinXTerm\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )?;
    let status = line(&mut conn)?;
    let code = status
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| format!("The webhook answered “{}”.", printable(&status, 200)))?;
    if (200..300).contains(&code) {
        Ok(())
    } else {
        Err(format!(
            "The webhook at {host} answered {}.",
            printable(&status, 200)
        ))
    }
}
