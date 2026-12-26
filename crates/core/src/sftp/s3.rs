//! Amazon S3, and services that speak its protocol, behind the same file connection as SFTP. A small
//! SFTP server inside LinXTerm turns each file operation into S3 requests, so the panel, the transfer
//! queue and agents work as they do for any other connection.
//!
//! S3 has buckets and keys, and no folders: a folder here is a shared key prefix. Creating one writes
//! the usual empty `name/` key. An object appears only when it is complete, so a partial upload
//! never takes the place of a finished one.
use super::ftp::Conn;
use super::*;
use hmac::{Hmac, KeyInit, Mac};
use linxterm_files::server::normalize;
use russh_sftp::protocol::{
    Attrs, Data, File, Handle, Name, OpenFlags, Packet, SftpHandle, Status, Version,
};
use russh_sftp::server::{Handler, StatusReply};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::mpsc::SyncSender;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const SHORT_WAIT: Duration = Duration::from_secs(60);
const LONG_WAIT: Duration = Duration::from_secs(900);
const MOST_BODY: usize = 128 * 1024 * 1024;
const MOST_LINE: u64 = 64 * 1024;
const MOST_HANDLES: usize = 256;
const SMALLEST_READ: usize = 1024 * 1024;
const LARGEST_READ: usize = 8 * 1024 * 1024;
const MOST_ATTEMPTS: usize = 3;
/// Objects a folder rename copies one by one.
const MOST_RENAMED: usize = 10_000;
pub(super) const ABORT_UPLOAD: &str = "abort-upload@linxterm";

