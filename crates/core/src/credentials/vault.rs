//! The master password and encrypted credential files. Saved passwords stay in the system's own
//! vault. The master password decides who may see or move them through LinXTerm; it does not
//! re-encrypt them there, so it does not protect them from other programs running as this user.
//! A credential file is different: it is encrypted, and is only as readable as its password allows.
use super::{forget, read_saved, save_saved, Secret};
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit,
};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, sync::Mutex};
use zeroize::Zeroizing;

pub const MASTER_FILE: &str = "credential-master.json";
pub const MIN_MASTER_LENGTH: usize = 8;
pub const MIN_FILE_PASSWORD_LENGTH: usize = 12;
const FILE_FORMAT: &str = "linxterm-credentials";
const MASTER_FORMAT: &str = "linxterm-master";
const FILE_CONTEXT: &[u8] = b"linxterm-credentials-v1";
const MASTER_CONTEXT: &[u8] = b"linxterm-master-v1";
const MASTER_CHECK: &[u8] = b"LinXTerm master password check";
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;
const MAX_SECRET_BYTES: usize = 8192;
const NONCE_BYTES: usize = 12;
const SALT_BYTES: usize = 16;

/// Where secrets live: the system vault.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<Secret>, String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn remove(&self, key: &str) -> Result<(), String>;
}

pub struct SystemStore;
impl SecretStore for SystemStore {
    fn get(&self, key: &str) -> Result<Option<Secret>, String> {
        read_saved(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        save_saved(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        forget(key)
    }
}

#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<String, Secret>>);
impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<Secret>, String> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .insert(key.to_owned(), Zeroizing::new(value.to_owned()));
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kdf {
    algorithm: String,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    salt: String,
}

impl Kdf {
    fn fresh() -> Result<Self, String> {
        Ok(Self {
            algorithm: "argon2id".into(),
            memory_kib: 65_536,
            iterations: 3,
            parallelism: 1,
            salt: hex(&random::<SALT_BYTES>()?),
        })
    }
    /// A file from elsewhere chooses its own cost, so that cost is limited before it is paid.
    fn check(&self) -> Result<(), String> {
        if self.algorithm != "argon2id"
            || !(8_192..=1_048_576).contains(&self.memory_kib)
            || !(1..=16).contains(&self.iterations)
            || !(1..=8).contains(&self.parallelism)
        {
            return Err("This file's key settings are not supported.".into());
        }
        Ok(())
    }
    fn derive(&self, password: &str) -> Result<Zeroizing<[u8; 32]>, String> {
        self.check()?;
        let salt = unhex(&self.salt)?;
        if salt.len() != SALT_BYTES {
            return Err("This file's key settings are not supported.".into());
        }
        let params = Params::new(self.memory_kib, self.iterations, self.parallelism, Some(32))
            .map_err(|e| e.to_string())?;
        let mut key = Zeroizing::new([0u8; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &salt, key.as_mut())
            .map_err(|e| e.to_string())?;
        Ok(key)
    }
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("This file is damaged.".into());
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| "This file is damaged.".into())
        })
        .collect()
}

fn seal(
    key: &[u8; 32],
    nonce: &[u8; NONCE_BYTES],
    context: &[u8],
    plain: &[u8],
) -> Result<Vec<u8>, String> {
    Aes256Gcm::new_from_slice(key)
        .map_err(|e| e.to_string())?
        .encrypt(
            nonce.into(),
            Payload {
                msg: plain,
                aad: context,
            },
        )
        .map_err(|_| "Could not encrypt.".to_string())
}

fn open(key: &[u8; 32], nonce: &[u8], context: &[u8], sealed: &[u8]) -> Result<Vec<u8>, ()> {
    let nonce: &[u8; NONCE_BYTES] = nonce.try_into().map_err(|_| ())?;
    Aes256Gcm::new_from_slice(key)
        .map_err(|_| ())?
        .decrypt(
            nonce.into(),
            Payload {
                msg: sealed,
                aad: context,
            },
        )
        .map_err(|_| ())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MasterRecord {
    format: String,
    version: u32,
    kdf: Kdf,
    nonce: String,
    check: String,
}

fn password_rule(password: &str, least: usize, what: &str) -> Result<(), String> {
    let count = password.chars().count();
    if count < least {
        return Err(format!("The {what} must have at least {least} characters."));
    }
    if count > 1024 || password.chars().any(|c| matches!(c, '\0' | '\r' | '\n')) {
        return Err(format!("The {what} is too long or contains a line break."));
    }
    Ok(())
}

pub fn master_exists(directory: &Path) -> bool {
    directory.join(MASTER_FILE).is_file()
}

fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let staged = path.with_extension("tmp");
    {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&staged).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staged, path).map_err(|e| e.to_string())
}

