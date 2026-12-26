//! FTP and FTPS behind the same file connection as SFTP, so that the panel, the transfer queue and
//! agents all work the same way. Each operation here does what its SFTP counterpart promises, as far
//! as FTP allows: a partial file never takes the place of a finished one, and a conflict still asks.
use super::batch::{decision, ConflictChoice, ConflictPolicy};
use super::ftp_wire::*;
use super::*;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::pin::Pin;
use std::sync::mpsc::SyncSender;
use std::task::{Context, Poll};
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf,
};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const REPLY_WAIT: Duration = Duration::from_secs(30);
const TOO_LARGE: &str = "This folder's listing is too large to show.";
/// Quiet connections are closed by most servers within a few minutes.
const KEEP_ALIVE: Duration = Duration::from_secs(45);
const MOST_LISTING_BYTES: usize = 16 * 1024 * 1024;
const MOST_DEPTH: usize = 64;
const MOST_ITEMS: usize = 10_000;
const MOST_ATTEMPTS: usize = 3;
/// How long a server may stay silent after a stopped step before the connection is given up on.
const SETTLE_WAIT: Duration = Duration::from_secs(10);
/// How long to wait for a reply owed, before asking the server something that shows it is there.
const SETTLE_ASK: Duration = Duration::from_secs(2);

pub(super) enum Conn {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    /// Only while the control connection changes from plain to secure.
    Changing,
}

fn changing() -> std::io::Error {
    std::io::Error::other("The connection is changing to a secure one.")
}

impl AsyncRead for Conn {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            Self::Tls(stream) => Pin::new(stream).poll_read(cx, buf),
            Self::Changing => Poll::Ready(Err(changing())),
        }
    }
}

impl AsyncWrite for Conn {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            Self::Tls(stream) => Pin::new(stream).poll_write(cx, buf),
            Self::Changing => Poll::Ready(Err(changing())),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
            Self::Tls(stream) => Pin::new(stream).poll_flush(cx),
            Self::Changing => Poll::Ready(Err(changing())),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            Self::Tls(stream) => Pin::new(stream).poll_shutdown(cx),
            Self::Changing => Poll::Ready(Err(changing())),
        }
    }
}

/// What the handshake saw. The handshake itself always carries on, so that the decision can be made
/// afterwards, with a person, and before anything sensitive is sent.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(crate) fingerprint: String,
    pub(crate) trusted: bool,
    pub(crate) reason: String,
}

#[derive(Debug)]
struct Recorder {
    seen: Arc<Mutex<Seen>>,
    system: Option<Arc<rustls::client::WebPkiServerVerifier>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

/// Certificates a person chose to remember, by host and port, beside the saved sessions.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RememberedCertificates {
    version: u32,
    pub(crate) certificates: std::collections::BTreeMap<String, String>,
}

fn remembered_path() -> Option<std::path::PathBuf> {
    crate::default_store_path()
        .ok()?
        .parent()
        .map(|folder| folder.join("ftp-certificates.json"))
}

