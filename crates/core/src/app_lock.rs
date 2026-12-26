//! Signing in to LinXTerm itself: when it starts and to unlock it. A login
//! password of its own (not the master password that guards saved secrets), a code from an
//! authenticator app (TOTP, RFC 6238: Duo Mobile, Google or Microsoft Authenticator and others
//! scan the same QR code), or both; and one-time recovery codes for when the phone or the password
//! is lost. Kept in `app-lock.json` beside the workspace: the password only as an Argon2id hash,
//! the recovery codes only as salted hashes. The authenticator's secret has to be kept as it is,
//! since codes are worked out from it; the file is the account's own (0600 on Unix).
//!
//! This guards the window, not the disk: someone who can change the account's files can remove
//! this one. Passwords for connections stay in the system's vault or LinXTerm's master-password
//! file, as before.
use argon2::{Algorithm, Argon2, Params, Version};
use ring::hmac;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub const FILE: &str = "app-lock.json";
pub const FORMAT: &str = "linxterm-app-lock";
/// Recovery codes made at a time.
pub const RECOVERY_CODES: usize = 8;
/// Wrong answers allowed before waiting, and the longest wait, in seconds.
const FREE_TRIES: u32 = 5;
const LONGEST_WAIT: u64 = 900;
const PERIOD: u64 = 30;
const DIGITS: u32 = 6;
const SECRET_BYTES: usize = 20;
pub const MOST_PASSWORD_CHARS: usize = 256;
pub const FEWEST_PASSWORD_CHARS: usize = 8;
/// Minutes without use before LinXTerm locks itself, at most (a day).
pub const LONGEST_IDLE_MINUTES: u32 = 1440;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct PasswordHash {
    memory_kib: u32,
    iterations: u32,
    salt: String,
    hash: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Totp {
    /// Base32, as the authenticator app shows it.
    secret: String,
    /// The last 30-second step a code was taken for: a code is taken once.
    #[serde(default)]
    last_step: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AppLock {
    format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<PasswordHash>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    totp: Option<Totp>,
    /// Salt for the recovery codes' hashes, and the hashes of those not yet used.
    #[serde(default)]
    recovery_salt: String,
    #[serde(default)]
    recovery: Vec<String>,
    /// Asked for when LinXTerm starts.
    #[serde(default)]
    pub at_start: bool,
    /// Locks itself after this many minutes without use; none never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_minutes: Option<u32>,
    /// Wrong answers in a row, and until when (seconds since 1970) none is taken.
    #[serde(default)]
    failures: u32,
    #[serde(default)]
    wait_until: u64,
}

/// What a person sees of the settings: never a secret.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct State {
    pub password: bool,
    pub authenticator: bool,
    pub recovery_left: usize,
    pub at_start: bool,
    pub idle_minutes: Option<u32>,
    /// Whether anything is set up to sign in with.
    pub configured: bool,
    /// Seconds to wait before another try, after too many wrong ones.
    pub wait_seconds: u64,
}

/// A new authenticator, shown once to be scanned, and taken only once a code from it is given.
#[derive(Clone, Debug, Serialize)]
pub struct Setup {
    pub secret: String,
    pub uri: String,
    /// The QR code of `uri`, as an SVG picture.
    pub qr_svg: String,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            out.push(BASE32[((buffer >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(BASE32[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn unbase32(text: &str) -> Option<Vec<u8>> {
    let (mut buffer, mut bits, mut out) = (0u32, 0u32, Vec::new());
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '=') {
        let value = BASE32
            .iter()
            .position(|&b| b as char == c.to_ascii_uppercase())? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            out.push(((buffer >> (bits - 8)) & 0xff) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

/// The code for a 30-second step, as RFC 6238 works it out with HMAC-SHA1 and six digits.
pub fn code_at(secret: &[u8], step: u64) -> u32 {
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret);
    let tag = hmac::sign(&key, &step.to_be_bytes());
    let digest = tag.as_ref();
    let offset = (digest[digest.len() - 1] & 0x0f) as usize;
    let value = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    value % 10u32.pow(DIGITS)
}

fn derive(
    password: &str,
    salt: &[u8],
    memory_kib: u32,
    iterations: u32,
) -> Result<Zeroizing<[u8; 32]>, String> {
    if !(8_192..=262_144).contains(&memory_kib) || !(1..=8).contains(&iterations) {
        return Err("This sign-in file's settings are not supported.".into());
    }
    let params = Params::new(memory_kib, iterations, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| e.to_string())?;
    Ok(key)
}

/// Equal without telling how far the bytes agree.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn recovery_hash(salt: &str, code: &str) -> String {
    let normal: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let digest = ring::digest::digest(&ring::digest::SHA256, format!("{salt}:{normal}").as_bytes());
    hex(digest.as_ref())
}

/// A QR code of `text` as an SVG picture, dark on white with the quiet zone QR readers need.
pub fn qr_svg(text: &str) -> Result<String, String> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    let width = code.width();
    let colours = code.to_colors();
    let quiet = 4;
    let size = width + 2 * quiet;
    let mut path = String::new();
    for (i, colour) in colours.iter().enumerate() {
        if *colour == qrcode::Color::Dark {
            let (x, y) = (i % width + quiet, i / width + quiet);
            path.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><rect width=\"{size}\" height=\"{size}\" fill=\"#ffffff\"/><path d=\"{path}\" fill=\"#000000\"/></svg>"
    ))
}

impl AppLock {
    pub fn path(directory: &Path) -> PathBuf {
        directory.join(FILE)
    }
    /// The settings in a data folder; none set up when there is no file. A damaged file is an
    /// error, not an open door: LinXTerm then asks for a recovery code it cannot check, and says why.
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = Self::path(directory);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::fresh()),
            Err(e) => return Err(format!("The sign-in settings could not be read: {e}")),
        };
        if text.len() > 65_536 {
            return Err("The sign-in settings file is too large.".into());
        }
        let lock: Self = serde_json::from_str(&text)
            .map_err(|_| "The sign-in settings file is damaged.".to_string())?;
        if lock.format != FORMAT {
            return Err("The sign-in settings file is not LinXTerm's.".into());
        }
        Ok(lock)
    }
    fn fresh() -> Self {
        Self {
            format: FORMAT.into(),
            ..Default::default()
        }
    }
    pub fn save(&self, directory: &Path) -> Result<(), String> {
        let path = Self::path(directory);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&path, &text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    pub fn configured(&self) -> bool {
        self.password.is_some() || self.totp.is_some()
    }
    /// Whether LinXTerm asks before it shows anything at the start.
    pub fn required_at_start(&self) -> bool {
        self.at_start && self.configured()
    }
    pub fn state(&self, now: u64) -> State {
        State {
            password: self.password.is_some(),
            authenticator: self.totp.is_some(),
            recovery_left: self.recovery.len(),
            at_start: self.at_start,
            idle_minutes: self.idle_minutes,
            configured: self.configured(),
            wait_seconds: self.wait_until.saturating_sub(now),
        }
    }
    pub fn set_password(&mut self, password: &str) -> Result<(), String> {
        let count = password.chars().count();
        if !(FEWEST_PASSWORD_CHARS..=MOST_PASSWORD_CHARS).contains(&count) {
            return Err(format!(
                "Choose a login password of {FEWEST_PASSWORD_CHARS} to {MOST_PASSWORD_CHARS} characters."
            ));
        }
        let salt = random::<16>()?;
        let (memory_kib, iterations) = (65_536, 3);
        let key = derive(password, &salt, memory_kib, iterations)?;
        self.password = Some(PasswordHash {
            memory_kib,
            iterations,
            salt: hex(&salt),
            hash: hex(key.as_ref()),
        });
        Ok(())
    }
    pub fn remove_password(&mut self) {
        self.password = None;
        self.settle();
    }
    fn password_matches(&self, password: &str) -> bool {
        let Some(stored) = &self.password else {
            return false;
        };
        let (Some(salt), Some(hash)) = (unhex(&stored.salt), unhex(&stored.hash)) else {
            return false;
        };
        derive(password, &salt, stored.memory_kib, stored.iterations)
            .is_ok_and(|key| same(key.as_ref(), &hash))
    }
    /// A new secret to scan, with its QR code; `account` names this computer and user in the app.
    pub fn begin_authenticator(account: &str) -> Result<Setup, String> {
        let secret = base32(&random::<SECRET_BYTES>()?);
        let label: String = account
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "-._@".contains(*c))
            .take(60)
            .collect();
        let uri = format!(
            "otpauth://totp/LinXTerm:{label}?secret={secret}&issuer=LinXTerm&algorithm=SHA1&digits={DIGITS}&period={PERIOD}"
        );
        Ok(Setup {
            qr_svg: qr_svg(&uri)?,
            secret,
            uri,
        })
    }
    /// The step of a code that matches, now or one step either side for a clock a little off.
    fn code_step(secret: &[u8], code: &str, now: u64, after: u64) -> Option<u64> {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if code.len() != DIGITS as usize || !code.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let wanted: u32 = code.parse().ok()?;
        let step = now / PERIOD;
        [step.saturating_sub(1), step, step + 1]
            .into_iter()
            .filter(|s| *s > after)
            .find(|s| code_at(secret, *s) == wanted)
    }
    /// Takes the authenticator once a code from it shows it was scanned.
    pub fn confirm_authenticator(
        &mut self,
        secret: &str,
        code: &str,
        now: u64,
    ) -> Result<(), String> {
        let bytes = unbase32(secret)
            .filter(|b| b.len() >= 10)
            .ok_or("This is not an authenticator secret.")?;
        let step = Self::code_step(&bytes, code, now, 0)
            .ok_or("That code does not match. Check the phone's clock, and enter the code the app shows now.")?;
        self.totp = Some(Totp {
            secret: base32(&bytes),
            last_step: step,
        });
        Ok(())
    }
    pub fn remove_authenticator(&mut self) {
        self.totp = None;
        self.settle();
    }
    fn code_matches(&mut self, code: &str, now: u64) -> bool {
        let Some(totp) = &self.totp else {
            return false;
        };
        let Some(secret) = unbase32(&totp.secret) else {
            return false;
        };
        match Self::code_step(&secret, code, now, totp.last_step) {
            Some(step) => {
                if let Some(t) = self.totp.as_mut() {
                    t.last_step = step;
                }
                true
            }
            None => false,
        }
    }
    /// Recovery codes in place of any made before; each signs in once, in place of everything else.
    pub fn new_recovery_codes(&mut self) -> Result<Vec<String>, String> {
        self.recovery_salt = hex(&random::<16>()?);
        let mut codes = Vec::new();
        for _ in 0..RECOVERY_CODES {
            let raw = base32(&random::<5>()?).to_lowercase();
            codes.push(format!("{}-{}", &raw[..4], &raw[4..]));
        }
        self.recovery = codes
            .iter()
            .map(|c| recovery_hash(&self.recovery_salt, c))
            .collect();
        Ok(codes)
    }
    fn use_recovery(&mut self, code: &str) -> bool {
        let hash = recovery_hash(&self.recovery_salt, code);
        match self
            .recovery
            .iter()
            .position(|h| same(h.as_bytes(), hash.as_bytes()))
        {
            Some(at) => {
                self.recovery.remove(at);
                true
            }
            None => false,
        }
    }
    /// With nothing left to sign in with, nothing is asked.
    fn settle(&mut self) {
        if !self.configured() {
            self.at_start = false;
            self.idle_minutes = None;
            self.recovery.clear();
        }
    }
    /// Checks a sign-in: the password and the code where both are set up, or a recovery code
    /// alone. Wrong answers in a row make the next wait, from 30 seconds doubling to 15 minutes;
    /// the caller saves the settings afterwards either way, so that the wait outlasts a restart.
    pub fn unlock(
        &mut self,
        password: &str,
        code: &str,
        recovery: &str,
        now: u64,
    ) -> Result<(), String> {
        if !self.configured() {
            return Ok(());
        }
        if now < self.wait_until {
            return Err(format!(
                "Too many wrong tries. Try again in {} seconds.",
                self.wait_until - now
            ));
        }
        let accepted = if !recovery.trim().is_empty() {
            self.use_recovery(recovery)
        } else {
            let password_ok = self.password.is_none() || self.password_matches(password);
            // The code is checked, and so taken, only with the right password.
            password_ok && (self.totp.is_none() || self.code_matches(code, now))
        };
        if accepted {
            self.failures = 0;
            self.wait_until = 0;
            return Ok(());
        }
        self.failures += 1;
        if self.failures >= FREE_TRIES {
            let doublings = (self.failures - FREE_TRIES).min(10);
            self.wait_until = now + (30u64 << doublings).min(LONGEST_WAIT);
        }
        Err(if !recovery.trim().is_empty() {
            "That recovery code is not one of those left.".to_string()
        } else {
            "That did not match. Check the password and the code the app shows now.".to_string()
        })
    }
    /// Changing what is asked needs what is asked now, so that someone at an unlocked LinXTerm
    /// cannot quietly turn it off.
    pub fn check_current(&mut self, password: &str, code: &str, now: u64) -> Result<(), String> {
        self.unlock(password, code, "", now)
    }
    pub fn set_idle(&mut self, minutes: Option<u32>) -> Result<(), String> {
        if minutes.is_some_and(|m| m == 0 || m > LONGEST_IDLE_MINUTES) {
            return Err(format!("Lock after 1 to {LONGEST_IDLE_MINUTES} minutes."));
        }
        if minutes.is_some() && !self.configured() {
            return Err("Set up a login password or an authenticator first.".into());
        }
        self.idle_minutes = minutes;
        Ok(())
    }
    pub fn set_at_start(&mut self, on: bool) -> Result<(), String> {
        if on && !self.configured() {
            return Err("Set up a login password or an authenticator first.".into());
        }
        self.at_start = on;
        Ok(())
    }
}