/// S3 allows 10,000 parts: small ones first, so that an ordinary upload holds little in memory.
fn part_size(number: u32) -> usize {
    if number <= 1000 {
        16 * 1024 * 1024
    } else {
        64 * 1024 * 1024
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hmac(key: &[u8], text: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes any key");
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// Everything but the unreserved characters is escaped; `/` only when `slash` says so.
fn escape(text: &str, slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            b'/' if !slash => out.push('/'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// AWS Signature Version 4. `headers` are lowercase and sorted, and include every one to be signed.
#[allow(clippy::too_many_arguments)]
fn authorization(
    access: &str,
    secret: &str,
    region: &str,
    method: &str,
    path: &str,
    query: &str,
    headers: &[(String, String)],
    payload: &str,
    date: &str,
) -> String {
    let day = &date[..8];
    let lines: String = headers
        .iter()
        .map(|(name, value)| format!("{name}:{}\n", value.trim()))
        .collect();
    let names = headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{payload}");
    let scope = format!("{day}/{region}/s3/aws4_request");
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{date}\n{scope}\n{}",
        sha256(canonical.as_bytes())
    );
    let mut key = hmac(format!("AWS4{secret}").as_bytes(), day);
    for part in [region, "s3", "aws4_request"] {
        key = hmac(&key, part);
    }
    let signature = hex(&hmac(&key, &to_sign));
    format!(
        "AWS4-HMAC-SHA256 Credential={access}/{scope},SignedHeaders={names},Signature={signature}"
    )
}

fn civil_to_epoch(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    (era * 146097 + of_cycle - 719468) * 86400 + hour * 3600 + minute * 60 + second
}

/// The time a service wrote, or none when it is no date of these times.
fn written_time(date: [i64; 3], time: [i64; 3]) -> Option<u32> {
    let ([year, month, day], [hour, minute, second]) = (date, time);
    if !(1970..=2106).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    u32::try_from(civil_to_epoch(year, month, day, hour, minute, second)).ok()
}

fn epoch_to_amz(seconds: i64) -> String {
    let days = seconds.div_euclid(86400);
    let rest = seconds.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let of_era = z - era * 146097;
    let of_cycle = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146096) / 365;
    let of_year = of_era - (365 * of_cycle + of_cycle / 4 - of_cycle / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = of_cycle + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// `2009-10-12T17:50:30.000Z` as listings have it.
fn parse_iso(text: &str) -> Option<u32> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    written_time(
        [number(0..4)?, number(5..7)?, number(8..10)?],
        [number(11..13)?, number(14..16)?, number(17..19)?],
    )
}

/// `Wed, 21 Oct 2015 07:28:00 GMT` as a Last-Modified header has it.
fn parse_http_date(text: &str) -> Option<u32> {
    let mut parts = text.split_whitespace().skip(1);
    let day = parts.next()?.parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| Some(*name) == parts.clone().next())? as i64
        + 1;
    parts.next();
    let year = parts.next()?.parse().ok()?;
    let mut time = parts.next()?.split(':').map(|v| v.parse::<i64>().ok());
    written_time(
        [year, month, day],
        [time.next()??, time.next()??, time.next()??],
    )
}

fn unescape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let number = entity
            .strip_prefix("#x")
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .or_else(|| entity.strip_prefix('#').and_then(|v| v.parse().ok()));
        match (entity, number.and_then(char::from_u32)) {
            ("amp", _) => out.push('&'),
            ("lt", _) => out.push('<'),
            ("gt", _) => out.push('>'),
            ("quot", _) => out.push('"'),
            ("apos", _) => out.push('\''),
            (_, Some(c)) => out.push(c),
            _ => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Each `<tag>…</tag>` directly findable in `xml`, in order. S3's replies are flat enough for this.
fn elements<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let body = &rest[start + open.len()..];
        let Some(end) = body.find(&close) else { break };
        found.push(&body[..end]);
        rest = &body[end + close.len()..];
    }
    found
}

fn element(xml: &str, tag: &str) -> Option<String> {
    elements(xml, tag).first().map(|v| unescape_xml(v))
}

#[derive(Debug)]
struct Refused {
    status: u16,
    code: String,
    message: String,
}

impl Refused {
    fn local(message: impl Into<String>) -> Self {
        Self {
            status: 0,
            code: String::new(),
            message: message.into(),
        }
    }
    fn text(&self) -> String {
        if self.code.is_empty() {
            self.message.clone()
        } else {
            format!("{}: {}", self.code, self.message)
        }
    }
    fn signature(&self) -> bool {
        matches!(
            self.code.as_str(),
            "InvalidAccessKeyId" | "SignatureDoesNotMatch"
        )
    }
    /// A session token the service did not take: wrong, or past its time.
    fn token(&self) -> bool {
        matches!(
            self.code.as_str(),
            "InvalidToken" | "ExpiredToken" | "TokenRefreshRequired"
        )
    }
    fn reply(&self) -> StatusReply {
        let code = match self.status {
            404 => StatusCode::NoSuchFile,
            403 => StatusCode::PermissionDenied,
            _ => StatusCode::Failure,
        };
        code.with_message(self.text())
    }
}

type Answer<T> = std::result::Result<T, Refused>;

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
    fn refused(&self) -> Refused {
        let xml = String::from_utf8_lossy(&self.body);
        let code = element(&xml, "Code").unwrap_or_else(|| match self.status {
            404 => "NoSuchKey".into(),
            403 => "AccessDenied".into(),
            other => format!("HTTP {other}"),
        });
        let message = element(&xml, "Message").unwrap_or_else(|| "The service refused.".into());
        Refused {
            status: self.status,
            code,
            message,
        }
    }
}

struct Client {
    access: String,
    secret: Zeroizing<String>,
    /// Temporary credentials' session token, sent signed with every request; empty for a lasting key.
    token: Zeroizing<String>,
    region: String,
    host: String,
    port: u16,
    http: bool,
    /// Every connection goes through this, with the password asked for when signing in.
    proxy: Option<crate::proxy::Proxy>,
    proxy_password: Option<Zeroizing<String>>,
    connector: Option<TlsConnector>,
    connections: HashMap<String, BufReader<Conn>>,
    regions: HashMap<String, String>,
    /// Taking back a stopped upload has to get through although the stop is still in force.
    finishing: bool,
    shared: Arc<Shared>,
    log: Option<SyncSender<Vec<u8>>>,
}

fn connector() -> Result<TlsConnector> {
    let provider = crate::web_fetch::tls_provider();
    let mut roots = RootCertStore::empty();
    let (_added, _ignored) =
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

/// One line of a reply; a service that never ends it is not listened to for ever.
async fn read_line(wire: &mut BufReader<Conn>, line: &mut String) -> std::io::Result<usize> {
    let count = wire.take(MOST_LINE).read_line(line).await?;
    if count as u64 == MOST_LINE && !line.ends_with('\n') {
        return Err(std::io::Error::other("The service sent too long a line."));
    }
    Ok(count)
}

impl Client {
    fn note(&self, text: &str) {
        if let Some(log) = &self.log {
            let _ = log.try_send(format!("{text}\r\n").into_bytes());
        }
    }
    fn amazon(&self) -> bool {
        self.host.eq_ignore_ascii_case("amazonaws.com")
            || self.host.to_ascii_lowercase().ends_with(".amazonaws.com")
    }
    fn region_of(&self, bucket: Option<&str>) -> String {
        bucket
            .and_then(|name| self.regions.get(name).cloned())
            .unwrap_or_else(|| self.region.clone())
    }
    /// The host to ask, and the path of `key` there. Amazon wants the bucket in the host name unless
    /// a dot in it would not match the certificate; other services want it in the path.
    fn route(&self, bucket: Option<&str>, key: &str) -> (String, String) {
        let path = escape(key, false);
        let Some(bucket) = bucket else {
            return (self.host.clone(), format!("/{path}"));
        };
        if self.amazon() {
            let region = self.region_of(Some(bucket));
            if bucket.contains('.') {
                (
                    format!("s3.{region}.amazonaws.com"),
                    format!("/{}/{path}", escape(bucket, true)),
                )
            } else {
                (
                    format!("{bucket}.s3.{region}.amazonaws.com"),
                    format!("/{path}"),
                )
            }
        } else {
            (
                self.host.clone(),
                format!("/{}/{path}", escape(bucket, true)),
            )
        }
    }
    async fn open(&self, host: &str) -> Answer<BufReader<Conn>> {
        let bare = host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_string();
        let connect = async {
            match &self.proxy {
                Some(proxy) => {
                    crate::proxy::connect(
                        proxy,
                        &bare,
                        self.port,
                        self.proxy_password.as_ref().map(|p| p.as_str()),
                    )
                    .await
                }
                None => TcpStream::connect((bare.as_str(), self.port))
                    .await
                    .map_err(|error| error.to_string()),
            }
        };
        let stream = tokio::time::timeout(CONNECT_WAIT, connect)
            .await
            .map_err(|_| Refused::local(format!("{host} did not answer in time.")))?
            .map_err(|error| Refused::local(format!("Could not connect to {host}: {error}")))?;
        let _ = stream.set_nodelay(true);
        let conn = match &self.connector {
            None => Conn::Plain(stream),
            Some(connector) => {
                let name = ServerName::try_from(bare.clone()).map_err(|_| {
                    Refused::local(format!(
                        "{host} is not a name a certificate can be checked against."
                    ))
                })?;
                let secure = tokio::time::timeout(CONNECT_WAIT, connector.connect(name, stream))
                    .await
                    .map_err(|_| {
                        Refused::local(format!(
                            "{host} did not finish the secure connection in time."
                        ))
                    })?
                    .map_err(|error| {
                        Refused::local(format!("The secure connection to {host} failed: {error}"))
                    })?;
                Conn::Tls(Box::new(secure))
            }
        };
        Ok(BufReader::new(conn))
    }
    async fn exchange(
        wire: &mut BufReader<Conn>,
        head: &str,
        body: &[u8],
        no_body: bool,
    ) -> std::io::Result<Response> {
        wire.get_mut().write_all(head.as_bytes()).await?;
        if !body.is_empty() {
            wire.get_mut().write_all(body).await?;
        }
        wire.get_mut().flush().await?;
        let mut line = String::new();
        if read_line(wire, &mut line).await? == 0 {
            return Err(std::io::ErrorKind::ConnectionReset.into());
        }
        let status = line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| std::io::Error::other("The service did not answer in HTTP."))?;
        let mut headers = Vec::new();
        loop {
            line.clear();
            if read_line(wire, &mut line).await? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let text = line.trim_end();
            if text.is_empty() {
                break;
            }
            if let Some((name, value)) = text.split_once(':') {
                headers.push((name.trim().to_string(), value.trim().to_string()));
            }
            if headers.len() > 256 {
                return Err(std::io::Error::other("The service sent too many headers."));
            }
        }
        let mut response = Response {
            status,
            headers,
            body: Vec::new(),
        };
        if no_body || status == 204 || status == 304 {
            return Ok(response);
        }
        if response
            .header("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
        {
            loop {
                line.clear();
                read_line(wire, &mut line).await?;
                let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16)
                    .map_err(|_| std::io::Error::other("A bad chunk in the reply."))?;
                if size == 0 {
                    loop {
                        line.clear();
                        if read_line(wire, &mut line).await? == 0 || line.trim().is_empty() {
                            break;
                        }
                    }
                    break;
                }
                if size > MOST_BODY - response.body.len() {
                    return Err(std::io::Error::other("The reply is too large."));
                }
                let start = response.body.len();
                response.body.resize(start + size, 0);
                wire.read_exact(&mut response.body[start..]).await?;
                line.clear();
                read_line(wire, &mut line).await?;
            }
        } else if let Some(length) = response
            .header("content-length")
            .and_then(|v| v.parse::<usize>().ok())
        {
            if length > MOST_BODY {
                return Err(std::io::Error::other("The reply is too large."));
            }
            response.body.resize(length, 0);
            wire.read_exact(&mut response.body).await?;
        } else {
            wire.take(MOST_BODY as u64 + 1)
                .read_to_end(&mut response.body)
                .await?;
            if response.body.len() > MOST_BODY {
                return Err(std::io::Error::other("The reply is too large."));
            }
        }
        Ok(response)
    }
    /// One signed request. A kept connection that has gone stale is opened afresh once, and a bucket
    /// that turns out to live in another region is asked again there.
    async fn call(
        &mut self,
        method: &str,
        bucket: Option<&str>,
        key: &str,
        query: &[(&str, String)],
        extra: &[(String, String)],
        body: &[u8],
    ) -> Answer<Response> {
        let mut moved = false;
        loop {
            let response = self.once(method, bucket, key, query, extra, body).await?;
            if let (false, Some(name)) = (moved, bucket) {
                let elsewhere = response
                    .header("x-amz-bucket-region")
                    .map(str::to_string)
                    .or_else(|| element(&String::from_utf8_lossy(&response.body), "Region"));
                if matches!(response.status, 301 | 307 | 400) {
                    if let Some(region) = elsewhere.filter(|r| *r != self.region_of(bucket)) {
                        self.regions.insert(name.to_string(), region);
                        moved = true;
                        continue;
                    }
                }
            }
            return Ok(response);
        }
    }
    async fn once(
        &mut self,
        method: &str,
        bucket: Option<&str>,
        key: &str,
        query: &[(&str, String)],
        extra: &[(String, String)],
        body: &[u8],
    ) -> Answer<Response> {
        let (host, path) = self.route(bucket, key);
        let region = if bucket.is_none() && self.amazon() {
            "us-east-1".to_string()
        } else {
            self.region_of(bucket)
        };
        let mut pairs: Vec<(String, String)> = query
            .iter()
            .map(|(name, value)| (escape(name, true), escape(value, true)))
            .collect();
        pairs.sort();
        let query_text = pairs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        let default_port = if self.http { 80 } else { 443 };
        let authority = if self.port == default_port {
            host.clone()
        } else {
            format!("{host}:{}", self.port)
        };
        let payload = sha256(body);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| Refused::local(error.to_string()))?
            .as_secs() as i64;
        let date = epoch_to_amz(now);
        let mut headers: Vec<(String, String)> = vec![
            ("host".into(), authority),
            ("x-amz-content-sha256".into(), payload.clone()),
            ("x-amz-date".into(), date.clone()),
        ];
        if !self.token.is_empty() {
            headers.push(("x-amz-security-token".into(), self.token.to_string()));
        }
        headers.extend(
            extra
                .iter()
                .map(|(name, value)| (name.to_ascii_lowercase(), value.clone())),
        );
        headers.sort();
        let signed = authorization(
            &self.access,
            &self.secret,
            &region,
            method,
            &path,
            &query_text,
            &headers,
            &payload,
            &date,
        );
        let target = if query_text.is_empty() {
            path.clone()
        } else {
            format!("{path}?{query_text}")
        };
        let mut head = format!("{method} {target} HTTP/1.1\r\n");
        for (name, value) in &headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "authorization: {signed}\r\ncontent-length: {}\r\n\r\n",
            body.len()
        ));
        let wait = if body.len() > 1024 * 1024 {
            LONG_WAIT
        } else {
            SHORT_WAIT
        };
        let no_body = method == "HEAD";
        for attempt in 0..2 {
            let reused = self.connections.contains_key(&host);
            let mut wire = match self.connections.remove(&host) {
                Some(wire) => wire,
                None => self.open(&host).await?,
            };
            let shared = self.shared.clone();
            let result = tokio::select! { biased;
                _ = async {
                    if self.finishing {
                        std::future::pending::<()>().await
                    } else {
                        shared.cancelled().await
                    }
                } => return Err(Refused::local("Operation cancelled.")),
                value = tokio::time::timeout(wait, Self::exchange(&mut wire, &head, body, no_body)) => value,
            };
            match result {
                Ok(Ok(response)) => {
                    let closing = response
                        .header("connection")
                        .is_some_and(|v| v.eq_ignore_ascii_case("close"));
                    if !closing {
                        self.connections.insert(host, wire);
                    }
                    return Ok(response);
                }
                Ok(Err(_)) if reused && attempt == 0 => continue,
                Ok(Err(error)) => {
                    return Err(Refused::local(format!(
                        "The connection to {host} failed: {error}"
                    )))
                }
                Err(_) => return Err(Refused::local(format!("{host} did not answer in time."))),
            }
        }
        Err(Refused::local("The request could not be sent."))
    }
    async fn checked(
        &mut self,
        method: &str,
        bucket: Option<&str>,
        key: &str,
        query: &[(&str, String)],
        extra: &[(String, String)],
        body: &[u8],
    ) -> Answer<Response> {
        let response = self.call(method, bucket, key, query, extra, body).await?;
        if (200..300).contains(&response.status) {
            Ok(response)
        } else {
            Err(response.refused())
        }
    }
    async fn buckets(&mut self) -> Answer<Vec<File>> {
        let response = self.checked("GET", None, "", &[], &[], b"").await?;
        let xml = String::from_utf8_lossy(&response.body).into_owned();
        Ok(elements(&xml, "Bucket")
            .iter()
            .filter_map(|item| {
                let mut attrs = folder();
                attrs.mtime = element(item, "CreationDate").and_then(|v| parse_iso(&v));
                Some(File::new(element(item, "Name")?, attrs))
            })
            .collect())
    }
    async fn page(
        &mut self,
        bucket: &str,
        prefix: &str,
        token: Option<&str>,
        keys: u32,
    ) -> Answer<(Vec<File>, Option<String>)> {
        let mut query = vec![
            ("list-type", "2".to_string()),
            ("delimiter", "/".to_string()),
            ("max-keys", keys.to_string()),
            ("prefix", prefix.to_string()),
        ];
        if let Some(token) = token {
            query.push(("continuation-token", token.to_string()));
        }
        let response = self
            .checked("GET", Some(bucket), "", &query, &[], b"")
            .await?;
        let xml = String::from_utf8_lossy(&response.body).into_owned();
        let mut files = Vec::new();
        for item in elements(&xml, "CommonPrefixes") {
            if let Some(name) = element(item, "Prefix") {
                let short = name
                    .strip_prefix(prefix)
                    .unwrap_or(&name)
                    .trim_end_matches('/');
                if !short.is_empty() {
                    files.push(File::new(short.to_string(), folder()));
                }
            }
        }
        for item in elements(&xml, "Contents") {
            let Some(name) = element(item, "Key") else {
                continue;
            };
            let short = name.strip_prefix(prefix).unwrap_or(&name);
            // The empty key that stands for the folder itself.
            if short.is_empty() || short.contains('/') {
                continue;
            }
            files.push(File::new(
                short.to_string(),
                object(
                    element(item, "Size")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0),
                    element(item, "LastModified").and_then(|v| parse_iso(&v)),
                ),
            ));
        }
        let next = (element(&xml, "IsTruncated").as_deref() == Some("true"))
            .then(|| element(&xml, "NextContinuationToken"))
            .flatten();
        Ok((files, next))
    }
    /// Every key under a folder, at any depth, including its own empty marker.
    async fn keys(&mut self, bucket: &str, prefix: &str) -> Answer<Vec<String>> {
        let mut keys = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut query = vec![
                ("list-type", "2".to_string()),
                ("max-keys", "1000".to_string()),
                ("prefix", prefix.to_string()),
            ];
            if let Some(token) = &token {
                query.push(("continuation-token", token.clone()));
            }
            let response = self
                .checked("GET", Some(bucket), "", &query, &[], b"")
                .await?;
            let xml = String::from_utf8_lossy(&response.body).into_owned();
            for item in elements(&xml, "Contents") {
                if let Some(key) = element(item, "Key") {
                    keys.push(key);
                }
            }
            if keys.len() > MOST_RENAMED {
                return Err(Refused::local(format!(
                    "This folder holds more than {MOST_RENAMED} objects; S3 renames each one, so rename smaller folders."
                )));
            }
            token = (element(&xml, "IsTruncated").as_deref() == Some("true"))
                .then(|| element(&xml, "NextContinuationToken"))
                .flatten();
            if token.is_none() {
                return Ok(keys);
            }
        }
    }
    /// Whether anything is stored under this folder. `ignore_marker` leaves out its own empty key.
    async fn has_children(
        &mut self,
        bucket: &str,
        prefix: &str,
        ignore_marker: bool,
    ) -> Answer<bool> {
        let query = [
            ("list-type", "2".to_string()),
            ("max-keys", "2".to_string()),
            ("prefix", prefix.to_string()),
        ];
        let response = self
            .checked("GET", Some(bucket), "", &query, &[], b"")
            .await?;
        let xml = String::from_utf8_lossy(&response.body).into_owned();
        Ok(elements(&xml, "Contents")
            .iter()
            .filter_map(|item| element(item, "Key"))
            .any(|key| !ignore_marker || key != prefix))
    }
    async fn head(&mut self, bucket: &str, key: &str) -> Answer<Option<Stored>> {
        let response = self.call("HEAD", Some(bucket), key, &[], &[], b"").await?;
        match response.status {
            200..=299 => Ok(Some(Stored {
                size: response
                    .header("content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0),
                mtime: response.header("last-modified").and_then(parse_http_date),
                tag: response.header("etag").unwrap_or("").to_string(),
            })),
            404 => Ok(None),
            _ => Err(response.refused()),
        }
    }
}