pub(crate) fn remembered_certificates() -> RememberedCertificates {
    remembered_path()
        .and_then(|path| crate::workspace::read_text(&path, 1_048_576).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub(crate) fn remember_certificate(target: &str, fingerprint: &str) -> Result<()> {
    let path = remembered_path().ok_or("The data folder is not known.")?;
    let mut saved = remembered_certificates();
    saved.version = 1;
    saved
        .certificates
        .insert(target.to_owned(), fingerprint.to_owned());
    let text = serde_json::to_string_pretty(&saved).map_err(|error| error.to_string())?;
    crate::workspace::write_text(&path, &text)
}

fn fingerprint_of(certificate: &[u8]) -> String {
    let digest = Sha256::digest(certificate);
    let parts: Vec<String> = digest.iter().map(|byte| format!("{byte:02X}")).collect();
    format!("SHA256:{}", parts.join(":"))
}

impl ServerCertVerifier for Recorder {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let (trusted, reason) = match &self.system {
            Some(system) => {
                match system.verify_server_cert(end_entity, intermediates, server_name, ocsp, now) {
                    Ok(_) => (true, String::new()),
                    Err(error) => (false, error.to_string()),
                }
            }
            None => (
                false,
                "This computer's trusted certificates could not be read.".to_string(),
            ),
        };
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Seen {
                fingerprint: fingerprint_of(end_entity.as_ref()),
                trusted,
                reason,
            };
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub(crate) struct Tls {
    pub(crate) connector: TlsConnector,
    pub(crate) name: ServerName<'static>,
    pub(crate) seen: Arc<Mutex<Seen>>,
    /// Fixed once a person or the system has accepted it; a data connection must present the same.
    accepted: String,
}

impl Tls {
    pub(crate) fn new(host: &str) -> Result<Self> {
        let provider = crate::web_fetch::tls_provider();
        let mut roots = RootCertStore::empty();
        let (_added, _ignored) =
            roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        let system = if roots.is_empty() {
            None
        } else {
            rustls::client::WebPkiServerVerifier::builder_with_provider(
                Arc::new(roots),
                provider.clone(),
            )
            .build()
            .ok()
        };
        let seen = Arc::new(Mutex::new(Seen::default()));
        let config = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Recorder {
                seen: seen.clone(),
                system,
                provider,
            }))
            .with_no_client_auth();
        let name = ServerName::try_from(
            host.trim_start_matches('[')
                .trim_end_matches(']')
                .to_string(),
        )
        .map_err(|_| format!("{host} is not a name a certificate can be checked against."))?;
        Ok(Self {
            connector: TlsConnector::from(Arc::new(config)),
            name,
            seen,
            accepted: String::new(),
        })
    }
    async fn wrap(&self, stream: TcpStream) -> Result<Conn> {
        let wrapped = tokio::time::timeout(
            CONNECT_WAIT,
            self.connector.connect(self.name.clone(), stream),
        )
        .await
        .map_err(|_| "The FTP server did not finish the secure connection in time.".to_string())?
        .map_err(|error| format!("The secure connection failed: {error}"))?;
        Ok(Conn::Tls(Box::new(wrapped)))
    }
    /// Decides before a username or password is sent.
    async fn check_trust(&mut self, shared: &Shared, host: &str, port: u16) -> Result<()> {
        let (fingerprint, trusted, reason) = {
            let seen = self.seen.lock().unwrap();
            (seen.fingerprint.clone(), seen.trusted, seen.reason.clone())
        };
        let target = format!("{}:{port}", host.to_ascii_lowercase());
        let remembered = remembered_certificates();
        let saved = remembered.certificates.get(&target).cloned();
        if !trusted && saved.as_deref() != Some(fingerprint.as_str()) {
            let changed = if saved.is_some() {
                "WARNING: this is not the certificate you told LinXTerm to remember. "
            } else {
                ""
            };
            let answer = shared
                .prompt(
                    "host_key",
                    &format!("{host}:{port}"),
                    &format!("{changed}This server's certificate could not be verified ({}). Check its fingerprint before connecting. Accept once is not remembered.", printable(&reason)),
                    &fingerprint,
                    false,
                )
                .await?;
            match answer.as_str() {
                "accept_once" => {}
                "accept_always" => remember_certificate(&target, &fingerprint)?,
                _ => return Err("The server's certificate was not accepted.".into()),
            }
        }
        self.accepted = fingerprint;
        Ok(())
    }
    fn check_same(&self) -> Result<()> {
        if self.seen.lock().unwrap().fingerprint != self.accepted {
            return Err(
                "The data connection presented a different certificate, so it was closed.".into(),
            );
        }
        Ok(())
    }
}

struct Reply {
    code: u16,
    text: String,
}

struct Client {
    control: BufReader<Conn>,
    tls: Option<Tls>,
    protect_data: bool,
    host: String,
    peer: std::net::IpAddr,
    proxy: Option<crate::proxy::Proxy>,
    proxy_password: Option<Zeroizing<String>>,
    /// This computer's address on the control connection, which active mode tells the server.
    local: std::net::IpAddr,
    active: bool,
    mlsd: bool,
    epsv: bool,
    log: Option<SyncSender<Vec<u8>>>,
    listed: HashMap<String, Vec<Entry>>,
    /// Commands sent whose final reply has not been read. A reply left unread after a cancelled
    /// or failed step would otherwise be taken as the answer to the next command.
    pending: usize,
    /// A line still arriving when a read was cancelled.
    partial: Vec<u8>,
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Client {
    fn note(&self, text: &str) {
        if let Some(log) = &self.log {
            let _ = log.try_send(format!("{}\r\n", printable(text)).into_bytes());
        }
    }
    async fn read_reply(&mut self, shared: &Shared) -> Result<Reply> {
        let mut text = String::new();
        let mut started = None;
        loop {
            let (control, partial) = (&mut self.control, &mut self.partial);
            let read = async {
                // A line is bounded by reading it through `take`, since the server chooses its length.
                let mut limited = control.take((MOST_REPLY_BYTES + 1) as u64);
                limited.read_until(b'\n', partial).await
            };
            let count = tokio::select! {
                _ = shared.cancelled() => return Err("Operation cancelled.".into()),
                result = tokio::time::timeout(REPLY_WAIT, read) => result
                    .map_err(|_| "The FTP server did not answer in time.".to_string())?
                    .map_err(|error| format!("The FTP connection was lost: {error}"))?,
            };
            if count == 0 {
                return Err("The FTP server closed the connection.".into());
            }
            if self.partial.len() > MOST_REPLY_BYTES
                || text.len() + self.partial.len() > MOST_REPLY_BYTES
            {
                return Err("The FTP server sent an overlong reply.".into());
            }
            if self.partial.last() != Some(&b'\n') {
                continue;
            }
            let raw = std::mem::take(&mut self.partial);
            let line = String::from_utf8_lossy(&raw);
            let line = line.trim_end_matches(['\r', '\n']);
            self.note(&format!("< {line}"));
            if started.is_none() {
                started = starts_multiline(line);
            }
            text.push_str(line);
            text.push('\n');
            if let Some(code) = reply_code(line, started) {
                if code >= 200 {
                    self.pending = self.pending.saturating_sub(1);
                }
                return Ok(Reply { code, text });
            }
            if started.is_none() {
                return Err("The FTP server sent something that is not a reply.".into());
            }
        }
    }
    async fn send(&mut self, shared: &Shared, command: &str, shown: &str) -> Result<()> {
        self.note(&format!("> {shown}"));
        let line = format!("{command}\r\n");
        self.pending += 1;
        let write = async {
            let inner = self.control.get_mut();
            inner.write_all(line.as_bytes()).await?;
            inner.flush().await
        };
        tokio::select! {
            _ = shared.cancelled() => Err("Operation cancelled.".into()),
            result = tokio::time::timeout(REPLY_WAIT, write) => result
                .map_err(|_| "The FTP server is not accepting commands.".to_string())?
                .map_err(|error| format!("The FTP connection was lost: {error}")),
        }
    }
    async fn command(&mut self, shared: &Shared, command: &str) -> Result<Reply> {
        self.send(shared, command, command).await?;
        self.read_reply(shared).await
    }
    /// A command that must succeed, reported in the server's own words otherwise.
    async fn expect(&mut self, shared: &Shared, command: &str) -> Result<Reply> {
        let reply = self.command(shared, command).await?;
        if !(200..400).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        Ok(reply)
    }
    async fn data_port(&mut self, shared: &Shared) -> Result<u16> {
        if self.epsv {
            let reply = self.command(shared, "EPSV").await?;
            if reply.code == 229 {
                return parse_epsv(&reply.text)
                    .ok_or_else(|| "The FTP server gave an unreadable data port.".to_string());
            }
            self.epsv = false;
        }
        if self.peer.is_ipv6() {
            return Err("This server offers no passive mode this client can use over IPv6.".into());
        }
        let reply = self.expect(shared, "PASV").await?;
        parse_pasv(&reply.text)
            .ok_or_else(|| "The FTP server gave an unreadable data port.".to_string())
    }
    /// The transfer command, then the data connection. The address the server names is ignored in
    /// favour of the one already connected to, so it cannot aim this client at another machine.
    async fn open_data(&mut self, shared: &Shared, command: &str) -> Result<Conn> {
        if self.active {
            return self.open_active(shared, command).await;
        }
        let port = self.data_port(shared).await?;
        let connect = async {
            match &self.proxy {
                Some(proxy) => {
                    let target = self.host.trim_start_matches('[').trim_end_matches(']');
                    crate::proxy::connect(
                        proxy,
                        target,
                        port,
                        self.proxy_password.as_ref().map(|p| p.as_str()),
                    )
                    .await
                }
                None => TcpStream::connect((self.peer, port))
                    .await
                    .map_err(|error| error.to_string()),
            }
        };
        let stream = tokio::select! {
            _ = shared.cancelled() => return Err("Operation cancelled.".into()),
            result = tokio::time::timeout(CONNECT_WAIT, connect) => result
                .map_err(|_| "The FTP data connection did not open in time.".to_string())?
                .map_err(|error| format!("The FTP data connection failed: {error}"))?,
        };
        let reply = self.command(shared, command).await?;
        if !(100..200).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        self.secure_data(stream).await
    }
    /// Active mode: this computer listens and the server connects to it. Only the machine this
    /// session is connected to may use the port.
    async fn open_active(&mut self, shared: &Shared, command: &str) -> Result<Conn> {
        let listener = tokio::net::TcpListener::bind((self.local, 0))
            .await
            .map_err(|error| format!("Could not listen for the FTP data connection: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let announce = match self.local {
            std::net::IpAddr::V4(address) => {
                let [a, b, c, d] = address.octets();
                format!("PORT {a},{b},{c},{d},{},{}", port >> 8, port & 255)
            }
            std::net::IpAddr::V6(address) => format!("EPRT |2|{address}|{port}|"),
        };
        self.expect(shared, &announce).await?;
        let reply = self.command(shared, command).await?;
        if !(100..200).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        let accept = async {
            loop {
                let (stream, from) = listener.accept().await.map_err(|error| error.to_string())?;
                if from.ip() == self.peer {
                    return std::result::Result::<TcpStream, String>::Ok(stream);
                }
            }
        };
        let stream = tokio::select! {
            _ = shared.cancelled() => return Err("Operation cancelled.".into()),
            result = tokio::time::timeout(CONNECT_WAIT, accept) => result
                .map_err(|_| "The FTP server did not connect back. A firewall or address translation between you may be stopping it; try passive mode.".to_string())??,
        };
        self.secure_data(stream).await
    }
    async fn secure_data(&mut self, stream: TcpStream) -> Result<Conn> {
        if self.protect_data {
            let tls = self.tls.as_ref().ok_or("The secure connection is gone.")?;
            let wrapped = tls.wrap(stream).await?;
            tls.check_same()?;
            Ok(wrapped)
        } else {
            Ok(Conn::Plain(stream))
        }
    }
    /// After a cancelled transfer, the connection is usable again only once the server has replied.
    async fn abort(&mut self, shared: &Shared) {
        let cancelled = shared.cancel.swap(false, Ordering::SeqCst);
        let _ = self.send(shared, "ABOR", "ABOR").await;
        shared.cancel.store(cancelled, Ordering::SeqCst);
        let _ = self.settle(shared).await;
    }
    /// Reads every reply still owed, so that the next command gets its own. A step can be stopped
    /// before its transfer has started, so a server still silent is asked once to abort. Some never
    /// answer a transfer that died that early, so a reply to a known command then marks the point
    /// where the two sides agree again. Only a server silent to all of that is given up on.
    async fn settle(&mut self, shared: &Shared) -> Result<()> {
        let cancelled = shared.cancel.swap(false, Ordering::SeqCst);
        let mut result = Ok(());
        let mut aborted = false;
        let mut marked = false;
        let mut quiet = Duration::from_secs(0);
        while self.pending > 0 {
            match tokio::time::timeout(Duration::from_secs(1), self.read_reply(shared)).await {
                Ok(Ok(reply)) => {
                    quiet = Duration::from_secs(0);
                    if marked && reply.code == 257 {
                        self.pending = 0;
                    }
                }
                Ok(Err(error)) => {
                    result = Err(error);
                    break;
                }
                Err(_) => {
                    quiet += Duration::from_secs(1);
                    if quiet >= SETTLE_WAIT {
                        result = Err("The FTP server stopped answering.".to_string());
                        break;
                    }
                    if quiet < SETTLE_ASK || marked {
                        continue;
                    }
                    let (command, flag) = if aborted {
                        ("PWD", &mut marked)
                    } else {
                        ("ABOR", &mut aborted)
                    };
                    *flag = true;
                    quiet = Duration::from_secs(0);
                    if let Err(error) = self.send(shared, command, command).await {
                        result = Err(error);
                        break;
                    }
                }
            }
        }
        shared.cancel.store(cancelled, Ordering::SeqCst);
        result
    }
    async fn listing(&mut self, shared: &Shared, path: &str) -> Result<Vec<Entry>> {
        if let Some(found) = self.listed.get(path) {
            return Ok(found.clone());
        }
        safe_argument(path)?;
        self.expect(shared, &format!("CWD {path}")).await?;
        let mut entries = self
            .read_listing(shared, if self.mlsd { "MLSD" } else { "LIST -a" })
            .await;
        if !self.mlsd && entries.as_ref().map_or(true, Vec::is_empty) {
            // Not every server takes the option that shows hidden files.
            entries = self.read_listing(shared, "LIST").await;
        }
        let mut entries = entries?;
        entries.sort_by_key(|a| (a.kind != "directory", a.name.to_lowercase()));
        self.listed.insert(path.to_string(), entries.clone());
        Ok(entries)
    }
    async fn read_listing(&mut self, shared: &Shared, command: &str) -> Result<Vec<Entry>> {
        let mut data = self.open_data(shared, command).await?;
        let mut bytes = Vec::new();
        let mut chunk = [0_u8; 16384];
        loop {
            let read = tokio::select! {
                _ = shared.cancelled() => return Err("Operation cancelled.".into()),
                result = tokio::time::timeout(REPLY_WAIT, data.read(&mut chunk)) => result
                    .map_err(|_| "The FTP server stopped sending the listing.".to_string())?,
            };
            match read {
                Ok(0) => break,
                Ok(count) => {
                    bytes.extend_from_slice(&chunk[..count]);
                    if bytes.len() > crate::listing::most_bytes(MOST_LISTING_BYTES) {
                        return Err(TOO_LARGE.into());
                    }
                }
                // Not every server closes a secure connection politely; the reply below decides.
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(format!("The listing failed: {error}")),
            }
        }
        drop(data);
        let reply = self.read_reply(shared).await?;
        if !(200..300).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        let text = String::from_utf8_lossy(&bytes);
        let now = now_seconds();
        let entries: Vec<Entry> = text
            .lines()
            .filter_map(|line| {
                if self.mlsd {
                    parse_mlsd(line)
                } else {
                    parse_list_line(line, now)
                }
            })
            .collect();
        if entries.len() > crate::listing::most() {
            return Err(crate::listing::too_many());
        }
        Ok(entries)
    }
    async fn find(&mut self, shared: &Shared, path: &str) -> Result<Option<Entry>> {
        let (parent, name) = split(path);
        match self.listing(shared, parent).await {
            Ok(entries) => Ok(entries.into_iter().find(|entry| entry.name == name)),
            // A folder the server will not open or list holds nothing that could be found.
            Err(error) if error.starts_with("The FTP server refused (5") => Ok(None),
            // One too long to show is asked about this name alone.
            Err(error) if error == TOO_LARGE || error == crate::listing::too_many() => {
                safe_argument(path)?;
                let reply = self.command(shared, &format!("SIZE {path}")).await?;
                match reply.code {
                    213 => Ok(Some(Entry {
                        name: name.to_string(),
                        kind: "file".into(),
                        size: reply
                            .text
                            .get(4..)
                            .and_then(|size| size.trim().parse().ok()),
                        modified: None,
                        permissions: String::new(),
                        owner: None,
                        group: None,
                        uid: None,
                        gid: None,
                    })),
                    550 => Ok(None),
                    _ => Err(error),
                }
            }
            // Anything else says nothing about the file, which must not be taken for absent.
            Err(error) => Err(error),
        }
    }
    fn forget(&mut self, path: &str) {
        let (parent, _) = split(path);
        self.listed.remove(parent);
        self.listed.remove(path);
    }
    async fn receive(
        &mut self,
        shared: &Shared,
        remote: &str,
        into: &mut dyn std::io::Write,
        total: Option<u64>,
    ) -> Result<u64> {
        safe_argument(remote)?;
        let mut data = self.open_data(shared, &format!("RETR {remote}")).await?;
        let mut done = 0_u64;
        let mut chunk = vec![0_u8; 64 * 1024];
        transfer::progress(shared, 0, total);
        loop {
            let read = tokio::select! {
                _ = shared.cancelled() => None,
                result = tokio::time::timeout(REPLY_WAIT, data.read(&mut chunk)) => Some(result
                    .map_err(|_| "The FTP server stopped sending this file.".to_string())?),
            };
            let Some(read) = read else {
                close_data(data).await;
                self.abort(shared).await;
                return Err("Download cancelled; the partial file was removed.".into());
            };
            match read {
                Ok(0) => break,
                Ok(count) => {
                    into.write_all(&chunk[..count])
                        .map_err(|error| format!("Cannot write the local file: {error}"))?;
                    done += count as u64;
                    transfer::progress(shared, done, total);
                }
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(format!("The download failed: {error}")),
            }
        }
        drop(data);
        let reply = self.read_reply(shared).await?;
        if !(200..300).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        if total.is_some_and(|size| size != done) {
            return Err(format!(
                "The server sent {done} bytes of a file listed as {} bytes, so it was not kept.",
                total.unwrap_or(0)
            ));
        }
        Ok(done)
    }
    async fn store(
        &mut self,
        shared: &Shared,
        remote: &str,
        from: &mut (dyn std::io::Read + Send),
        total: Option<u64>,
    ) -> Result<u64> {
        safe_argument(remote)?;
        let mut data = self.open_data(shared, &format!("STOR {remote}")).await?;
        let mut done = 0_u64;
        let mut chunk = vec![0_u8; 64 * 1024];
        transfer::progress(shared, 0, total);
        loop {
            let count = from
                .read(&mut chunk)
                .map_err(|error| format!("Cannot read the local file: {error}"))?;
            if count == 0 {
                break;
            }
            let wrote = tokio::select! {
                _ = shared.cancelled() => None,
                result = tokio::time::timeout(REPLY_WAIT, data.write_all(&chunk[..count])) => Some(result
                    .map_err(|_| "The FTP server stopped accepting this file.".to_string())?),
            };
            let Some(wrote) = wrote else {
                close_data(data).await;
                self.abort(shared).await;
                return Err("Upload cancelled; the partial file was removed.".into());
            };
            wrote.map_err(|error| format!("The upload failed: {error}"))?;
            done += count as u64;
            transfer::progress(shared, done, total);
        }
        data.shutdown()
            .await
            .map_err(|error| format!("The upload failed: {error}"))?;
        // A secure connection closes from both ends, and some servers do not report the transfer
        // finished until theirs has. A plain one ends here too, so this waits only briefly.
        let mut rest = [0_u8; 1024];
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            while matches!(data.read(&mut rest).await, Ok(count) if count > 0) {}
        })
        .await;
        drop(data);
        let reply = self.read_reply(shared).await?;
        if !(200..300).contains(&reply.code) {
            return Err(refusal(&reply));
        }
        Ok(done)
    }
    /// Sends beside the target and renames over it. FTP has no atomic replacement, so where a server
    /// will not rename over a file, the old one is moved aside first, and removed only when the new one
    /// has its name; that short gap is the limit.
    async fn store_staged(
        &mut self,
        shared: &Shared,
        remote: &str,
        from: &mut (dyn std::io::Read + Send),
        total: Option<u64>,
        replace: bool,
    ) -> Result<u64> {
        let (parent, _) = split(remote);
        let temporary = remote_join(parent, &transfer::temporary_name())?;
        let sent = match self.store(shared, &temporary, from, total).await {
            Ok(sent) => sent,
            Err(error) => {
                let cancelled = shared.cancel.swap(false, Ordering::SeqCst);
                let settled = self.settle(shared).await;
                if settled.is_ok() {
                    let _ = self.command(shared, &format!("DELE {temporary}")).await;
                }
                shared.cancel.store(cancelled, Ordering::SeqCst);
                return Err(error);
            }
        };
        // Everything is there: the few short steps left are not stopped half way.
        let cancelled = shared.cancel.swap(false, Ordering::SeqCst);
        let result = self
            .put_in_place(shared, &temporary, remote, replace)
            .await
            .map(|_| sent);
        shared.cancel.store(cancelled, Ordering::SeqCst);
        self.forget(remote);
        result
    }
    async fn put_in_place(
        &mut self,
        shared: &Shared,
        temporary: &str,
        remote: &str,
        replace: bool,
    ) -> Result<()> {
        let error = match self.rename(shared, temporary, remote).await {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let error = if !replace {
            error
        } else {
            let (parent, name) = split(remote);
            let aside = remote_join(parent, &transfer::temporary_name())?;
            match self.rename(shared, remote, &aside).await {
                Err(error) => error,
                Ok(()) => match self.rename(shared, temporary, remote).await {
                    Ok(()) => {
                        let _ = self.command(shared, &format!("DELE {aside}")).await;
                        return Ok(());
                    }
                    Err(error) => {
                        if self.rename(shared, &aside, remote).await.is_err() {
                            // Both are still on the server, and neither is thrown away.
                            return Err(format!(
                                "{error} {name} is now in that folder as {}, and what was sent as {}.",
                                split(&aside).1,
                                split(temporary).1
                            ));
                        }
                        error
                    }
                },
            }
        };
        let _ = self.command(shared, &format!("DELE {temporary}")).await;
        Err(error)
    }
    async fn rename(&mut self, shared: &Shared, from: &str, to: &str) -> Result<()> {
        safe_argument(from)?;
        safe_argument(to)?;
        self.expect(shared, &format!("RNFR {from}")).await?;
        self.expect(shared, &format!("RNTO {to}")).await?;
        self.forget(from);
        self.forget(to);
        Ok(())
    }
    async fn current_folder(&mut self, shared: &Shared) -> Result<String> {
        let reply = self.expect(shared, "PWD").await?;
        parse_pwd(&reply.text)
            .ok_or_else(|| "The FTP server did not say which folder this is.".to_string())
    }
    async fn show_folders(&mut self, shared: &Shared, path: &str) -> Result<()> {
        self.listed.remove(path);
        let entries = self.listing(shared, path).await?;
        let real = self.current_folder(shared).await?;
        shared.update(|s| s.folder_view = Some(super::FolderView::of(real, &entries)));
        Ok(())
    }
    async fn show(&mut self, shared: &Shared, path: &str) -> Result<()> {
        self.listed.remove(path);
        let entries = self.listing(shared, path).await?;
        let real = self.current_folder(shared).await?;
        if real != path {
            self.listed.insert(real.clone(), entries.clone());
        }
        shared.update(|s| {
            s.path = real;
            s.entries = entries;
        });
        Ok(())
    }
}

/// Some servers will not answer again until a secure data connection has been closed properly.
async fn close_data(mut data: Conn) {
    let _ = tokio::time::timeout(Duration::from_secs(1), data.shutdown()).await;
}

fn refusal(reply: &Reply) -> String {
    let line = reply.text.lines().last().unwrap_or("");
    let words = printable(line.get(4..).unwrap_or(line));
    format!("The FTP server refused ({}): {words}", reply.code)
}

fn split(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) => ("/", &trimmed[1..]),
        Some(at) => (&trimmed[..at], &trimmed[at + 1..]),
        None => (".", trimmed),
    }
}

