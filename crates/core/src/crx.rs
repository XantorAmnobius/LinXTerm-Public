//! Chrome extensions from the Chrome Web Store or from a `.crx` or `.zip` a person has.
//!
//! A CRX3 file is checked as Chrome checks it: every signature in it must hold, one of its keys must
//! give the extension's id, and a file from the store must carry the store's own signature. The
//! archive is unpacked within limits, with no name that could leave its folder, and what the
//! extension asks for is put in plain words before anything is added.

use ring::signature;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// SHA-256 of the Chrome Web Store's publisher key ("ecdsa_2017_public"), as Chromium's
/// components/crx_file/crx_verifier.cc gives it.
pub const STORE_PUBLISHER_KEY_HASH: [u8; 32] = [
    0x61, 0xf7, 0xf2, 0xa6, 0xbf, 0xcf, 0x74, 0xcd, 0x0b, 0xc1, 0xfe, 0x24, 0x97, 0xcc, 0x9b, 0x04,
    0x25, 0x4c, 0x65, 0x8f, 0x79, 0xf2, 0x14, 0x53, 0x92, 0x86, 0x7e, 0xa8, 0x36, 0x63, 0x67, 0xcf,
];
const SIGNATURE_CONTEXT: &[u8] = b"CRX3 SignedData\x00";
/// The largest extension file read.
pub const MOST_CRX_BYTES: usize = 128 << 20;
const MOST_HEADER_BYTES: usize = 1 << 20;
const MOST_FILES: usize = 10_000;
const MOST_UNPACKED: u64 = 512 << 20;

/// A CRX3 file whose signatures hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// The extension's id: 32 letters a to p.
    pub id: String,
    /// The key the id comes from, as DER SubjectPublicKeyInfo.
    pub key: Vec<u8>,
    /// Signed by the Chrome Web Store as well as by its developer.
    pub from_store: bool,
    /// Where the zip archive starts in the file.
    pub archive: usize,
}

/// An extension's id from its key: the first 16 bytes of the key's SHA-256, each half byte a
/// letter from a to p.
pub fn id_from_key(key: &[u8]) -> String {
    Sha256::digest(key)[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (b'a' + n) as char)
        .collect()
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The id in a Chrome Web Store link, or an id given on its own. Links are accepted from the store's
/// addresses only.
pub fn store_id(text: &str) -> Option<String> {
    let text = text.trim();
    if valid_id(text) {
        return Some(text.into());
    }
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let path = path.split(['?', '#']).next().unwrap_or("");
    let ok = match host.as_str() {
        "chromewebstore.google.com" => path.starts_with("detail/"),
        "chrome.google.com" => path.starts_with("webstore/detail/"),
        _ => false,
    };
    if !ok {
        return None;
    }
    path.split('/')
        .rfind(|part| valid_id(part))
        .map(String::from)
}

/// Where the store gives an extension's newest CRX3 file, for an engine of this Chrome version.
pub fn download_url(base: &str, id: &str, chrome: &str) -> String {
    format!(
        "{base}/service/update2/crx?response=redirect&prodversion={}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc",
        chrome_version(chrome)
    )
}

/// Where the store says whether a newer version of an extension exists.
pub fn update_url(base: &str, id: &str, version: &str, chrome: &str) -> String {
    format!(
        "{base}/service/update2/crx?prodversion={}&acceptformat=crx3&x=id%3D{id}%26v%3D{}%26uc",
        chrome_version(chrome),
        version
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect::<String>()
    )
}

pub const STORE: &str = "https://clients2.google.com";

/// A Chrome version as the store wants it: digits and dots only, or a recent one.
fn chrome_version(chrome: &str) -> String {
    let v: String = chrome
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if v.split('.').count() >= 2 && v.split('.').all(|p| !p.is_empty()) {
        v
    } else {
        "134.0.0.0".into()
    }
}

/// What the store's update answer says for one extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    None,
    New { version: String, url: String },
}

