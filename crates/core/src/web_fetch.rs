//! Fetching one file over HTTPS when a person asks for it: an extension from the Chrome Web Store
//! or a database driver. Redirects are followed to https addresses only; plain http is allowed to
//! this computer alone. Answers are size-limited.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::time::Duration;

const MOST_REDIRECTS: usize = 5;
const MOST_HEADER_LINES: usize = 200;

/// A plain-text summary of what went wrong, safe to show.
pub type Answer<T> = Result<T, String>;
/// Takes each part of a body as it arrives, with the whole length when the server says it.
pub type Sink<'a> = dyn FnMut(&[u8], Option<usize>) -> Answer<()> + 'a;

#[derive(Debug)]
struct Address {
    tls: bool,
    host: String,
    port: u16,
    path: String,
}

fn parse(url: &str) -> Answer<Address> {
    let (tls, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(format!("Not a web address: {}", shown(url)));
    };
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
        Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
        None => (rest, "/".to_string()),
    };
    if authority.contains('@') || authority.is_empty() {
        return Err(format!(
            "Not a web address LinXTerm fetches: {}",
            shown(url)
        ));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => (
            h.to_string(),
            p.parse()
                .map_err(|_| format!("A bad port in {}", shown(url)))?,
        ),
        _ => (authority.to_string(), if tls { 443 } else { 80 }),
    };
    if !tls && !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
        return Err(format!("LinXTerm fetches over https only: {}", shown(url)));
    }
    if path.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return Err("The address has spaces or control characters.".into());
    }
    Ok(Address {
        tls,
        host,
        port,
        path,
    })
}

/// An address as shown: up to its query, which may carry tokens.
fn shown(url: &str) -> String {
    url.split('?')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect()
}

/// The cryptography behind every TLS connection LinXTerm makes or answers: ring's, as in the SSH
/// client. rustls marks it deprecated because it has no post-quantum key exchange; its successor,
/// aws-lc-rs, needs a C build of its own on every system. Changing it is this one line.
pub(crate) fn tls_provider() -> Arc<rustls::crypto::CryptoProvider> {
    #[allow(deprecated)]
    Arc::new(rustls::crypto::ring::default_provider())
}

fn tls_config() -> Answer<Arc<rustls::ClientConfig>> {
    let provider = tls_provider();
    let mut roots = rustls::RootCertStore::empty();
    let (_added, _ignored) =
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    Ok(Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    ))
}

/// Whether LinXTerm fetches this address at all: https, or http to this very computer, whose name is read
/// whole, so that `http://localhost.example.com` is not taken for it.
pub fn fetchable(url: &str) -> Answer<()> {
    parse(url).map(|_| ())
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

/// Fetches `url` with GET, following redirects, and returns the body: at most `most` bytes.
pub fn get(url: &str, most: usize) -> Answer<Vec<u8>> {
    let mut body = Vec::new();
    get_into(url, most, &mut |part, _| {
        body.extend_from_slice(part);
        Ok(())
    })?;
    Ok(body)
}

/// Fetches `url` with GET, following redirects, handing the body to `sink` as it arrives, with
/// the whole length when the server says it: at most `most` bytes. `sink` may stop it with an error.
pub fn get_into(url: &str, most: usize, sink: &mut Sink) -> Answer<()> {
    let mut url = url.to_string();
    for _ in 0..=MOST_REDIRECTS {
        match once(&url, most, sink)? {
            Reply::Done => return Ok(()),
            Reply::Moved(to) => {
                url = if to.starts_with('/') {
                    let a = parse(&url)?;
                    format!(
                        "{}://{}:{}{to}",
                        if a.tls { "https" } else { "http" },
                        a.host,
                        a.port
                    )
                } else {
                    to
                };
                // A redirect may not step down from https.
                parse(&url)?;
            }
        }
    }
    Err("The address redirected too many times.".into())
}

/// Posts JSON to `url` and returns the body of a 200 answer, at most `most` bytes, within `limit`
/// for connecting and for each read. No redirects are followed. Plain http goes only to this
/// computer, or to a private network address when `private_http` allows it (a model
/// server on the local network); headers given are added as they are, so they must hold no line
/// breaks.
pub fn post_json(
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
    most: usize,
    limit: Duration,
    private_http: bool,
) -> Answer<Vec<u8>> {
    match exchange(url, headers, Some(body), most, limit, private_http)? {
        (200, answer) => Ok(answer),
        (status, _) => Err(format!("{} answered {status}.", shown(url))),
    }
}

/// Asks an API of a service: a POST with this JSON, or a GET without. The status comes back with the
/// body, as services say in it why they refuse. Plain http goes only to this computer or a private network.
pub fn ask_json(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    most: usize,
    limit: Duration,
) -> Answer<(u16, Vec<u8>)> {
    exchange(url, headers, body, most, limit, true)
}

fn exchange(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    most: usize,
    limit: Duration,
    private_http: bool,
) -> Answer<(u16, Vec<u8>)> {
    let plain = url.starts_with("http://");
    let a = if plain && private_http {
        let mut a = parse(&url.replacen("http://", "https://", 1))?;
        if !private_address(a.host.trim_start_matches('[').trim_end_matches(']')) {
            return Err(format!(
                "Plain http goes only to this computer or a private network address: {}",
                shown(url)
            ));
        }
        a.tls = false;
        let authority = url[7..].split(['/', '?']).next().unwrap_or("");
        let port_given = match authority.rfind(']') {
            Some(end) => authority[end..].contains(':'),
            None => authority.contains(':'),
        };
        if !port_given {
            a.port = 80;
        }
        a
    } else {
        parse(url)?
    };
    if headers
        .iter()
        .any(|(n, v)| n.chars().chain(v.chars()).any(|c| c == '\r' || c == '\n'))
    {
        return Err("A header holds a line break.".into());
    }
    let host = a
        .host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    // Every address the name has is tried: "localhost" is ::1 first on Windows, while model servers
    // such as Ollama listen on 127.0.0.1.
    let tcp = crate::reach::connect(&host, a.port, limit)?;
    tcp.set_read_timeout(Some(limit))
        .map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(limit))
        .map_err(|e| e.to_string())?;
    let stream: Box<dyn Stream> = if a.tls {
        let name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| format!("{host} is not a name a certificate can carry."))?;
        let connection =
            rustls::ClientConnection::new(tls_config()?, name).map_err(|e| e.to_string())?;
        Box::new(rustls::StreamOwned::new(connection, tcp))
    } else {
        Box::new(tcp)
    };
    let mut reader = BufReader::new(stream);
    let mut request = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: LinXTerm\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
        if body.is_some() { "POST" } else { "GET" },
        a.path,
        a.host,
    );
    if let Some(body) = body {
        request.push_str(&format!(
            "Content-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body.unwrap_or(""));
    reader
        .get_mut()
        .write_all(request.as_bytes())
        .map_err(|e| format!("Cannot ask {host}: {e}"))?;
    let mut answer = Vec::new();
    match read_status(&mut reader, most, &host, true, &mut |part, _| {
        answer.extend_from_slice(part);
        Ok(())
    })? {
        (_, Reply::Moved(_)) => Err(format!("{host} redirected the request elsewhere.")),
        (status, Reply::Done) => Ok((status, answer)),
    }
}

/// This computer, or an address of a private network: 10/8, 172.16/12, 192.168/16, or IPv6 fc00::/7.
pub fn private_address(host: &str) -> bool {
    if matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_private() || v4.is_loopback(),
        Ok(std::net::IpAddr::V6(v6)) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => false,
    }
}

enum Reply {
    Done,
    Moved(String),
}

fn once(url: &str, most: usize, sink: &mut Sink) -> Answer<Reply> {
    let a = parse(url)?;
    let host = a
        .host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let tcp = crate::reach::connect(&host, a.port, Duration::from_secs(20))?;
    tcp.set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    let stream: Box<dyn Stream> = if a.tls {
        let name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| format!("{host} is not a name a certificate can carry."))?;
        let connection =
            rustls::ClientConnection::new(tls_config()?, name).map_err(|e| e.to_string())?;
        Box::new(rustls::StreamOwned::new(connection, tcp))
    } else {
        Box::new(tcp)
    };
    let mut reader = BufReader::new(stream);
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: LinXTerm\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        a.path, a.host
    );
    reader
        .get_mut()
        .write_all(request.as_bytes())
        .map_err(|e| format!("Cannot ask {host}: {e}"))?;
    read_reply(&mut reader, most, &host, sink)
}