/// Connects, trusts, signs in, and serves operations until the connection or the panel ends.
pub(super) async fn run(
    session: Session,
    shared: Arc<Shared>,
    mut commands: mpsc::Receiver<Operation>,
    log: Option<SyncSender<Vec<u8>>>,
) -> Result<()> {
    let Settings::Ftp {
        username,
        security,
        active,
        proxy,
    } = &session.settings
    else {
        return Err("This is not an FTP session.".into());
    };
    let host = session
        .host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let proxy_password = match proxy {
        Some(proxy) if proxy.needs_password() => Some(
            shared
                .prompt("proxy_password", &proxy.host, &proxy.prompt(), "", false)
                .await?,
        ),
        _ => None,
    };
    let connect = async {
        match proxy {
            Some(proxy) => {
                crate::proxy::connect(
                    proxy,
                    &host,
                    session.port,
                    proxy_password.as_ref().map(|p| p.as_str()),
                )
                .await
            }
            None => TcpStream::connect((host.as_str(), session.port))
                .await
                .map_err(|error| error.to_string()),
        }
    };
    let stream = tokio::select! {
        _ = shared.cancelled() => return Err("Connection cancelled.".into()),
        result = tokio::time::timeout(CONNECT_WAIT, connect) => result
            .map_err(|_| format!("{}:{} did not answer in time.", session.host, session.port))?
            .map_err(|error| format!("Could not connect to {}:{}: {error}", session.host, session.port))?,
    };
    let peer = stream.peer_addr().map_err(|error| error.to_string())?.ip();
    let local = stream.local_addr().map_err(|error| error.to_string())?.ip();
    let _ = stream.set_nodelay(true);
    let secure = security != "none";
    let mut tls = if secure {
        Some(Tls::new(&session.host)?)
    } else {
        None
    };
    let conn = if security == "implicit" {
        tls.as_ref()
            .ok_or("No secure connection.")?
            .wrap(stream)
            .await?
    } else {
        Conn::Plain(stream)
    };
    let mut client = Client {
        control: BufReader::new(conn),
        tls: None,
        protect_data: false,
        host: session.host.clone(),
        peer,
        proxy: proxy.clone(),
        proxy_password,
        local,
        active: *active,
        mlsd: false,
        epsv: true,
        log,
        listed: HashMap::new(),
        // The greeting is owed before anything is sent.
        pending: 1,
        partial: Vec::new(),
    };
    client.note(&format!("Connected to {}:{}.", session.host, session.port));
    let greeting = client.read_reply(&shared).await?;
    if !(200..300).contains(&greeting.code) {
        return Err(refusal(&greeting));
    }
    if security == "explicit" {
        let reply = client.command(&shared, "AUTH TLS").await?;
        // There is no carrying on in the clear: that is what the session said not to do.
        if reply.code != 234 {
            return Err(format!(
                "This server does not offer a secure connection, so nothing was sent. {}",
                refusal(&reply)
            ));
        }
        // Anything already waiting came before the secure connection, and must not be read as part of it.
        if !client.control.buffer().is_empty() {
            return Err("The FTP server sent more than it should have before the secure connection, so it was closed.".into());
        }
        let Conn::Plain(plain) =
            std::mem::replace(&mut client.control, BufReader::new(Conn::Changing)).into_inner()
        else {
            return Err("The connection is already secure.".into());
        };
        client.control = BufReader::new(
            tls.as_ref()
                .ok_or("No secure connection.")?
                .wrap(plain)
                .await?,
        );
    }
    if let Some(tls) = &mut tls {
        tls.check_trust(&shared, &client.host.clone(), session.port)
            .await?;
        client.note("The secure connection is up.");
    } else {
        client.note("This connection is not encrypted: anything sent, including the password, can be read on the network.");
    }
    client.tls = tls;
    sign_in(&mut client, &shared, username, &session.host).await?;
    if secure {
        client.expect(&shared, "PBSZ 0").await?;
        client.expect(&shared, "PROT P").await?;
        client.protect_data = true;
    }
    client.expect(&shared, "TYPE I").await?;
    let features = client.command(&shared, "FEAT").await?;
    if features.code == 211 {
        let upper = features.text.to_ascii_uppercase();
        client.mlsd = upper.lines().any(|line| {
            line.trim_start().starts_with("MLSD") || line.trim_start().starts_with("MLST")
        });
        client.epsv = upper
            .lines()
            .any(|line| line.trim_start().starts_with("EPSV"));
        if upper.lines().any(|line| line.trim() == "UTF8") {
            let _ = client.command(&shared, "OPTS UTF8 ON").await;
        }
    }
    let home = client.current_folder(&shared).await?;
    shared.update(|s| {
        s.home = home.clone();
        s.replace_supported = true;
        s.as_root = false;
    });
    client.show(&shared, &home).await?;
    shared.update(|s| {
        s.phase = "ready".into();
        s.message = "FTP connected.".into();
    });
    loop {
        let op = tokio::select! { biased;
            _ = async {
                loop {
                    let wake = shared.wake.notified();
                    tokio::pin!(wake);
                    wake.as_mut().enable();
                    if shared.stop.load(Ordering::SeqCst) {
                        return;
                    }
                    wake.await;
                }
            } => break,
            op = commands.recv() => match op {
                Some(op) => op,
                None => break,
            },
            _ = tokio::time::sleep(KEEP_ALIVE) => {
                shared.cancel.store(false, Ordering::SeqCst);
                client.expect(&shared, "NOOP").await.map_err(|error| format!("The FTP connection ended. {error}"))?;
                continue;
            }
        };
        // What another program does on the server shows up in the next listing.
        client.listed.clear();
        let outcome = perform(&mut client, &shared, op).await;
        // Whatever stopped that job, the conversation has to be back in step for the next.
        let settled = client.settle(&shared).await;
        finish_job(&shared, outcome);
        settled.map_err(|error| format!("The FTP connection ended. {error}"))?;
    }
    let _ = tokio::time::timeout(Duration::from_millis(500), client.command(&shared, "QUIT")).await;
    Ok(())
}