pub fn set_master(directory: &Path, password: &str) -> Result<(), String> {
    password_rule(password, MIN_MASTER_LENGTH, "master password")?;
    let kdf = Kdf::fresh()?;
    let key = kdf.derive(password)?;
    let nonce = random::<NONCE_BYTES>()?;
    let record = MasterRecord {
        format: MASTER_FORMAT.into(),
        version: 1,
        kdf,
        nonce: hex(&nonce),
        check: hex(&seal(&key, &nonce, MASTER_CONTEXT, MASTER_CHECK)?),
    };
    write_private(
        &directory.join(MASTER_FILE),
        &serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?,
    )
}

pub fn verify_master(directory: &Path, password: &str) -> Result<bool, String> {
    let text = crate::workspace::read_text(&directory.join(MASTER_FILE), 8192)?;
    let record: MasterRecord =
        serde_json::from_str(&text).map_err(|_| "The master password record is damaged.")?;
    if record.format != MASTER_FORMAT || record.version != 1 {
        return Err("The master password record is from a newer version.".into());
    }
    let key = record.kdf.derive(password)?;
    let sealed = unhex(&record.check)?;
    let nonce = unhex(&record.nonce)?;
    Ok(open(&key, &nonce, MASTER_CONTEXT, &sealed).is_ok_and(|p| p == MASTER_CHECK))
}

pub fn remove_master(directory: &Path) -> Result<(), String> {
    match std::fs::remove_file(directory.join(MASTER_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CredentialFile {
    format: String,
    version: u32,
    kdf: Kdf,
    cipher: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plain {
    entries: Vec<PlainEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlainEntry {
    key: String,
    name: String,
    secret: String,
}

/// A credential read from a file, not yet saved here.
pub struct Imported {
    pub key: String,
    pub name: String,
    pub secret: Secret,
}

fn valid_key(key: &str) -> bool {
    ["ssh:", "rdp:", "key:"].iter().any(|p| key.starts_with(p))
        && key.len() <= 1024
        && !key.chars().any(char::is_control)
}

/// Encrypts every listed account that has a saved password. Returns the file's text and how many.
pub fn export(
    store: &dyn SecretStore,
    accounts: &BTreeMap<String, String>,
    file_password: &str,
) -> Result<(String, usize), String> {
    password_rule(file_password, MIN_FILE_PASSWORD_LENGTH, "file password")?;
    let mut entries = Vec::new();
    for (key, name) in accounts {
        if let Some(secret) = store.get(key)? {
            entries.push(PlainEntry {
                key: key.clone(),
                name: name.clone(),
                secret: secret.to_string(),
            });
        }
    }
    if entries.is_empty() {
        return Err("No saved passwords were found to export.".into());
    }
    let count = entries.len();
    let plain = Zeroizing::new(serde_json::to_vec(&Plain { entries }).map_err(|e| e.to_string())?);
    let kdf = Kdf::fresh()?;
    let key = kdf.derive(file_password)?;
    let nonce = random::<NONCE_BYTES>()?;
    let sealed = seal(&key, &nonce, FILE_CONTEXT, &plain)?;
    let file = CredentialFile {
        format: FILE_FORMAT.into(),
        version: 1,
        kdf,
        cipher: "aes-256-gcm".into(),
        nonce: hex(&nonce),
        ciphertext: hex(&sealed),
    };
    Ok((
        serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
        count,
    ))
}

pub fn write_export(path: &Path, text: &str) -> Result<(), String> {
    write_private(path, text)
}

/// Reads a credential file. A wrong password and a changed file look the same, on purpose.
pub fn read_export(path: &Path, file_password: &str) -> Result<Vec<Imported>, String> {
    let text = crate::workspace::read_text(path, MAX_FILE_BYTES)?;
    decrypt_export(&text, file_password)
}

pub fn decrypt_export(text: &str, file_password: &str) -> Result<Vec<Imported>, String> {
    let file: CredentialFile =
        serde_json::from_str(text).map_err(|_| "This is not a LinXTerm credential file.")?;
    if file.format != FILE_FORMAT || file.cipher != "aes-256-gcm" {
        return Err("This is not a LinXTerm credential file.".into());
    }
    if file.version != 1 {
        return Err("This credential file is from a newer version of LinXTerm.".into());
    }
    let key = file.kdf.derive(file_password)?;
    let nonce = unhex(&file.nonce)?;
    let sealed = unhex(&file.ciphertext)?;
    let plain = Zeroizing::new(
        open(&key, &nonce, FILE_CONTEXT, &sealed)
            .map_err(|_| "Wrong password, or the file has been changed.")?,
    );
    let plain: Plain = serde_json::from_slice(&plain).map_err(|_| "This file is damaged.")?;
    if plain.entries.len() > MAX_ENTRIES {
        return Err("This file holds too many credentials.".into());
    }
    plain
        .entries
        .into_iter()
        .map(|entry| {
            if !valid_key(&entry.key)
                || entry.name.chars().count() > 400
                || entry.secret.len() > MAX_SECRET_BYTES
                || entry.secret.contains(['\r', '\n', '\0'])
            {
                return Err("This file holds a credential LinXTerm cannot use.".to_string());
            }
            Ok(Imported {
                key: entry.key,
                name: entry.name,
                secret: Zeroizing::new(entry.secret),
            })
        })
        .collect()
}
