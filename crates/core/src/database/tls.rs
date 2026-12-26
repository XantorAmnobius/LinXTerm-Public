//! TLS for database connections. `verify` checks the certificate and name against this computer's
//! trusted certificates and refuses otherwise. `prefer` and `require` encrypt without refusing a
//! certificate this computer does not trust, as database clients usually do; the connection says
//! whether it was trusted, with its fingerprint, so a person can tell.
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// What the server showed.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub fingerprint: String,
    pub trusted: bool,
}

#[derive(Debug)]
struct Checker {
    system: Option<Arc<rustls::client::WebPkiServerVerifier>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
    refuse_untrusted: bool,
    /// A certificate a person accepted by its fingerprint, trusted though this computer is not.
    accepted: String,
    seen: Arc<Mutex<Seen>>,
}

pub(crate) fn fingerprint(certificate: &[u8]) -> String {
    let digest = Sha256::digest(certificate);
    let parts: Vec<String> = digest.iter().map(|b| format!("{b:02X}")).collect();
    format!("SHA256:{}", parts.join(":"))
}

impl ServerCertVerifier for Checker {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let checked = match &self.system {
            Some(system) => system
                .verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
                .map(|_| ()),
            None => Err(rustls::Error::General(
                "This computer's trusted certificates could not be read.".into(),
            )),
        };
        let shown = fingerprint(end_entity.as_ref());
        let accepted = !self.accepted.is_empty() && shown == self.accepted;
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Seen {
                fingerprint: shown,
                trusted: checked.is_ok(),
            };
        }
        match checked {
            Err(error) if self.refuse_untrusted && !accepted => Err(error),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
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
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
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

/// A client configuration for `mode` (prefer, require or verify), and what the server showed.
pub fn config(mode: &str) -> Result<(rustls::ClientConfig, Arc<Mutex<Seen>>), String> {
    checked_config(mode == "verify", "")
}

/// A client configuration that trusts what this computer trusts, and a certificate a person
/// accepted by its fingerprint (`SHA256:..`); any other is refused. What the server showed is kept.
pub fn accepting_config(
    accepted: &str,
) -> Result<(rustls::ClientConfig, Arc<Mutex<Seen>>), String> {
    checked_config(true, accepted)
}

fn checked_config(
    refuse_untrusted: bool,
    accepted: &str,
) -> Result<(rustls::ClientConfig, Arc<Mutex<Seen>>), String> {
    let provider = crate::web_fetch::tls_provider();
    let mut roots = rustls::RootCertStore::empty();
    let (_added, _ignored) =
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    let system = rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        provider.clone(),
    )
    .build()
    .ok();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let checker = Arc::new(Checker {
        system,
        provider: provider.clone(),
        refuse_untrusted,
        accepted: accepted.to_string(),
        seen: seen.clone(),
    });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(checker)
        .with_no_client_auth();
    Ok((config, seen))
}

/// How the connection was protected, in words.
pub fn describe(mode: &str, seen: &Seen) -> String {
    if seen.fingerprint.is_empty() {
        return if mode == "off" {
            "Not encrypted: chosen in the session.".into()
        } else {
            "Not encrypted: the server offered no encryption.".into()
        };
    }
    if seen.trusted {
        "Encrypted; the certificate is trusted by this computer.".into()
    } else {
        format!(
            "Encrypted; the certificate is not trusted by this computer ({}).",
            seen.fingerprint
        )
    }
}