fn read_reply(
    reader: &mut impl BufRead,
    most: usize,
    host: &str,
    sink: &mut Sink,
) -> Answer<Reply> {
    read_status(reader, most, host, false, sink).map(|(_, reply)| reply)
}

/// Reads an answer: only a good one, or `any` with its status, for a service that says why it refuses.
fn read_status(
    reader: &mut impl BufRead,
    most: usize,
    host: &str,
    any: bool,
    sink: &mut Sink,
) -> Answer<(u16, Reply)> {
    let mut line = String::new();
    let lost = |e: std::io::Error| format!("{host} stopped answering: {e}");
    reader.read_line(&mut line).map_err(lost)?;
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{host} did not answer as a web server."))?;
    let mut length: Option<usize> = None;
    let mut chunked = false;
    let mut location = None;
    for _ in 0..MOST_HEADER_LINES {
        line.clear();
        reader.read_line(&mut line).map_err(lost)?;
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        let Some((name, value)) = text.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().ok(),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            "location" => location = Some(value.to_string()),
            _ => {}
        }
    }
    if (300..400).contains(&status) {
        return location
            .map(|to| (status, Reply::Moved(to)))
            .ok_or_else(|| format!("{host} redirected without saying where."));
    }
    if status != 200 && !any {
        return Err(format!("{host} answered {status}."));
    }
    if length.is_some_and(|l| l > most) {
        return Err(format!("The file is larger than {} MiB.", most >> 20));
    }
    let too_large = || format!("The file is larger than {} MiB.", most >> 20);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut seen = 0usize;
    // Copies `count` bytes, or everything to the end when None, to the sink.
    let mut copy = |reader: &mut dyn Read, count: Option<usize>, seen: &mut usize| -> Answer<()> {
        let mut left = count;
        loop {
            let want = left.map_or(buffer.len(), |l| l.min(buffer.len()));
            if want == 0 {
                return Ok(());
            }
            let got = reader.read(&mut buffer[..want]).map_err(lost)?;
            if got == 0 {
                return match left {
                    Some(_) => Err(format!("{host} stopped before the end of the file.")),
                    None => Ok(()),
                };
            }
            *seen += got;
            if *seen > most {
                return Err(too_large());
            }
            sink(&buffer[..got], length)?;
            if let Some(l) = left.as_mut() {
                *l -= got;
            }
        }
    };
    if chunked {
        loop {
            line.clear();
            reader.read_line(&mut line).map_err(lost)?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16)
                .map_err(|_| format!("{host} sent a damaged answer."))?;
            if size == 0 {
                break;
            }
            if seen + size > most {
                return Err(too_large());
            }
            copy(reader, Some(size), &mut seen)?;
            line.clear();
            reader.read_line(&mut line).map_err(lost)?;
        }
    } else {
        copy(reader, length, &mut seen)?;
    }
    Ok((status, Reply::Done))
}
