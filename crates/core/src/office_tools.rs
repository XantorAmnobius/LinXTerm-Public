//! The Tools panel's editors and the rest of its network utilities: a text editor
//! and a hex editor for files on this computer, a TLS certificate check of a server, and a subnet
//! calculator. Editing a file saves only if it is as it was when opened, and writes a new copy
//! beside it that then takes its place, so a failure never leaves half a file.
use crate::sftp::edit::{self, LineEnding, LocalText};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

/// The hex editor works on files up to this size, read whole.
pub const MOST_HEX_BYTES: u64 = 64 * 1024 * 1024;

fn read_whole(path: &Path, most: u64, too_big: &str) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file.", path.display()));
    }
    if meta.len() > most {
        return Err(too_big.to_string());
    }
    std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
}

/// Writes `bytes` to a new file beside `path`, then puts it in `path`'s place, keeping who may read
/// and change it. A link stays a link: the file it leads to is what changes. A failure leaves the
/// original untouched.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = real.as_path();
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().ok_or("Choose a file.")?.to_string_lossy();
    let staged: PathBuf = folder.join(format!(".{name}.linxterm-save"));
    // One that an earlier failure left, or anyone put there, is never written into.
    let _ = std::fs::remove_file(&staged);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if path.exists() {
        // Nobody else reads it before it has the original's permissions.
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let written = options
        .open(&staged)
        .and_then(|mut file| std::io::Write::write_all(&mut file, bytes));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("Cannot write beside {}: {e}", path.display()));
    }
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&staged, meta.permissions());
    }
    take_place(&staged, path).map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        format!("Cannot save {}: {e}", path.display())
    })
}

/// Puts `staged` in `path`'s place. Windows' own call for it keeps the permissions and attributes the
/// file had; where that cannot be done, as on some network drives, the file is only renamed.
#[cfg(windows)]
fn take_place(staged: &Path, path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (to, from) = (wide(path), wide(staged));
    // SAFETY: both names end in a zero and outlive the call; the others may be null.
    let done = path.exists()
        && unsafe {
            ReplaceFileW(
                to.as_ptr(),
                from.as_ptr(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            )
        } != 0;
    if done {
        return Ok(());
    }
    std::fs::rename(staged, path)
}
#[cfg(not(windows))]
fn take_place(staged: &Path, path: &Path) -> std::io::Result<()> {
    std::fs::rename(staged, path)
}

fn unchanged(bytes: &[u8], expected: &str, path: &Path) -> Result<(), String> {
    if edit::local_version(bytes) != expected {
        return Err(format!(
            "{} changed since it was opened. Open it again, then make your change.",
            path.display()
        ));
    }
    Ok(())
}

/// A text file on this computer, in the encoding found or the one chosen.
pub fn open_text(path: &Path, encoding: Option<&str>) -> Result<LocalText, String> {
    let bytes = read_whole(
        path,
        edit::MAX_TEXT_BYTES,
        "The text editor opens files up to 4 MiB.",
    )?;
    edit::open_local_text(&bytes, encoding)
}

/// Saves edited text if the file is as it was when opened (`version`).
pub fn save_text(
    path: &Path,
    text: &str,
    version: &str,
    encoding: &str,
    line_ending: LineEnding,
    bom: bool,
) -> Result<String, String> {
    let bytes = edit::save_local_text(text, line_ending, bom, encoding)?;
    if path.exists() {
        let now = read_whole(
            path,
            edit::MAX_TEXT_BYTES,
            "The file grew past 4 MiB since it was opened.",
        )?;
        unchanged(&now, version, path)?;
    } else if !version.is_empty() {
        return Err(format!(
            "{} was removed since it was opened.",
            path.display()
        ));
    }
    replace(path, &bytes)?;
    Ok(edit::local_version(&bytes))
}

/// A file opened in the hex editor: its size and what it was, to save against.
#[derive(Debug, Serialize, PartialEq)]
pub struct HexFile {
    pub size: u64,
    pub version: String,
}

pub fn open_hex(path: &Path) -> Result<HexFile, String> {
    let bytes = read_whole(
        path,
        MOST_HEX_BYTES,
        "The hex editor opens files up to 64 MiB.",
    )?;
    Ok(HexFile {
        size: bytes.len() as u64,
        version: edit::local_version(&bytes),
    })
}

/// Changed bytes, each at its offset, written if the file is as it was when opened. The size stays
/// the same: bytes are replaced, not inserted.
pub fn save_hex(path: &Path, version: &str, changes: &[(u64, u8)]) -> Result<String, String> {
    if changes.is_empty() {
        return Err("No byte has changed.".into());
    }
    let mut bytes = read_whole(
        path,
        MOST_HEX_BYTES,
        "The file grew past 64 MiB since it was opened.",
    )?;
    unchanged(&bytes, version, path)?;
    for (offset, value) in changes {
        let at = usize::try_from(*offset)
            .ok()
            .filter(|o| *o < bytes.len())
            .ok_or_else(|| {
                format!(
                    "Byte {offset} is past the end of the file, which has {} bytes.",
                    bytes.len()
                )
            })?;
        bytes[at] = *value;
    }
    replace(path, &bytes)?;
    Ok(edit::local_version(&bytes))
}

/// Reads "41 0a ff" or "410aff" as bytes, for the hex editor's typed changes.
pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.is_empty()
        || !digits.len().is_multiple_of(2)
        || !digits.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Type bytes as pairs of hex digits, such as 41 0a ff.".into());
    }
    Ok((0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap())
        .collect())
}