/// What a service says of one object.
struct Stored {
    size: u64,
    mtime: Option<u32>,
    /// Changes when the object does.
    tag: String,
}

fn folder() -> FileAttributes {
    let mut attrs = FileAttributes::empty();
    attrs.set_dir(true);
    attrs.permissions = Some(attrs.permissions.unwrap_or(0) | 0o755);
    attrs
}

fn object(size: u64, mtime: Option<u32>) -> FileAttributes {
    FileAttributes {
        size: Some(size),
        permissions: Some(0o100644),
        mtime,
        atime: mtime,
        ..FileAttributes::empty()
    }
}

struct Upload {
    id: String,
    parts: Vec<(u32, String)>,
}

enum Opened {
    Buckets(Vec<File>),
    Folder {
        bucket: String,
        prefix: String,
        waiting: Vec<File>,
        token: Option<String>,
        done: bool,
    },
    Reader {
        bucket: String,
        key: String,
        size: u64,
        mtime: Option<u32>,
        tag: String,
        from: u64,
        cache: Vec<u8>,
        span: usize,
    },
    Writer {
        bucket: String,
        key: String,
        buffer: Vec<u8>,
        written: u64,
        upload: Option<Upload>,
    },
}

struct Service {
    client: Client,
    bucket: String,
    handles: HashMap<SftpHandle, Opened>,
    next: u64,
}