/// Reads the store's update answer (Omaha XML) for `id`.
pub fn read_update(xml: &str, id: &str) -> Result<Update, String> {
    let app = xml
        .split("<app ")
        .skip(1)
        .find(|part| attribute(part, "appid").as_deref() == Some(id))
        .ok_or("The store's answer does not name this extension.")?;
    let Some(check) = app.split("<updatecheck").nth(1) else {
        return Err("The store's answer has no update check.".into());
    };
    let check = check.split('>').next().unwrap_or("");
    match attribute(check, "status").as_deref() {
        Some("noupdate") => Ok(Update::None),
        Some("ok") => {
            let url = attribute(check, "codebase").ok_or("The store gave no address.")?;
            let version = attribute(check, "version").ok_or("The store gave no version.")?;
            crate::web_fetch::fetchable(&url)
                .map_err(|_| "The store's address is not https.".to_string())?;
            Ok(Update::New {
                version,
                url: url.replace("&amp;", "&"),
            })
        }
        other => Err(format!(
            "The store said \"{}\" for this extension.",
            other.unwrap_or("nothing")
        )),
    }
}

fn attribute(text: &str, name: &str) -> Option<String> {
    // The first attribute of a tag follows the tag's name, which the caller has cut off.
    let text = format!(" {text}");
    let start = text.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = text[start..].find('"')?;
    Some(text[start..start + end].to_string())
}

/// Whether version `a` is later than `b`: dotted numbers, as Chrome compares them.
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

// ---- Protocol buffers, as much as a CRX3 header needs.

fn varint(bytes: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *bytes
            .get(*at)
            .ok_or("The extension's header is cut short.")?;
        *at += 1;
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("The extension's header is damaged.".into())
}

/// The length-delimited fields of a message, by number; other wire types are skipped.
fn fields(bytes: &[u8]) -> Result<Vec<(u64, &[u8])>, String> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let key = varint(bytes, &mut at)?;
        match key & 7 {
            0 => {
                varint(bytes, &mut at)?;
            }
            1 => at += 8,
            5 => at += 4,
            2 => {
                let len = varint(bytes, &mut at)? as usize;
                let end = at
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or("The extension's header is cut short.")?;
                found.push((key >> 3, &bytes[at..end]));
                at = end;
            }
            _ => return Err("The extension's header is damaged.".into()),
        }
    }
    if at > bytes.len() {
        return Err("The extension's header is cut short.".into());
    }
    Ok(found)
}

// ---- DER, as much as a public key needs.

fn der(bytes: &[u8]) -> Result<(u8, &[u8], &[u8]), String> {
    let bad = || "A key in the extension is damaged.".to_string();
    let tag = *bytes.first().ok_or_else(bad)?;
    let first = *bytes.get(1).ok_or_else(bad)?;
    let (len, start) = if first < 0x80 {
        (first as usize, 2)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 {
            return Err(bad());
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | *bytes.get(2 + i).ok_or_else(bad)? as usize;
        }
        (len, 2 + n)
    };
    let end = start
        .checked_add(len)
        .filter(|e| *e <= bytes.len())
        .ok_or_else(bad)?;
    Ok((tag, &bytes[start..end], &bytes[end..]))
}

const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const PRIME256V1: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];

/// A SubjectPublicKeyInfo's algorithm identifiers and the key inside its bit string.
fn spki(key: &[u8]) -> Result<(Vec<&[u8]>, &[u8]), String> {
    let bad = || "A key in the extension is damaged.".to_string();
    let (tag, body, rest) = der(key)?;
    if tag != 0x30 || !rest.is_empty() {
        return Err(bad());
    }
    let (tag, algorithm, rest) = der(body)?;
    if tag != 0x30 {
        return Err(bad());
    }
    let (tag, bits, _) = der(rest)?;
    if tag != 0x03 || bits.first() != Some(&0) {
        return Err(bad());
    }
    let mut ids = Vec::new();
    let mut part = algorithm;
    while !part.is_empty() {
        let (tag, value, rest) = der(part)?;
        if tag == 0x06 {
            ids.push(value);
        }
        part = rest;
    }
    Ok((ids, &bits[1..]))
}