/// What the subnet calculator shows for an address and prefix.
#[derive(Debug, Serialize, PartialEq)]
pub struct Subnet {
    pub version: u8,
    pub address: String,
    pub prefix: u8,
    pub network: String,
    /// IPv4 only: the mask and its wildcard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub netmask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wildcard: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broadcast: Option<String>,
    pub first_host: String,
    pub last_host: String,
    /// How many addresses hosts can use, as text: IPv6 counts can be larger than any number type.
    pub hosts: String,
}

/// "192.168.1.10/24", "10.0.0.1 255.255.0.0" or "2001:db8::1/64".
pub fn subnet(text: &str) -> Result<Subnet, String> {
    let text = text.trim();
    let (address, prefix) = match text.split_once('/') {
        Some((a, p)) => (a.trim(), Some(p.trim())),
        None => match text.split_once(char::is_whitespace) {
            Some((a, m)) => (a.trim(), Some(m.trim())),
            None => (text, None),
        },
    };
    let ip: IpAddr = address
        .parse()
        .map_err(|_| format!("{address} is not an IPv4 or IPv6 address."))?;
    match ip {
        IpAddr::V4(v4) => {
            let prefix = match prefix {
                None => 32,
                Some(p) if p.contains('.') => {
                    let mask: Ipv4Addr = p.parse().map_err(|_| format!("{p} is not a netmask."))?;
                    let bits = u32::from(mask);
                    if bits.leading_ones() + bits.trailing_zeros() != 32 {
                        return Err(format!("{p} is not a netmask: its ones must come first."));
                    }
                    bits.leading_ones() as u8
                }
                Some(p) => p
                    .parse::<u8>()
                    .ok()
                    .filter(|n| *n <= 32)
                    .ok_or("An IPv4 prefix is 0 to 32.")?,
            };
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - u32::from(prefix))
            };
            let network = u32::from(v4) & mask;
            let broadcast = network | !mask;
            let (first, last, hosts) = match prefix {
                32 => (network, network, 1u64),
                31 => (network, broadcast, 2),
                _ => (
                    network + 1,
                    broadcast - 1,
                    (u64::from(!mask) + 1).saturating_sub(2),
                ),
            };
            Ok(Subnet {
                version: 4,
                address: v4.to_string(),
                prefix,
                network: Ipv4Addr::from(network).to_string(),
                netmask: Some(Ipv4Addr::from(mask).to_string()),
                wildcard: Some(Ipv4Addr::from(!mask).to_string()),
                broadcast: (prefix < 31).then(|| Ipv4Addr::from(broadcast).to_string()),
                first_host: Ipv4Addr::from(first).to_string(),
                last_host: Ipv4Addr::from(last).to_string(),
                hosts: hosts.to_string(),
            })
        }
        IpAddr::V6(v6) => {
            let prefix = match prefix {
                None => 128,
                Some(p) => p
                    .parse::<u8>()
                    .ok()
                    .filter(|n| *n <= 128)
                    .ok_or("An IPv6 prefix is 0 to 128.")?,
            };
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - u32::from(prefix))
            };
            let network = u128::from(v6) & mask;
            let last = network | !mask;
            let hosts = if prefix == 0 {
                "340282366920938463463374607431768211456".to_string()
            } else {
                (!mask + 1).to_string()
            };
            Ok(Subnet {
                version: 6,
                address: v6.to_string(),
                prefix,
                network: Ipv6Addr::from(network).to_string(),
                netmask: None,
                wildcard: None,
                broadcast: None,
                first_host: Ipv6Addr::from(network).to_string(),
                last_host: Ipv6Addr::from(last).to_string(),
                hosts,
            })
        }
    }
}

/// A server's certificate, as the check shows it.
#[derive(Debug, Serialize, Default)]
pub struct Certificate {
    pub subject: String,
    pub issuer: String,
    pub names: Vec<String>,
    pub not_before: String,
    pub not_after: String,
    /// Days until it expires; negative once it has.
    pub days_left: i64,
    pub sha256: String,
    pub serial: String,
}