async fn sign_in(client: &mut Client, shared: &Shared, username: &str, host: &str) -> Result<()> {
    let anonymous = username.is_empty();
    let user = if anonymous { "anonymous" } else { username };
    safe_argument(user)?;
    for attempt in 0..MOST_ATTEMPTS {
        let reply = client.command(shared, &format!("USER {user}")).await?;
        if (200..300).contains(&reply.code) {
            return Ok(());
        }
        if reply.code != 331 {
            return Err(refusal(&reply));
        }
        let password = if anonymous {
            zeroize::Zeroizing::new("anonymous@".to_string())
        } else {
            let prefix = if attempt == 0 {
                ""
            } else {
                "That password was not accepted. "
            };
            shared
                .prompt(
                    "password",
                    host,
                    &format!("{prefix}Password for {user}@{host}"),
                    "",
                    false,
                )
                .await?
        };
        safe_argument(&password)
            .map_err(|_| "A password holding a line break cannot be sent.".to_string())?;
        client
            .send(
                shared,
                &format!("PASS {}", password.as_str()),
                "PASS ********",
            )
            .await?;
        let reply = client.read_reply(shared).await?;
        if (200..300).contains(&reply.code) {
            return Ok(());
        }
        if reply.code != 530 || anonymous {
            return Err(refusal(&reply));
        }
    }
    Err("The FTP server did not accept the password.".into())
}