/// Checks a CRX3 file. `publishers` are the hashes of keys whose signature makes a file one from
/// the store: the store's own, and in LinXTerm's checks a test key.
pub fn verify(bytes: &[u8], publishers: &[[u8; 32]]) -> Result<Verified, String> {
    if bytes.len() < 12 || &bytes[..4] != b"Cr24" {
        return Err("This is not a Chrome extension file (.crx).".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 3 {
        return Err(format!(
            "This extension file is in format {version}; Chrome and LinXTerm take format 3 only."
        ));
    }
    let size = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if size > MOST_HEADER_BYTES || 12 + size > bytes.len() {
        return Err("The extension file's header is damaged.".into());
    }
    let header = &bytes[12..12 + size];
    let archive = &bytes[12 + size..];
    // As Chrome: a header that holds the end of a zip could make one file read as two.
    for mark in [b"PK\x05\x06", b"PK\x06\x06", b"PK\x06\x07"] {
        if header.windows(4).any(|w| w == mark) {
            return Err("The extension file's header is damaged.".into());
        }
    }
    let mut proofs: Vec<(bool, &[u8])> = Vec::new();
    let mut signed: Option<&[u8]> = None;
    for (number, value) in fields(header)? {
        match number {
            2 => proofs.push((true, value)),
            3 => proofs.push((false, value)),
            10000 => signed = Some(value),
            _ => {}
        }
    }
    let signed = signed.ok_or("The extension file names no id.")?;
    let declared = fields(signed)?
        .into_iter()
        .find(|(n, _)| *n == 1)
        .map(|(_, v)| v)
        .filter(|v| v.len() == 16)
        .ok_or("The extension file names no id.")?;
    let declared: String = declared
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (b'a' + n) as char)
        .collect();
    if proofs.is_empty() {
        return Err("The extension file is not signed.".into());
    }
    let mut message =
        Vec::with_capacity(SIGNATURE_CONTEXT.len() + 4 + signed.len() + archive.len());
    message.extend_from_slice(SIGNATURE_CONTEXT);
    message.extend_from_slice(&(signed.len() as u32).to_le_bytes());
    message.extend_from_slice(signed);
    message.extend_from_slice(archive);
    let mut developer: Option<Vec<u8>> = None;
    let mut from_store = false;
    for (rsa, proof) in proofs {
        let mut key = None;
        let mut sig = None;
        for (number, value) in fields(proof)? {
            match number {
                1 => key = Some(value),
                2 => sig = Some(value),
                _ => {}
            }
        }
        let (Some(key), Some(sig)) = (key, sig) else {
            return Err("A signature in the extension file is incomplete.".into());
        };
        let (ids, inner) = spki(key)?;
        let held = if rsa {
            if ids.first() != Some(&RSA_ENCRYPTION) {
                return Err(
                    "An RSA signature in the extension file has another kind of key.".into(),
                );
            }
            signature::UnparsedPublicKey::new(
                &signature::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
                inner,
            )
            .verify(&message, sig)
        } else {
            if ids.first() != Some(&EC_PUBLIC_KEY) || ids.get(1) != Some(&PRIME256V1) {
                return Err(
                    "An ECDSA signature in the extension file has another kind of key.".into(),
                );
            }
            signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1, inner)
                .verify(&message, sig)
        };
        if held.is_err() {
            return Err("A signature in the extension file does not match its contents: it was changed after it was signed.".into());
        }
        if id_from_key(key) == declared {
            developer = Some(key.to_vec());
        }
        let hash: [u8; 32] = Sha256::digest(key).into();
        if publishers.contains(&hash) {
            from_store = true;
        }
    }
    let key = developer.ok_or("No key in the extension file gives its id.")?;
    Ok(Verified {
        id: declared,
        key,
        from_store,
        archive: 12 + size,
    })
}

// ---- Zip archives with folders, unpacked within limits.

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A name inside the archive as a relative path that stays in its folder, or none.
fn safe_name(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\\') || name.contains(':') || name.starts_with('/') {
        return None;
    }
    let path = Path::new(name);
    if path.components().all(|c| matches!(c, Component::Normal(_))) {
        Some(path.to_path_buf())
    } else {
        None
    }
}

/// Unpacks a zip into `target`, which must not exist yet. Returns how many files were written.
pub fn unpack(zip: &[u8], target: &Path) -> Result<usize, String> {
    unpack_zip(zip, target, "extension", MOST_FILES, MOST_UNPACKED)
}