/// What the certificate check found.
#[derive(Debug, Serialize, Default)]
pub struct CertificateCheck {
    pub host: String,
    pub port: u16,
    /// Whether this computer's trusted authorities vouch for it under that name.
    pub trusted: bool,
    /// Why not, when it is not.
    pub problem: String,
    pub protocol: String,
    pub cipher: String,
    /// The server's certificate first, then those it sent to vouch for it.
    pub chain: Vec<Certificate>,
}

fn describe(der: &[u8], now: i64) -> Certificate {
    use sha2::Digest;
    let sha256 = sha2::Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    match x509_parser::parse_x509_certificate(der) {
        Ok((_, cert)) => {
            let names = cert
                .subject_alternative_name()
                .ok()
                .flatten()
                .map(|ext| {
                    ext.value
                        .general_names
                        .iter()
                        .map(|n| match n {
                            x509_parser::extensions::GeneralName::DNSName(d) => d.to_string(),
                            x509_parser::extensions::GeneralName::IPAddress(ip) => match ip.len() {
                                4 => Ipv4Addr::new(ip[0], ip[1], ip[2], ip[3]).to_string(),
                                16 => {
                                    Ipv6Addr::from(<[u8; 16]>::try_from(*ip).unwrap()).to_string()
                                }
                                _ => String::new(),
                            },
                            other => other.to_string(),
                        })
                        .filter(|n| !n.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let until = cert.validity().not_after.timestamp();
            Certificate {
                subject: cert.subject().to_string(),
                issuer: cert.issuer().to_string(),
                names,
                not_before: cert.validity().not_before.to_string(),
                not_after: cert.validity().not_after.to_string(),
                days_left: (until - now).div_euclid(86_400),
                sha256,
                serial: cert.raw_serial_as_string(),
            }
        }
        Err(_) => Certificate {
            subject: "(not readable as X.509)".into(),
            sha256,
            ..Default::default()
        },
    }
}

/// Connects to `host:port` over TLS, takes the certificates the server sends whatever they are, and
/// says whether this computer's trusted authorities vouch for them under that name. Nothing is sent
/// after the handshake.
pub fn check_certificate(host: &str, port: u16) -> Result<CertificateCheck, String> {
    use rustls::pki_types::ServerName;
    use std::sync::{Arc, Mutex};
    let host = host.trim().trim_matches(['[', ']']);
    crate::net_tools::checked_host(host)?;
    if port == 0 {
        return Err("Choose a port, such as 443.".into());
    }
    let name = ServerName::try_from(host.to_string())
        .map_err(|_| format!("{host} is not a host name."))?;
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    let provider = crate::web_fetch::tls_provider();
    let strict = rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        provider.clone(),
    )
    .build()
    .map_err(|e| format!("This computer's trusted authorities could not be read: {e}"))?;
    let seen = Arc::new(Mutex::new((Vec::<Vec<u8>>::new(), String::new())));
    let verifier = Arc::new(Recorder {
        strict,
        seen: seen.clone(),
    });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let mut connection =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    let mut socket = crate::reach::connect(host, port, std::time::Duration::from_secs(10))?;
    let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    let _ = socket.set_write_timeout(Some(std::time::Duration::from_secs(15)));
    while connection.is_handshaking() {
        connection
            .complete_io(&mut socket)
            .map_err(|e| format!("The TLS handshake with {host}:{port} failed: {e}"))?;
    }
    let (chain, problem) = seen.lock().map(|s| s.clone()).unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Ok(CertificateCheck {
        host: host.to_string(),
        port,
        trusted: problem.is_empty(),
        problem,
        protocol: connection
            .protocol_version()
            .map(|v| format!("{v:?}").replace('_', "."))
            .unwrap_or_default(),
        cipher: connection
            .negotiated_cipher_suite()
            .map(|c| format!("{:?}", c.suite()))
            .unwrap_or_default(),
        chain: chain.iter().map(|der| describe(der, now)).collect(),
    })
}

/// Takes every certificate, keeping them and what the strict check said about them.
#[derive(Debug)]
struct Recorder {
    strict: std::sync::Arc<rustls::client::WebPkiServerVerifier>,
    seen: std::sync::Arc<std::sync::Mutex<(Vec<Vec<u8>>, String)>>,
}

impl rustls::client::danger::ServerCertVerifier for Recorder {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        intermediates: &[rustls::pki_types::CertificateDer<'_>],
        server_name: &rustls::pki_types::ServerName<'_>,
        ocsp: &[u8],
        now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let verdict =
            self.strict
                .verify_server_cert(end_entity, intermediates, server_name, ocsp, now);
        if let Ok(mut seen) = self.seen.lock() {
            seen.0 = std::iter::once(end_entity)
                .chain(intermediates)
                .map(|c| c.as_ref().to_vec())
                .collect();
            seen.1 = verdict.err().map(|e| e.to_string()).unwrap_or_default();
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.strict.verify_tls12_signature(message, cert, dss)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.strict.verify_tls13_signature(message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.strict.supported_verify_schemes()
    }
}