async fn perform(client: &mut Client, shared: &Shared, op: Operation) -> Result<()> {
    let current = shared.inner.lock().unwrap().snapshot.path.clone();
    match op {
        Operation::FetchRemote { .. } => {
            Err("Only an SSH connection can fetch a file itself.".into())
        }
        Operation::DiskUsage { .. } => Err("Only an SSH connection can measure disk use.".into()),
        Operation::AttributesPreview { .. } | Operation::SetAttributes { .. } => {
            Err("Only an SSH connection can change permissions, owner and group.".into())
        }
        Operation::ServerCopy { .. } => {
            Err("Only an SSH connection can copy on the server.".into())
        }
        Operation::List { path } => client.show(shared, &resolve(&current, &path)?).await,
        Operation::Tree { path } => {
            let root = resolve(&current, &path)?;
            // The top folder has no entry of its own to look up; listing it is the check.
            if root != "/" {
                let found = client
                    .find(shared, &root)
                    .await?
                    .ok_or_else(|| format!("{root} is not on the server."))?;
                if found.kind != "directory" {
                    return Err(format!("{root} is not a folder."));
                }
            }
            let mut walk = super::compare::TreeWalk::new(shared, root);
            while let Some(folder) = walk.next(shared)? {
                let listed = client
                    .listing(shared, &folder)
                    .await
                    .map_err(|error| format!("Cannot read {folder}: {error}"))?;
                walk.add(&folder, listed)?;
            }
            walk.finish(shared);
            Ok(())
        }
        Operation::ListFolders { path } => {
            client
                .show_folders(shared, &resolve(&current, &path)?)
                .await
        }
        Operation::Upload {
            local,
            remote,
            overwrite,
        } => {
            upload_one(
                client,
                shared,
                &local,
                &resolve(&current, &remote)?,
                overwrite,
            )
            .await
        }
        Operation::UploadBatch {
            locals,
            remote,
            conflicts,
            follow_links,
        } => {
            upload_batch(
                client,
                shared,
                locals,
                resolve(&current, &remote)?,
                conflicts,
                follow_links,
            )
            .await
        }
        Operation::Download {
            remote,
            local,
            overwrite,
        } => {
            download_one(
                client,
                shared,
                &resolve(&current, &remote)?,
                &local,
                overwrite,
            )
            .await
        }
        Operation::DownloadFolder {
            follow_links: true, ..
        }
        | Operation::DownloadBatch {
            follow_links: true, ..
        } => Err(
            "FTP does not say where its links point, so links on an FTP server are not followed."
                .into(),
        ),
        Operation::DownloadFolder {
            remote,
            local,
            conflicts,
            ..
        } => {
            download_many(
                client,
                shared,
                vec![resolve(&current, &remote)?],
                local,
                conflicts,
            )
            .await
        }
        Operation::DownloadBatch {
            remotes,
            local,
            conflicts,
            ..
        } => {
            download_many(
                client,
                shared,
                resolve_all(&current, &remotes)?,
                local,
                conflicts,
            )
            .await
        }
        Operation::TypeText { .. } => Err("An FTP connection cannot type.".into()),
        Operation::Controls { .. } => Err("An FTP connection has no controls to read.".into()),
        Operation::Mkdir { path } => {
            let path = resolve(&current, &path)?;
            safe_argument(&path)?;
            client
                .expect(shared, &format!("MKD {path}"))
                .await
                .map(|_| ())
        }
        Operation::Rename { path, destination } => {
            client
                .rename(
                    shared,
                    &resolve(&current, &path)?,
                    &resolve(&current, &destination)?,
                )
                .await
        }
        Operation::Remove { path, directory } => {
            let path = resolve(&current, &path)?;
            safe_argument(&path)?;
            let verb = if directory { "RMD" } else { "DELE" };
            client
                .expect(shared, &format!("{verb} {path}"))
                .await
                .map(|_| ())
        }
        Operation::RemovePreview { paths } => {
            shared.update(|s| {
                s.job.batch = true;
                s.job.message = "Scanning the selected items…".into();
            });
            let scanned = scan_removal(client, shared, resolve_all(&current, &paths)?).await?;
            shared.update(|s| {
                s.job.item_count = scanned.summary.items;
                s.job.message = format!("{} items would be deleted.", scanned.summary.items);
                s.job.removal = Some(scanned.summary);
            });
            Ok(())
        }
        Operation::RemoveTree { paths, confirm } => {
            shared.update(|s| {
                s.job.batch = true;
                s.job.message = "Checking the selected items…".into();
            });
            let scanned = scan_removal(client, shared, resolve_all(&current, &paths)?).await?;
            if scanned.summary.confirm != confirm {
                return Err("The remote items changed since the preview, or it was not this one; nothing was deleted. Preview them again.".into());
            }
            remove_nodes(client, shared, scanned).await
        }
        Operation::ReadText { path, encoding } => {
            read_text(client, shared, resolve(&current, &path)?, encoding).await
        }
        Operation::WriteText {
            path,
            text,
            line_ending,
            bom,
            encoding,
            version,
            force,
        } => {
            write_text(
                client,
                shared,
                resolve(&current, &path)?,
                &text,
                line_ending,
                bom,
                encoding,
                version,
                force,
            )
            .await
        }
    }
}