/// Unpacks a zip of `what` (an extension, a driver) into `target`, which must not exist yet, with
/// at most `most_files` files and `most_bytes` unpacked. Names that would leave the folder are
/// refused. A symbolic link, as Linux archives carry them, is made again on Linux when it points
/// to a name in the same folder, and refused elsewhere. Returns how many files were written.
pub(crate) fn unpack_zip(
    zip: &[u8],
    target: &Path,
    what: &str,
    most_files: usize,
    most_bytes: u64,
) -> Result<usize, String> {
    let damaged = || format!("The {what}'s archive is damaged or not a zip.");
    if target.exists() {
        return Err("The folder to unpack into already exists.".into());
    }
    let search = zip.len().saturating_sub(22 + 65_535);
    let end = (search..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .ok_or_else(damaged)?;
    let count = u16_at(zip, end + 10).ok_or_else(damaged)? as usize;
    let mut at = u32_at(zip, end + 16).ok_or_else(damaged)? as usize;
    if count == 0xffff || at == 0xffff_ffff {
        return Err(format!(
            "The {what}'s archive is a zip64, which LinXTerm does not read."
        ));
    }
    if count > most_files {
        return Err(format!("The {what} holds more than {most_files} files."));
    }
    std::fs::create_dir_all(target).map_err(|e| e.to_string())?;
    let result = (|| {
        let mut total = 0u64;
        let mut written = 0;
        for _ in 0..count {
            if u32_at(zip, at) != Some(0x0201_4b50) {
                return Err(damaged());
            }
            let method = u16_at(zip, at + 10).ok_or_else(damaged)?;
            let crc = u32_at(zip, at + 16).ok_or_else(damaged)?;
            let packed = u32_at(zip, at + 20).ok_or_else(damaged)? as usize;
            let size = u32_at(zip, at + 24).ok_or_else(damaged)? as u64;
            let name_len = u16_at(zip, at + 28).ok_or_else(damaged)? as usize;
            let extra = u16_at(zip, at + 30).ok_or_else(damaged)? as usize;
            let comment = u16_at(zip, at + 32).ok_or_else(damaged)? as usize;
            let attributes = u32_at(zip, at + 38).ok_or_else(damaged)?;
            let local = u32_at(zip, at + 42).ok_or_else(damaged)? as usize;
            let name = zip.get(at + 46..at + 46 + name_len).ok_or_else(damaged)?;
            let name = String::from_utf8_lossy(name).to_string();
            at += 46 + name_len + extra + comment;
            let leaves = || format!("\"{name}\" in the {what} would leave its folder.");
            if name.ends_with('/') {
                let folder = safe_name(name.trim_end_matches('/')).ok_or_else(leaves)?;
                std::fs::create_dir_all(target.join(folder)).map_err(|e| e.to_string())?;
                continue;
            }
            let relative = safe_name(&name).ok_or_else(leaves)?;
            total += size;
            if total > most_bytes {
                return Err(format!(
                    "The {what} unpacks to more than {} MiB.",
                    most_bytes >> 20
                ));
            }
            // A Unix symbolic link: its content is the name it points to.
            let link = (attributes >> 16) & 0o170_000 == 0o120_000;
            if u32_at(zip, local) != Some(0x0403_4b50) {
                return Err(damaged());
            }
            let start = local
                + 30
                + u16_at(zip, local + 26).ok_or_else(damaged)? as usize
                + u16_at(zip, local + 28).ok_or_else(damaged)? as usize;
            let data = zip.get(start..start + packed).ok_or_else(damaged)?;
            let bytes = match method {
                0 => data.to_vec(),
                8 => {
                    let mut out = Vec::with_capacity(size as usize);
                    flate2::read::DeflateDecoder::new(data)
                        .take(size + 1)
                        .read_to_end(&mut out)
                        .map_err(|_| damaged())?;
                    out
                }
                _ => {
                    return Err(format!(
                        "\"{name}\" is packed in a way LinXTerm does not read."
                    ))
                }
            };
            if bytes.len() as u64 != size || crc32fast::hash(&bytes) != crc {
                return Err(format!("\"{name}\" in the {what} is damaged."));
            }
            let path = target.join(&relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if link {
                let to = String::from_utf8(bytes).map_err(|_| damaged())?;
                // Only a name beside the link: nothing outside the folder is reached.
                if to.is_empty() || to.contains(['/', '\\']) || to == "." || to == ".." {
                    return Err(format!(
                        "\"{name}\" in the {what} links outside its folder."
                    ));
                }
                #[cfg(unix)]
                std::os::unix::fs::symlink(&to, &path).map_err(|e| e.to_string())?;
                #[cfg(not(unix))]
                {
                    // Windows archives carry no links; a copy stands in for one that does.
                    let beside = path.with_file_name(&to);
                    std::fs::copy(&beside, &path).map_err(|_| {
                        format!("\"{name}\" in the {what} links to a file that comes later.")
                    })?;
                }
                written += 1;
                continue;
            }
            std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            written += 1;
        }
        Ok(written)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(target);
    }
    result
}

// ---- What an extension is and asks for.

/// One thing an extension asks to do, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Ask {
    pub what: String,
    pub text: String,
    /// One that reaches what a person types or sees on sites, or past the browser.
    pub serious: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    pub asks: Vec<Ask>,
    /// The extension's icon, a path inside its folder.
    pub icon: Option<String>,
    pub popup: bool,
}

fn message(folder: &Path, locale: &str, text: &str) -> String {
    let Some(key) = text
        .strip_prefix("__MSG_")
        .and_then(|t| t.strip_suffix("__"))
    else {
        return text.to_string();
    };
    if locale.is_empty() || safe_name(locale).is_none() {
        return text.to_string();
    }
    let path = folder.join("_locales").join(locale).join("messages.json");
    let messages: Value = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    messages
        .as_object()
        .and_then(|m| {
            m.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .and_then(|(_, v)| v["message"].as_str())
        })
        .map(String::from)
        .unwrap_or_else(|| text.to_string())
}

fn plain(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

/// What a permission lets an extension do, and whether it is a serious one.
pub fn explain(permission: &str) -> (String, bool) {
    let p = permission;
    let all = ["<all_urls>", "*://*/*", "http://*/*", "https://*/*"];
    if all.contains(&p) {
        return (
            "Read and change everything on every site you visit, including what you type".into(),
            true,
        );
    }
    if p.contains("://") {
        let host = p
            .split("://")
            .nth(1)
            .unwrap_or(p)
            .split('/')
            .next()
            .unwrap_or(p);
        return (
            format!("Read and change what you see and type on {host}"),
            true,
        );
    }
    let (text, serious) = match p {
        "activeTab" => ("Work on the page you are on when you use it", false),
        "alarms" => ("Run at times it sets", false),
        "bookmarks" => ("Read and change your bookmarks", false),
        "browsingData" => ("Clear your browsing data", true),
        "clipboardRead" => ("Read what you copy", true),
        "clipboardWrite" => ("Put text on the clipboard", false),
        "contentSettings" => (
            "Change what sites may do, such as cookies and scripts",
            true,
        ),
        "contextMenus" => ("Add entries to the right-click menu", false),
        "cookies" => (
            "Read and change cookies, which keep you signed in to sites",
            true,
        ),
        "debugger" => (
            "Take full control of pages, past what any other permission allows",
            true,
        ),
        "declarativeNetRequest" | "declarativeNetRequestWithHostAccess" => {
            ("Block or change what pages load", false)
        }
        "declarativeNetRequestFeedback" => ("See which requests it blocked or changed", false),
        "downloads" => ("Manage your downloads", false),
        "geolocation" => ("Find out where you are", true),
        "history" => ("Read and change your browsing history", true),
        "identity" => ("Sign you in with your Google account", true),
        "idle" => ("Notice when you are away", false),
        "management" => ("Manage your other extensions", true),
        "nativeMessaging" => (
            "Talk to programs on this computer, outside the browser",
            true,
        ),
        "notifications" => ("Show notifications", false),
        "offscreen" => ("Run pages of its own out of sight", false),
        "privacy" => ("Change privacy settings", true),
        "proxy" => ("Send your browsing through a server it chooses", true),
        "scripting" => ("Run its own code in the pages it can reach", true),
        "sidePanel" => ("Open a panel beside pages", false),
        "storage" | "unlimitedStorage" => ("Keep data of its own", false),
        "tabs" => ("See the addresses and titles of your tabs", true),
        "webNavigation" => ("See the addresses of the pages you open", true),
        "webRequest" => ("See what pages load", true),
        _ => {
            return (
                format!("\"{}\": LinXTerm has no description of this", plain(p, 60)),
                true,
            )
        }
    };
    (text.into(), serious)
}

/// Reads an unpacked extension's manifest: its name and version, what it asks for, its icon.
pub fn read_manifest(folder: &Path) -> Result<(Manifest, Value), String> {
    let text = std::fs::read(folder.join("manifest.json"))
        .map_err(|_| "The extension has no manifest.json.".to_string())?;
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    let manifest: Value = serde_json::from_slice(text)
        .map_err(|e| format!("The extension's manifest.json cannot be read: {e}"))?;
    match manifest["manifest_version"].as_u64() {
        Some(3) => {}
        Some(v) => {
            return Err(format!(
            "This extension is Manifest V{v}; LinXTerm's browser runs Manifest V3 extensions only."
        ))
        }
        None => return Err("The extension's manifest names no manifest_version.".into()),
    }
    let locale = manifest["default_locale"].as_str().unwrap_or("");
    let name = message(folder, locale, manifest["name"].as_str().unwrap_or(""));
    if name.trim().is_empty() {
        return Err("The extension has no name.".into());
    }
    let mut asks = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut ask = |what: &str| {
        if seen.insert(what.to_string()) {
            let (text, serious) = explain(what);
            asks.push(Ask {
                what: plain(what, 200),
                text,
                serious,
            });
        }
    };
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    for p in strings(&manifest["permissions"]) {
        ask(&p);
    }
    for p in strings(&manifest["host_permissions"]) {
        ask(&p);
    }
    if let Some(scripts) = manifest["content_scripts"].as_array() {
        for script in scripts {
            for p in strings(&script["matches"]) {
                ask(&p);
            }
        }
    }
    let icon = {
        let pick = |v: &Value| -> Option<String> {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
            let map = v.as_object()?;
            let mut sizes: Vec<(u32, &str)> = map
                .iter()
                .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?)))
                .collect();
            sizes.sort_by_key(|(size, _)| (*size < 32, size.abs_diff(32)));
            sizes.first().map(|(_, p)| p.to_string())
        };
        pick(&manifest["action"]["default_icon"])
            .or_else(|| pick(&manifest["icons"]))
            .map(|p| p.trim_start_matches('/').to_string())
            .filter(|p| safe_name(p).is_some() && folder.join(p).is_file())
    };
    let found = Manifest {
        name: plain(&name, 80),
        version: plain(manifest["version"].as_str().unwrap_or(""), 40),
        description: plain(
            &message(
                folder,
                locale,
                manifest["description"].as_str().unwrap_or(""),
            ),
            300,
        ),
        asks,
        icon,
        popup: manifest["action"]["default_popup"]
            .as_str()
            .is_some_and(|p| !p.is_empty()),
    };
    Ok((found, manifest))
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// An extension ready to be added: unpacked into a folder of its own, checked, and described.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Prepared {
    pub folder: PathBuf,
    /// Its id where the file gives one (a .crx, or a zip whose manifest has a key).
    pub id: Option<String>,
    pub signed: bool,
    pub from_store: bool,
    pub manifest: Manifest,
}