fn done(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

fn no_handle() -> StatusReply {
    StatusCode::Failure.with_message("No such handle.")
}

impl Service {
    /// The bucket and key a path names; no bucket at the top of an account's list of them.
    fn split(&self, path: &str) -> (Option<String>, String) {
        let full = normalize(path, "/");
        let inside = full.trim_start_matches('/');
        if !self.bucket.is_empty() {
            return (Some(self.bucket.clone()), inside.to_string());
        }
        match inside.split_once('/') {
            _ if inside.is_empty() => (None, String::new()),
            Some((bucket, key)) => (Some(bucket.to_string()), key.to_string()),
            None => (Some(inside.to_string()), String::new()),
        }
    }
    fn keep(&mut self, opened: Opened) -> std::result::Result<SftpHandle, StatusReply> {
        if self.handles.len() >= MOST_HANDLES {
            return Err(StatusCode::Failure.with_message("Too many open files."));
        }
        self.next += 1;
        let handle = SftpHandle::from(format!("s{}", self.next));
        self.handles.insert(handle.clone(), opened);
        Ok(handle)
    }
    async fn attributes(&mut self, path: &str) -> std::result::Result<FileAttributes, StatusReply> {
        let (bucket, key) = self.split(path);
        let Some(bucket) = bucket else {
            return Ok(folder());
        };
        if key.is_empty() {
            return Ok(folder());
        }
        if let Some(stored) = self
            .client
            .head(&bucket, &key)
            .await
            .map_err(|e| e.reply())?
        {
            return Ok(object(stored.size, stored.mtime));
        }
        if self
            .client
            .has_children(&bucket, &format!("{key}/"), false)
            .await
            .map_err(|e| e.reply())?
        {
            return Ok(folder());
        }
        Err(StatusCode::NoSuchFile.with_message("No such object."))
    }
    async fn send_part(
        &mut self,
        handle: &SftpHandle,
        last: bool,
    ) -> std::result::Result<(), StatusReply> {
        let Some(Opened::Writer {
            bucket,
            key,
            buffer,
            upload,
            ..
        }) = self.handles.get_mut(handle)
        else {
            return Err(no_handle());
        };
        let (bucket, key) = (bucket.clone(), key.clone());
        let body = std::mem::take(buffer);
        let known = upload.as_ref().map(|u| (u.id.clone(), u.parts.clone()));
        let (id, mut parts) = match known {
            Some(known) => known,
            None => {
                let response = self
                    .client
                    .checked(
                        "POST",
                        Some(&bucket),
                        &key,
                        &[("uploads", String::new())],
                        &[],
                        b"",
                    )
                    .await
                    .map_err(|e| e.reply())?;
                let xml = String::from_utf8_lossy(&response.body).into_owned();
                let id = element(&xml, "UploadId").ok_or_else(|| {
                    StatusCode::Failure.with_message("The service did not start the upload.")
                })?;
                // Kept at once, so that a stop from here on can take it back.
                if let Some(Opened::Writer { upload, .. }) = self.handles.get_mut(handle) {
                    *upload = Some(Upload {
                        id: id.clone(),
                        parts: Vec::new(),
                    });
                }
                (id, Vec::new())
            }
        };
        if !body.is_empty() || parts.is_empty() {
            let number = parts.len() as u32 + 1;
            if number > 10_000 {
                return Err(
                    StatusCode::Failure.with_message("This file is too large for one S3 upload.")
                );
            }
            let response = self
                .client
                .checked(
                    "PUT",
                    Some(&bucket),
                    &key,
                    &[("partNumber", number.to_string()), ("uploadId", id.clone())],
                    &[],
                    &body,
                )
                .await
                .map_err(|e| e.reply())?;
            let tag = response
                .header("etag")
                .ok_or_else(|| {
                    StatusCode::Failure.with_message("The service did not confirm a part.")
                })?
                .to_string();
            parts.push((number, tag));
        }
        if last {
            let mut list = String::from("<CompleteMultipartUpload>");
            for (number, tag) in &parts {
                let tag = tag.replace('&', "&amp;").replace('"', "&quot;");
                list.push_str(&format!(
                    "<Part><PartNumber>{number}</PartNumber><ETag>{tag}</ETag></Part>"
                ));
            }
            list.push_str("</CompleteMultipartUpload>");
            let response = self
                .client
                .checked(
                    "POST",
                    Some(&bucket),
                    &key,
                    &[("uploadId", id)],
                    &[],
                    list.as_bytes(),
                )
                .await
                .map_err(|e| e.reply())?;
            // This request can answer 200 and still have failed.
            let xml = String::from_utf8_lossy(&response.body).into_owned();
            if !elements(&xml, "Error").is_empty() {
                return Err(response.refused().reply());
            }
        } else if let Some(Opened::Writer {
            upload: Some(upload),
            ..
        }) = self.handles.get_mut(handle)
        {
            upload.parts = parts;
        }
        Ok(())
    }
    async fn abort(&mut self, opened: Opened) {
        if let Opened::Writer {
            bucket,
            key,
            upload: Some(upload),
            ..
        } = opened
        {
            self.client.finishing = true;
            let _ = self
                .client
                .call(
                    "DELETE",
                    Some(&bucket),
                    &key,
                    &[("uploadId", upload.id)],
                    &[],
                    b"",
                )
                .await;
            self.client.finishing = false;
        }
    }
    async fn move_object(
        &mut self,
        from: &str,
        to: &str,
        replace: bool,
    ) -> std::result::Result<(), StatusReply> {
        let (Some(source), old) = self.split(from) else {
            return Err(StatusCode::OpUnsupported.with_message("Buckets cannot be renamed."));
        };
        let (Some(target), new) = self.split(to) else {
            return Err(StatusCode::OpUnsupported.with_message("Buckets cannot be renamed."));
        };
        if old.is_empty() || new.is_empty() {
            return Err(StatusCode::OpUnsupported.with_message("Buckets cannot be renamed."));
        }
        // Renaming is copying and deleting: onto itself, that would only delete.
        if source == target && old == new {
            return Ok(());
        }
        if self
            .client
            .head(&source, &old)
            .await
            .map_err(|e| e.reply())?
            .is_none()
        {
            let folder = self
                .client
                .has_children(&source, &format!("{old}/"), false)
                .await
                .map_err(|e| e.reply())?;
            return if folder {
                self.move_folder(&source, &old, &target, &new).await
            } else {
                Err(StatusCode::NoSuchFile.with_message("No such object."))
            };
        }
        if !replace
            && self
                .client
                .head(&target, &new)
                .await
                .map_err(|e| e.reply())?
                .is_some()
        {
            return Err(StatusCode::Failure.with_message("An object already has that name."));
        }
        let copy = format!("/{}/{}", escape(&source, true), escape(&old, false));
        let response = self
            .client
            .checked(
                "PUT",
                Some(&target),
                &new,
                &[],
                &[("x-amz-copy-source".to_string(), copy)],
                b"",
            )
            .await
            .map_err(|e| e.reply())?;
        let xml = String::from_utf8_lossy(&response.body).into_owned();
        if !elements(&xml, "Error").is_empty() {
            return Err(response.refused().reply());
        }
        self.client
            .checked("DELETE", Some(&source), &old, &[], &[], b"")
            .await
            .map_err(|e| e.reply())?;
        Ok(())
    }
    /// S3 has no folders, only names with slashes: a folder is renamed by copying every object under it
    /// to the new name, and only when all of them are there, deleting the originals. If a copy fails,
    /// the copies made so far are deleted again and the folder is left as it was.
    async fn move_folder(
        &mut self,
        source: &str,
        old: &str,
        target: &str,
        new: &str,
    ) -> std::result::Result<(), StatusReply> {
        let (from, to) = (format!("{old}/"), format!("{new}/"));
        if source == target && (to.starts_with(&from) || from.starts_with(&to)) {
            return Err(StatusCode::Failure.with_message("A folder cannot be moved into itself."));
        }
        let taken = self
            .client
            .head(target, new)
            .await
            .map_err(|e| e.reply())?
            .is_some()
            || self
                .client
                .has_children(target, &to, false)
                .await
                .map_err(|e| e.reply())?;
        if taken {
            return Err(
                StatusCode::Failure.with_message("A folder or object already has that name.")
            );
        }
        let keys = self
            .client
            .keys(source, &from)
            .await
            .map_err(|e| e.reply())?;
        if keys.iter().any(|key| !key.starts_with(&from)) {
            return Err(StatusCode::Failure.with_message(
                "The service listed objects that are not in this folder, so nothing was renamed.",
            ));
        }
        let mut copied: Vec<String> = Vec::new();
        for key in &keys {
            let destination = format!("{to}{}", &key[from.len()..]);
            let copy = format!("/{}/{}", escape(source, true), escape(key, false));
            let made = match self
                .client
                .checked(
                    "PUT",
                    Some(target),
                    &destination,
                    &[],
                    &[("x-amz-copy-source".to_string(), copy)],
                    b"",
                )
                .await
            {
                Ok(response) => {
                    let xml = String::from_utf8_lossy(&response.body).into_owned();
                    if elements(&xml, "Error").is_empty() {
                        Ok(())
                    } else {
                        Err(response.refused())
                    }
                }
                Err(refused) => Err(refused),
            };
            if let Err(refused) = made {
                // These get through although the person may have stopped the rename.
                self.client.finishing = true;
                let mut left = 0;
                for done in &copied {
                    if self
                        .client
                        .checked("DELETE", Some(target), done, &[], &[], b"")
                        .await
                        .is_err()
                    {
                        left += 1;
                    }
                }
                self.client.finishing = false;
                let state = if left == 0 {
                    "The folder was left as it was.".to_string()
                } else {
                    format!("The folder is as it was, but {left} copies could not be removed from the new name.")
                };
                return Err(StatusCode::Failure.with_message(format!("{} {state}", refused.text())));
            }
            copied.push(destination);
        }
        let mut left = 0;
        for key in &keys {
            if self
                .client
                .checked("DELETE", Some(source), key, &[], &[], b"")
                .await
                .is_err()
            {
                left += 1;
            }
        }
        if left > 0 {
            return Err(StatusCode::Failure.with_message(format!(
                "The folder was copied to its new name, but {left} of its {} objects could not be removed from the old one.",
                keys.len()
            )));
        }
        Ok(())
    }
}

impl Handler for Service {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported.with_message("S3 does not do this.")
    }

    async fn init(
        &mut self,
        version: u32,
        _: HashMap<String, String>,
    ) -> std::result::Result<Version, Self::Error> {
        if version < 3 {
            return Err(StatusCode::OpUnsupported.with_message("SFTP version 3 is required."));
        }
        let mut answer = Version::new();
        answer
            .extensions
            .insert("posix-rename@openssh.com".into(), "1".into());
        Ok(answer)
    }

    async fn realpath(&mut self, id: u32, path: String) -> std::result::Result<Name, Self::Error> {
        Ok(Name {
            id,
            files: vec![File::dummy(normalize(&path, "/"))],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> std::result::Result<Attrs, Self::Error> {
        Ok(Attrs {
            id,
            attrs: self.attributes(&path).await?,
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> std::result::Result<Attrs, Self::Error> {
        Ok(Attrs {
            id,
            attrs: self.attributes(&path).await?,
        })
    }

    async fn fstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
    ) -> std::result::Result<Attrs, Self::Error> {
        let attrs = match self.handles.get(&handle).ok_or_else(no_handle)? {
            Opened::Reader { size, mtime, .. } => object(*size, *mtime),
            Opened::Writer { written, .. } => object(*written, None),
            _ => folder(),
        };
        Ok(Attrs { id, attrs })
    }

    // An object's times and rights are the service's own: there is nothing to set.
    async fn setstat(
        &mut self,
        id: u32,
        _: String,
        _: FileAttributes,
    ) -> std::result::Result<Status, Self::Error> {
        Ok(done(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        _: SftpHandle,
        _: FileAttributes,
    ) -> std::result::Result<Status, Self::Error> {
        Ok(done(id))
    }

    async fn opendir(&mut self, id: u32, path: String) -> std::result::Result<Handle, Self::Error> {
        let (bucket, key) = self.split(&path);
        let opened = match bucket {
            None => Opened::Buckets(self.client.buckets().await.map_err(|e| e.reply())?),
            Some(bucket) => {
                let prefix = if key.is_empty() {
                    String::new()
                } else {
                    format!("{key}/")
                };
                // Asks now, so that a folder that cannot be read says so here.
                let (waiting, token) = self
                    .client
                    .page(&bucket, &prefix, None, 1000)
                    .await
                    .map_err(|e| e.reply())?;
                let done = token.is_none();
                Opened::Folder {
                    bucket,
                    prefix,
                    waiting,
                    token,
                    done,
                }
            }
        };
        let handle = self.keep(opened)?;
        Ok(Handle { id, handle })
    }

    async fn readdir(
        &mut self,
        id: u32,
        handle: SftpHandle,
    ) -> std::result::Result<Name, Self::Error> {
        match self.handles.get_mut(&handle) {
            Some(Opened::Buckets(list)) => {
                if list.is_empty() {
                    return Err(StatusCode::Eof.into());
                }
                Ok(Name {
                    id,
                    files: std::mem::take(list),
                })
            }
            Some(Opened::Folder {
                bucket,
                prefix,
                waiting,
                token,
                done,
            }) => {
                if waiting.is_empty() && !*done {
                    let (bucket, prefix, asked) = (bucket.clone(), prefix.clone(), token.clone());
                    let (files, next) = self
                        .client
                        .page(&bucket, &prefix, asked.as_deref(), 1000)
                        .await
                        .map_err(|e| e.reply())?;
                    if let Some(Opened::Folder {
                        waiting,
                        token,
                        done,
                        ..
                    }) = self.handles.get_mut(&handle)
                    {
                        *waiting = files;
                        *done = next.is_none();
                        *token = next;
                    }
                }
                let Some(Opened::Folder { waiting, .. }) = self.handles.get_mut(&handle) else {
                    return Err(no_handle());
                };
                if waiting.is_empty() {
                    return Err(StatusCode::Eof.into());
                }
                Ok(Name {
                    id,
                    files: std::mem::take(waiting),
                })
            }
            _ => Err(StatusCode::Failure.with_message("No such folder handle.")),
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> std::result::Result<Handle, Self::Error> {
        let (bucket, key) = self.split(&filename);
        let (Some(bucket), false) = (bucket, key.is_empty()) else {
            return Err(StatusCode::Failure.with_message("Choose a file inside a bucket."));
        };
        let opened = if flags.contains(OpenFlags::WRITE) {
            if flags.contains(OpenFlags::APPEND) {
                return Err(
                    StatusCode::OpUnsupported.with_message("S3 objects cannot be added to.")
                );
            }
            if flags.contains(OpenFlags::EXCLUDE)
                && self
                    .client
                    .head(&bucket, &key)
                    .await
                    .map_err(|e| e.reply())?
                    .is_some()
            {
                return Err(StatusCode::Failure.with_message("An object already has that name."));
            }
            Opened::Writer {
                bucket,
                key,
                buffer: Vec::new(),
                written: 0,
                upload: None,
            }
        } else {
            let Some(Stored { size, mtime, tag }) = self
                .client
                .head(&bucket, &key)
                .await
                .map_err(|e| e.reply())?
            else {
                return Err(StatusCode::NoSuchFile.with_message("No such object."));
            };
            Opened::Reader {
                bucket,
                key,
                size,
                mtime,
                tag,
                from: 0,
                cache: Vec::new(),
                span: SMALLEST_READ,
            }
        };
        let handle = self.keep(opened)?;
        Ok(Handle { id, handle })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> std::result::Result<Data, Self::Error> {
        let Some(Opened::Reader {
            bucket,
            key,
            size,
            tag,
            from,
            cache,
            span,
            ..
        }) = self.handles.get_mut(&handle)
        else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        if offset >= *size {
            return Err(StatusCode::Eof.into());
        }
        let wanted = (len.min(256 * 1024)) as u64;
        let held =
            offset >= *from && offset + wanted.min(*size - offset) <= *from + cache.len() as u64;
        if !held {
            let (name, object_key, total, reach) = (bucket.clone(), key.clone(), *size, *span);
            let end = (offset + reach as u64 - 1).min(total - 1);
            let mut headers = vec![("range".to_string(), format!("bytes={offset}-{end}"))];
            if !tag.is_empty() {
                // Every piece is of the same object, or the service refuses with 412.
                headers.push(("if-match".to_string(), tag.clone()));
            }
            let started = std::time::Instant::now();
            let response = self
                .client
                .checked("GET", Some(&name), &object_key, &[], &headers, b"")
                .await
                .map_err(|e| {
                    if e.status == 412 {
                        StatusCode::Failure
                            .with_message("The object was changed while it was being read.")
                    } else {
                        e.reply()
                    }
                })?;
            let quick = started.elapsed() < Duration::from_secs(2);
            let Some(Opened::Reader {
                from, cache, span, ..
            }) = self.handles.get_mut(&handle)
            else {
                return Err(no_handle());
            };
            // A service that does not send pieces sends the whole object.
            *from = if response.status == 206 { offset } else { 0 };
            *cache = response.body;
            if quick {
                *span = (*span * 2).min(LARGEST_READ);
            } else {
                *span = (*span / 2).max(SMALLEST_READ);
            }
        }
        let Some(Opened::Reader { from, cache, .. }) = self.handles.get(&handle) else {
            return Err(no_handle());
        };
        let start = (offset - *from) as usize;
        let end = (start + wanted as usize).min(cache.len());
        if start >= end {
            return Err(StatusCode::Failure.with_message("The service sent less than it said."));
        }
        Ok(Data {
            id,
            data: cache[start..end].to_vec(),
        })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> std::result::Result<Status, Self::Error> {
        let Some(Opened::Writer {
            buffer,
            written,
            upload,
            ..
        }) = self.handles.get_mut(&handle)
        else {
            return Err(StatusCode::Failure.with_message("No such file handle."));
        };
        if offset != *written {
            return Err(
                StatusCode::OpUnsupported.with_message("S3 objects are written from start to end.")
            );
        }
        *written += data.len() as u64;
        buffer.extend_from_slice(&data);
        let number = upload.as_ref().map_or(0, |u| u.parts.len() as u32) + 1;
        if buffer.len() >= part_size(number) {
            self.send_part(&handle, false).await?;
        }
        Ok(done(id))
    }

    async fn close(
        &mut self,
        id: u32,
        handle: SftpHandle,
    ) -> std::result::Result<Status, Self::Error> {
        if matches!(
            self.handles.get(&handle),
            Some(Opened::Writer {
                upload: Some(_),
                ..
            })
        ) {
            let result = self.send_part(&handle, true).await;
            if let Err(error) = result {
                if let Some(opened) = self.handles.remove(&handle) {
                    self.abort(opened).await;
                }
                return Err(error);
            }
            self.handles.remove(&handle);
            return Ok(done(id));
        }
        match self.handles.remove(&handle) {
            Some(Opened::Writer {
                bucket,
                key,
                buffer,
                ..
            }) => {
                self.client
                    .checked("PUT", Some(&bucket), &key, &[], &[], &buffer)
                    .await
                    .map_err(|e| e.reply())?;
                Ok(done(id))
            }
            Some(_) => Ok(done(id)),
            None => Err(no_handle()),
        }
    }

    async fn remove(
        &mut self,
        id: u32,
        filename: String,
    ) -> std::result::Result<Status, Self::Error> {
        let (Some(bucket), key) = self.split(&filename) else {
            return Err(StatusCode::Failure.with_message("Choose a file inside a bucket."));
        };
        if key.is_empty() {
            return Err(StatusCode::OpUnsupported.with_message("LinXTerm does not delete buckets."));
        }
        self.client
            .checked("DELETE", Some(&bucket), &key, &[], &[], b"")
            .await
            .map_err(|e| e.reply())?;
        Ok(done(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _: FileAttributes,
    ) -> std::result::Result<Status, Self::Error> {
        let (Some(bucket), key) = self.split(&path) else {
            return Err(StatusCode::OpUnsupported.with_message("LinXTerm does not create buckets."));
        };
        if key.is_empty() {
            return Err(StatusCode::OpUnsupported.with_message("LinXTerm does not create buckets."));
        }
        self.client
            .checked("PUT", Some(&bucket), &format!("{key}/"), &[], &[], b"")
            .await
            .map_err(|e| e.reply())?;
        Ok(done(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> std::result::Result<Status, Self::Error> {
        let (Some(bucket), key) = self.split(&path) else {
            return Err(StatusCode::OpUnsupported.with_message("LinXTerm does not delete buckets."));
        };
        if key.is_empty() {
            return Err(StatusCode::OpUnsupported.with_message("LinXTerm does not delete buckets."));
        }
        let prefix = format!("{key}/");
        if self
            .client
            .has_children(&bucket, &prefix, true)
            .await
            .map_err(|e| e.reply())?
        {
            return Err(StatusCode::Failure.with_message("The folder is not empty."));
        }
        self.client
            .checked("DELETE", Some(&bucket), &prefix, &[], &[], b"")
            .await
            .map_err(|e| e.reply())?;
        Ok(done(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: String,
        newpath: String,
    ) -> std::result::Result<Status, Self::Error> {
        self.move_object(&oldpath, &newpath, false).await?;
        Ok(done(id))
    }

    async fn extended(
        &mut self,
        id: u32,
        request: String,
        data: Vec<u8>,
    ) -> std::result::Result<Packet, Self::Error> {
        let mut at = 0;
        let mut string = || -> Option<String> {
            let size = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
            let text = String::from_utf8(data.get(at + 4..at + 4 + size)?.to_vec()).ok()?;
            at += 4 + size;
            Some(text)
        };
        match request.as_str() {
            "posix-rename@openssh.com" => {
                let (Some(from), Some(to)) = (string(), string()) else {
                    return Err(StatusCode::BadMessage.with_message("A rename needs two paths."));
                };
                self.move_object(&from, &to, true).await?;
                Ok(Packet::Status(done(id)))
            }
            // A stopped upload: without this, closing the file would finish it.
            ABORT_UPLOAD => {
                let handle = SftpHandle::from(string().ok_or_else(no_handle)?);
                if let Some(opened) = self.handles.remove(&handle) {
                    self.abort(opened).await;
                }
                Ok(Packet::Status(done(id)))
            }
            _ => Err(self.unimplemented()),
        }
    }
}

/// Keys from Amazon's security token service start with `ASIA`, and only work with their session token.
fn is_temporary_key(access: &str) -> bool {
    access.starts_with("ASIA")
}

fn vault_key(access: &str, host: &str, port: u16) -> String {
    format!("s3:{access}@{}:{port}", host.to_lowercase())
}

/// Finds and checks the secret key, then serves the bucket or account until the connection ends.
pub(super) async fn run(
    session: Session,
    shared: Arc<Shared>,
    commands: mpsc::Receiver<Operation>,
    log: Option<SyncSender<Vec<u8>>>,
) -> Result<()> {
    let Settings::S3 {
        access_key,
        region,
        bucket,
        http,
        remember_secret,
        session_token,
        proxy,
    } = &session.settings
    else {
        return Err("This is not an S3 session.".into());
    };
    let key_name = vault_key(access_key, &session.host, session.port);
    let mut client = Client {
        access: access_key.clone(),
        secret: Zeroizing::new(String::new()),
        token: Zeroizing::new(String::new()),
        region: region.clone(),
        host: session.host.clone(),
        port: session.port,
        http: *http,
        proxy: proxy.clone(),
        proxy_password: None,
        connector: if *http { None } else { Some(connector()?) },
        connections: HashMap::new(),
        regions: HashMap::new(),
        finishing: false,
        shared: shared.clone(),
        log,
    };
    if *http {
        client.note("This connection is not encrypted: what is stored and sent can be read on the network. The secret key is never sent.");
    }
    if let Some(proxy) = proxy {
        client.note(&format!(
            "Through the {} proxy {}:{}.",
            proxy.kind.name(),
            proxy.host,
            proxy.port
        ));
        if proxy.needs_password() {
            client.proxy_password = Some(
                shared
                    .prompt("proxy_password", &proxy.host, &proxy.prompt(), "", false)
                    .await?,
            );
        }
    }
    client.note(&format!("Connecting to {} as {access_key}.", session.host));
    let target = (!bucket.is_empty()).then_some(bucket.as_str());
    let mut saved = if *remember_secret {
        crate::credentials::saved_secret(&key_name).ok().flatten()
    } else {
        None
    };
    let mut typed = false;
    let temporary = *session_token || is_temporary_key(access_key);
    let mut token_refused = false;
    for attempt in 0..=MOST_ATTEMPTS {
        if !token_refused || client.secret.is_empty() {
            client.secret = match saved.take() {
                Some(secret) => secret,
                None if attempt == MOST_ATTEMPTS => {
                    return Err("The service did not accept the secret key.".into())
                }
                None => {
                    typed = true;
                    let prefix = if attempt == 0 {
                        ""
                    } else {
                        "That secret key was not accepted. "
                    };
                    shared
                        .prompt(
                            "password",
                            &session.host,
                            &format!("{prefix}Secret access key for {access_key}"),
                            "",
                            false,
                        )
                        .await?
                }
            };
        } else if attempt == MOST_ATTEMPTS {
            return Err("The service did not accept the session token.".into());
        }
        if temporary {
            // Never saved: temporary credentials end within hours.
            let prefix = if token_refused {
                "That session token was not accepted, or has run out. "
            } else {
                ""
            };
            client.token = shared
                .prompt(
                    "password",
                    &session.host,
                    &format!("{prefix}Session token for {access_key}"),
                    "",
                    false,
                )
                .await?;
        }
        let checked = match target {
            Some(name) => client.page(name, "", None, 1).await.map(|_| ()),
            None => client.buckets().await.map(|_| ()),
        };
        token_refused = false;
        match checked {
            Ok(()) => break,
            Err(refused) if refused.token() && temporary => token_refused = true,
            Err(refused) if refused.token() => {
                return Err(format!(
                "{} This key needs a session token: choose Temporary credentials in the session.",
                refused.text()
            ))
            }
            Err(refused) if refused.signature() => continue,
            Err(refused) if refused.status == 403 && target.is_none() => {
                return Err(format!(
                    "{} This key may only reach particular buckets: name one in the session.",
                    refused.text()
                ));
            }
            Err(refused) => return Err(refused.text()),
        }
    }
    if typed && *remember_secret {
        if let Err(error) = crate::credentials::save_secret(&key_name, &client.secret) {
            client.note(&format!("The secret key could not be saved: {error}"));
        }
    }
    client.note("Signed in.");
    shared.direct_upload.store(true, Ordering::SeqCst);
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    russh_sftp::server::run(
        theirs,
        Service {
            client,
            bucket: bucket.clone(),
            handles: HashMap::new(),
            next: 0,
        },
    )
    .await;
    stream_run(
        ours,
        std::future::pending::<String>(),
        "The S3 connection",
        "Connected to S3.",
        shared,
        commands,
    )
    .await
}