async fn upload_one(
    client: &mut Client,
    shared: &Shared,
    local: &Path,
    remote: &str,
    overwrite: bool,
) -> Result<()> {
    let existing = client.find(shared, remote).await?;
    if existing.is_some() && !overwrite {
        return Err("The remote file already exists.".into());
    }
    if existing.as_ref().is_some_and(|entry| entry.kind != "file") {
        return Err("Only a regular file can be replaced.".into());
    }
    let metadata = std::fs::symlink_metadata(local)
        .map_err(|error| format!("Cannot read the local file: {error}"))?;
    if !metadata.is_file() {
        return Err("Only regular files can be uploaded this way.".into());
    }
    let mut file = std::fs::File::open(local)
        .map_err(|error| format!("Cannot read the local file: {error}"))?;
    client
        .store_staged(
            shared,
            remote,
            &mut file,
            Some(metadata.len()),
            existing.is_some(),
        )
        .await
        .map(|_| ())
}

async fn upload_batch(
    client: &mut Client,
    shared: &Shared,
    locals: Vec<PathBuf>,
    remote: String,
    mut policy: ConflictPolicy,
    follow_links: bool,
) -> Result<()> {
    let items = batch::plan(&locals, follow_links, || {
        shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst)
    })?;
    let total = items.iter().map(|item| item.size).sum::<u64>();
    shared.update(|s| {
        s.job.batch = true;
        s.job.total = Some(total);
        s.job.total_text = Some(total.to_string());
        s.job.transferred_text = "0".into();
        s.job.item_count = items.len() as u64;
    });
    let mut skipped_folders: Vec<String> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Upload cancelled; completed files remain.".into());
        }
        let path = format!("{}/{}", remote.trim_end_matches('/'), item.relative);
        safe_argument(&path)?;
        shared.update(|s| {
            s.job.item_index = index as u64 + 1;
            s.job.item_name = path.clone();
            s.job.file_transferred = 0;
            s.job.file_total = Some(item.size);
        });
        if skipped_folders
            .iter()
            .any(|folder| item.relative.starts_with(&format!("{folder}/")))
        {
            shared.update(|s| {
                s.job.skipped += 1;
                s.job.skipped_bytes += item.size;
            });
            continue;
        }
        let existing = client.find(shared, &path).await?;
        let merge = item.directory
            && existing
                .as_ref()
                .is_some_and(|entry| entry.kind == "directory");
        let mut replace = false;
        if existing.is_some() && !merge {
            let safe =
                !item.directory && existing.as_ref().is_some_and(|entry| entry.kind == "file");
            let message = if safe {
                "A remote file already exists."
            } else {
                "This destination cannot be replaced safely. Skip it or cancel the upload."
            };
            match decision(shared, &path, None, safe, message, &mut policy).await? {
                ConflictChoice::Skip => {
                    if item.directory {
                        skipped_folders.push(item.relative.clone());
                    }
                    shared.update(|s| {
                        s.job.skipped += 1;
                        s.job.skipped_bytes += item.size;
                    });
                    continue;
                }
                ConflictChoice::Replace => replace = true,
                ConflictChoice::Cancel => unreachable!(),
            }
        }
        if item.directory {
            if !merge {
                client.expect(shared, &format!("MKD {path}")).await?;
                client.forget(&path);
            }
        } else {
            let mut file = std::fs::File::open(&item.local)
                .map_err(|error| format!("Cannot read {}: {error}", item.local.display()))?;
            client
                .store_staged(shared, &path, &mut file, Some(item.size), replace)
                .await?;
        }
        shared.update(|s| {
            s.job.completed += 1;
            s.job.bytes_completed += item.size;
        });
    }
    let (completed, skipped) = {
        let inner = shared.inner.lock().unwrap();
        (inner.snapshot.job.completed, inner.snapshot.job.skipped)
    };
    shared.update(|s| s.job.message = format!("Uploaded {completed} items, skipped {skipped}."));
    Ok(())
}