/// Unpacks and checks an extension file (.crx or .zip) into a new folder under `staging`. A file
/// that must come from the store (a store link, an update) must carry the store's signature and,
/// when given, the id expected.
pub fn prepare(
    bytes: &[u8],
    staging: &Path,
    publishers: &[[u8; 32]],
    must_be_store: bool,
    expected: Option<&str>,
) -> Result<Prepared, String> {
    if bytes.len() > MOST_CRX_BYTES {
        return Err("The extension file is larger than 128 MiB.".into());
    }
    let (archive, verified) = if bytes.starts_with(b"Cr24") {
        let verified = verify(bytes, publishers)?;
        (&bytes[verified.archive..], Some(verified))
    } else if bytes.starts_with(b"PK\x03\x04") {
        if must_be_store {
            return Err("The store did not send a signed extension file.".into());
        }
        (bytes, None)
    } else {
        return Err("This is neither a .crx nor a .zip extension file.".into());
    };
    if let Some(v) = &verified {
        if must_be_store && !v.from_store {
            return Err("The file is not signed by the Chrome Web Store.".into());
        }
        if let Some(expected) = expected {
            if v.id != expected {
                return Err(format!(
                    "The file is for extension {}, not {expected}.",
                    v.id
                ));
            }
        }
    }
    let mut name = [0u8; 8];
    getrandom::fill(&mut name).map_err(|e| e.to_string())?;
    let folder = staging.join(format!(
        "ext-{}",
        name.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    unpack(archive, &folder)?;
    let result = (|| {
        let (manifest, mut raw) = read_manifest(&folder)?;
        let mut id = None;
        if let Some(v) = &verified {
            // The key in the manifest keeps the store's id when the engine adds it from a folder.
            raw["key"] = Value::String(base64(&v.key));
            std::fs::write(
                folder.join("manifest.json"),
                serde_json::to_vec_pretty(&raw).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            id = Some(v.id.clone());
        } else if let Some(key) = raw["key"].as_str() {
            id = decode64(key).map(|k| id_from_key(&k));
        }
        Ok(Prepared {
            folder: folder.clone(),
            id,
            signed: verified.is_some(),
            from_store: verified.as_ref().is_some_and(|v| v.from_store),
            manifest,
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    result
}

fn decode64(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | v as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// The asks in `new` that `old` did not have: what an update would newly allow.
pub fn new_asks(old: &[Ask], new: &[Ask]) -> Vec<Ask> {
    new.iter()
        .filter(|a| !old.iter().any(|o| o.what == a.what))
        .cloned()
        .collect()
}