async fn download_one(
    client: &mut Client,
    shared: &Shared,
    remote: &str,
    local: &Path,
    overwrite: bool,
) -> Result<()> {
    transfer::local_destination(local, overwrite)?;
    let entry = client
        .find(shared, remote)
        .await?
        .ok_or("That file is not on the server.")?;
    if entry.kind == "directory" {
        return Err("This is not a regular file. Use Download folder for folders.".into());
    }
    save_locally(
        client,
        shared,
        remote,
        local,
        overwrite,
        if entry.kind == "file" {
            entry.size
        } else {
            None
        },
    )
    .await
}

/// Received beside its destination, and only then published, as with SFTP.
async fn save_locally(
    client: &mut Client,
    shared: &Shared,
    remote: &str,
    local: &Path,
    overwrite: bool,
    total: Option<u64>,
) -> Result<()> {
    let parent = local.parent().ok_or("Choose a destination folder.")?;
    let temporary = parent.join(transfer::temporary_name());
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(&temporary)
        .map_err(|error| format!("Cannot create the local file: {error}"))?;
    let mut staged = transfer::LocalTemporary {
        path: temporary,
        file: Some(file),
        keep: false,
    };
    client
        .receive(shared, remote, staged.file.as_mut().unwrap(), total)
        .await?;
    let file = staged.file.as_ref().unwrap();
    file.sync_all().map_err(|error| error.to_string())?;
    staged.file.take();
    transfer::local_destination(local, overwrite)?;
    transfer::publish_local(&staged.path, local, overwrite)
}

struct Copy {
    remote: String,
    relative: Vec<String>,
    folder: bool,
    size: Option<u64>,
}

#[allow(clippy::too_many_arguments)]
async fn walk_copy(
    client: &mut Client,
    shared: &Shared,
    remote: &str,
    relative: Vec<String>,
    entry: &Entry,
    depth: usize,
    plan: &mut Vec<Copy>,
    not_copied: &mut Vec<String>,
) -> Result<()> {
    if plan.len() >= MOST_ITEMS || depth > MOST_DEPTH {
        return Err(
            "This selection exceeds 10,000 items or 64 folder levels; choose fewer.".into(),
        );
    }
    if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
        return Err("Download cancelled.".into());
    }
    if let Some(problem) = folder::local_name_problem(&entry.name, cfg!(windows)) {
        not_copied.push(format!("{remote}: {problem}"));
        return Ok(());
    }
    match entry.kind.as_str() {
        "directory" => {
            plan.push(Copy {
                remote: remote.to_string(),
                relative: relative.clone(),
                folder: true,
                size: None,
            });
            for child in client.listing(shared, remote).await? {
                let path = remote_join(remote, &child.name)?;
                let mut below = relative.clone();
                below.push(child.name.clone());
                Box::pin(walk_copy(
                    client,
                    shared,
                    &path,
                    below,
                    &child,
                    depth + 1,
                    plan,
                    not_copied,
                ))
                .await?;
            }
        }
        "file" => plan.push(Copy {
            remote: remote.to_string(),
            relative,
            folder: false,
            size: entry.size,
        }),
        "link" => not_copied.push(format!("{remote}: links are not followed")),
        _ => not_copied.push(format!("{remote}: not a regular file or folder")),
    }
    Ok(())
}

async fn download_many(
    client: &mut Client,
    shared: &Shared,
    remotes: Vec<String>,
    local: PathBuf,
    mut policy: ConflictPolicy,
) -> Result<()> {
    let metadata = std::fs::symlink_metadata(&local)
        .map_err(|error| format!("Cannot use the local destination: {error}"))?;
    if !metadata.is_dir() {
        return Err("Choose an existing local destination folder.".into());
    }
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Scanning the selected items…".into();
    });
    let mut plan = Vec::new();
    let mut not_copied = Vec::new();
    for remote in &remotes {
        let entry = client
            .find(shared, remote)
            .await?
            .ok_or_else(|| format!("{remote} is not on the server."))?;
        let name = entry.name.clone();
        walk_copy(
            client,
            shared,
            remote,
            vec![name],
            &entry,
            0,
            &mut plan,
            &mut not_copied,
        )
        .await?;
    }
    let total: u64 = plan.iter().filter_map(|item| item.size).sum();
    shared.update(|s| {
        s.job.total = Some(total);
        s.job.total_text = Some(total.to_string());
        s.job.transferred_text = "0".into();
        s.job.item_count = plan.len() as u64;
        s.job.not_copied = not_copied.len() as u64;
        s.job.not_copied_items = not_copied.iter().take(20).cloned().collect();
    });
    let mut skipped_folders: Vec<&Copy> = Vec::new();
    for (index, item) in plan.iter().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Download cancelled; completed files remain.".into());
        }
        let destination = item
            .relative
            .iter()
            .fold(local.clone(), |path, part| path.join(part));
        shared.update(|s| {
            s.job.item_index = index as u64 + 1;
            s.job.item_name = item.remote.clone();
            s.job.file_transferred = 0;
            s.job.file_total = item.size;
        });
        let blocked = skipped_folders
            .iter()
            .any(|folder| item.relative.starts_with(&folder.relative));
        let size = item.size.unwrap_or(0);
        if blocked {
            shared.update(|s| {
                s.job.skipped += 1;
                s.job.skipped_bytes += size;
            });
            continue;
        }
        let present = std::fs::symlink_metadata(&destination);
        if item.folder {
            match present {
                Ok(existing) if existing.is_dir() && !existing.file_type().is_symlink() => {}
                Ok(_) => {
                    let text = destination.display().to_string();
                    decision(shared, &item.remote, Some(&text), false, "A local item that is not a folder is in the way. Skip it or cancel the download.", &mut policy).await?;
                    skipped_folders.push(item);
                    shared.update(|s| s.job.skipped += 1);
                    continue;
                }
                Err(_) => std::fs::create_dir(&destination)
                    .map_err(|error| format!("Cannot create {}: {error}", destination.display()))?,
            }
        } else {
            let mut overwrite = false;
            if let Ok(existing) = present {
                let safe = existing.is_file() && !existing.file_type().is_symlink();
                let text = destination.display().to_string();
                let message = if safe {
                    "A local file already exists."
                } else {
                    "This local item cannot be replaced safely. Skip it or cancel the download."
                };
                match decision(
                    shared,
                    &item.remote,
                    Some(&text),
                    safe,
                    message,
                    &mut policy,
                )
                .await?
                {
                    ConflictChoice::Skip => {
                        shared.update(|s| {
                            s.job.skipped += 1;
                            s.job.skipped_bytes += size;
                        });
                        continue;
                    }
                    ConflictChoice::Replace => overwrite = true,
                    ConflictChoice::Cancel => unreachable!(),
                }
            }
            save_locally(
                client,
                shared,
                &item.remote,
                &destination,
                overwrite,
                item.size,
            )
            .await?;
        }
        shared.update(|s| {
            s.job.completed += 1;
            s.job.bytes_completed += size;
        });
    }
    let (completed, skipped) = {
        let inner = shared.inner.lock().unwrap();
        (inner.snapshot.job.completed, inner.snapshot.job.skipped)
    };
    shared.update(|s| {
        s.job.message = format!(
            "Downloaded {completed} items, skipped {skipped}, did not copy {}.",
            not_copied.len()
        )
    });
    Ok(())
}

struct Scan {
    /// Parents first; deletion walks it backwards.
    nodes: Vec<remove::Node>,
    summary: remove::RemovalSummary,
}

async fn scan_removal(client: &mut Client, shared: &Shared, paths: Vec<String>) -> Result<Scan> {
    let home = shared.inner.lock().unwrap().snapshot.home.clone();
    let roots = remove::outermost(paths);
    let mut scan = Scan {
        nodes: Vec::new(),
        summary: remove::RemovalSummary::default(),
    };
    for (index, root) in roots.iter().enumerate() {
        if remove::protected(root, &home) {
            return Err("The home folder and what contains it cannot be deleted this way.".into());
        }
        let entry = client
            .find(shared, root)
            .await?
            .ok_or_else(|| format!("{root} is not on the server; nothing was deleted."))?;
        scan_node(client, shared, root, &entry, index, 0, &mut scan).await?;
    }
    scan.summary.bytes_text = scan.summary.bytes.to_string();
    scan.summary.roots = roots.iter().take(20).cloned().collect();
    scan.summary.confirm = remove::confirm_value(&scan.nodes, &scan.summary);
    Ok(scan)
}

async fn scan_node(
    client: &mut Client,
    shared: &Shared,
    path: &str,
    entry: &Entry,
    root: usize,
    depth: usize,
    scan: &mut Scan,
) -> Result<()> {
    if scan.nodes.len() >= MOST_ITEMS || depth > MOST_DEPTH {
        return Err(
            "This selection exceeds 10,000 items or 64 folder levels; nothing was deleted.".into(),
        );
    }
    if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
        return Err("Delete cancelled while scanning; nothing was deleted.".into());
    }
    safe_argument(path)?;
    let folder = entry.kind == "directory";
    remove::count(
        &mut scan.summary,
        match entry.kind.as_str() {
            "directory" => 0x4000,
            "file" => 0x8000,
            "link" => 0xa000,
            _ => 0,
        },
        entry.size,
    );
    scan.nodes.push(remove::Node {
        path: path.to_string(),
        root,
        folder,
    });
    if folder {
        let children = client
            .listing(shared, path)
            .await
            .map_err(|error| format!("Cannot read {path}; nothing was deleted. {error}"))?;
        for child in children {
            let below = remote_join(path, &child.name)?;
            Box::pin(scan_node(
                client,
                shared,
                &below,
                &child,
                root,
                depth + 1,
                scan,
            ))
            .await?;
        }
    }
    Ok(())
}

async fn remove_nodes(client: &mut Client, shared: &Shared, scan: Scan) -> Result<()> {
    let count = scan.nodes.len() as u64;
    shared.update(|s| s.job.item_count = count);
    for (index, node) in scan.nodes.iter().rev().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err(format!("Delete cancelled after {index} of {count} items."));
        }
        shared.update(|s| {
            s.job.item_index = index as u64 + 1;
            s.job.item_name = node.path.clone();
            s.job.completed = index as u64;
        });
        let verb = if node.folder { "RMD" } else { "DELE" };
        client
            .expect(shared, &format!("{verb} {}", node.path))
            .await
            .map_err(|error| {
                format!(
                    "Deleted {index} of {count} items, then {}: {error}",
                    node.path
                )
            })?;
    }
    shared.update(|s| {
        s.job.completed = count;
        s.job.message = format!("Deleted {count} items.");
        s.job.removal = Some(scan.summary);
    });
    Ok(())
}

async fn read_bytes(client: &mut Client, shared: &Shared, path: &str) -> Result<Vec<u8>> {
    let mut bytes = BoundedBytes::default();
    client.receive(shared, path, &mut bytes, None).await?;
    Ok(bytes.0)
}

/// So that a server claiming a small file cannot fill memory.
#[derive(Default)]
struct BoundedBytes(Vec<u8>);

impl std::io::Write for BoundedBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if (self.0.len() + bytes.len()) as u64 > MAX_TEXT_BYTES {
            return Err(std::io::Error::other(
                "The editor handles text files up to 4 MiB.",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn read_text(
    client: &mut Client,
    shared: &Shared,
    path: String,
    encoding: Option<edit::Encoding>,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Opening…".into();
    });
    let entry = client
        .find(shared, &path)
        .await?
        .ok_or("That file is not on the server.")?;
    if entry.kind == "directory" {
        return Err("Only regular files can be edited.".into());
    }
    if entry.size.is_some_and(|size| size > MAX_TEXT_BYTES) {
        return Err(
            "The editor handles text files up to 4 MiB. Download larger files instead.".into(),
        );
    }
    let bytes = read_bytes(client, shared, &path).await?;
    edit::publish_text(shared, path, &bytes, encoding)
}

#[allow(clippy::too_many_arguments)]
async fn write_text(
    client: &mut Client,
    shared: &Shared,
    path: String,
    text: &str,
    line_ending: LineEnding,
    bom: bool,
    encoding: edit::Encoding,
    version: Option<String>,
    force: bool,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Saving…".into();
    });
    let bytes = edit::encode(text, line_ending, bom, encoding)?;
    let existing = client.find(shared, &path).await?;
    match (&version, &existing) {
        (None, Some(_)) => return Err("A file with this name already exists on the server.".into()),
        (Some(_), None) if !force => {
            return edit::conflict(
                shared,
                &path,
                "This file no longer exists on the server. Nothing was written.",
            );
        }
        (Some(expected), Some(_)) if !force => {
            let current = read_bytes(client, shared, &path).await?;
            if edit::version_of(&current) != *expected {
                return edit::conflict(
                    shared,
                    &path,
                    "This file changed on the server since you opened it. Nothing was written.",
                );
            }
        }
        _ => {}
    }
    let size = bytes.len() as u64;
    let mut reader = std::io::Cursor::new(bytes.clone());
    client
        .store_staged(shared, &path, &mut reader, Some(size), existing.is_some())
        .await?;
    edit::saved(shared, path, &bytes);
    Ok(())
}
