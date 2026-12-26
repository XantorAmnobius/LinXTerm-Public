//! Remote text editing on the existing SFTP owner: bounded reads, staged saves and conflict
//! detection against the actual file content.
use super::folder::{missing, remote_attributes};
use super::*;
use russh_sftp::protocol::OpenFlags;
use std::hash::{Hash, Hasher};

/// A text widget is the wrong tool beyond this size; a download remains available.
pub const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
const CHUNK: u32 = 32768;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}
/// How text is written as bytes. UTF-8 unless a file shows otherwise or a person chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Latin1,
    /// One of `LEGACY`, only when a person or agent chooses it: these are never worked out.
    Legacy(&'static encoding_rs::Encoding),
}
/// The other encodings offered, by the names they are chosen with. Windows-1252 and ISO-8859-1
/// are the editor's own; stateful encodings such as ISO-2022-JP are left out.
pub const LEGACY: &[(&str, &encoding_rs::Encoding)] = &[
    ("shift_jis", encoding_rs::SHIFT_JIS),
    ("euc-jp", encoding_rs::EUC_JP),
    ("gb18030", encoding_rs::GB18030),
    ("gbk", encoding_rs::GBK),
    ("big5", encoding_rs::BIG5),
    ("euc-kr", encoding_rs::EUC_KR),
    ("koi8-r", encoding_rs::KOI8_R),
    ("koi8-u", encoding_rs::KOI8_U),
    ("ibm866", encoding_rs::IBM866),
    ("windows-1250", encoding_rs::WINDOWS_1250),
    ("windows-1251", encoding_rs::WINDOWS_1251),
    ("windows-1253", encoding_rs::WINDOWS_1253),
    ("windows-1254", encoding_rs::WINDOWS_1254),
    ("windows-1255", encoding_rs::WINDOWS_1255),
    ("windows-1256", encoding_rs::WINDOWS_1256),
    ("windows-1257", encoding_rs::WINDOWS_1257),
    ("windows-1258", encoding_rs::WINDOWS_1258),
    ("windows-874", encoding_rs::WINDOWS_874),
    ("iso-8859-2", encoding_rs::ISO_8859_2),
    ("iso-8859-3", encoding_rs::ISO_8859_3),
    ("iso-8859-4", encoding_rs::ISO_8859_4),
    ("iso-8859-5", encoding_rs::ISO_8859_5),
    ("iso-8859-6", encoding_rs::ISO_8859_6),
    ("iso-8859-7", encoding_rs::ISO_8859_7),
    ("iso-8859-8", encoding_rs::ISO_8859_8),
    ("iso-8859-10", encoding_rs::ISO_8859_10),
    ("iso-8859-13", encoding_rs::ISO_8859_13),
    ("iso-8859-14", encoding_rs::ISO_8859_14),
    ("iso-8859-15", encoding_rs::ISO_8859_15),
    ("iso-8859-16", encoding_rs::ISO_8859_16),
    ("macintosh", encoding_rs::MACINTOSH),
];
impl Serialize for Encoding {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}
impl<'de> Deserialize<'de> for Encoding {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Encoding::from_id(&id).ok_or_else(|| {
            serde::de::Error::custom(format!("{id} is not an encoding this editor offers"))
        })
    }
}
/// What Windows-1252 has at 0x80 to 0x9f. The five it leaves undefined keep their byte as a C1
/// control character, so that a file holding them still comes back exactly.
const WINDOWS_1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];
impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
            Self::Latin1 => "ISO-8859-1",
            Self::Legacy(encoding) => encoding.name(),
        }
    }
    /// The name it is chosen with, as in `read_text`'s `encoding`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Windows1252 => "windows-1252",
            Self::Latin1 => "iso-8859-1",
            Self::Legacy(encoding) => LEGACY
                .iter()
                .find(|(_, e)| *e == encoding)
                .map_or("utf-8", |(id, _)| id),
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "utf-8" => Self::Utf8,
            "utf-16le" => Self::Utf16Le,
            "utf-16be" => Self::Utf16Be,
            "windows-1252" => Self::Windows1252,
            "iso-8859-1" => Self::Latin1,
            other => Self::Legacy(LEGACY.iter().find(|(id, _)| *id == other)?.1),
        })
    }
    fn mark(self) -> &'static [u8] {
        match self {
            Self::Utf8 => BOM,
            Self::Utf16Le => &[0xff, 0xfe],
            Self::Utf16Be => &[0xfe, 0xff],
            _ => &[],
        }
    }
    fn decode(self, body: &[u8]) -> Option<String> {
        match self {
            Self::Utf8 => std::str::from_utf8(body).ok().map(String::from),
            Self::Utf16Le | Self::Utf16Be => {
                if !body.len().is_multiple_of(2) {
                    return None;
                }
                let units = (0..body.len()).step_by(2).map(|at| {
                    let pair = [body[at], body[at + 1]];
                    if self == Self::Utf16Le {
                        u16::from_le_bytes(pair)
                    } else {
                        u16::from_be_bytes(pair)
                    }
                });
                char::decode_utf16(units)
                    .collect::<std::result::Result<String, _>>()
                    .ok()
            }
            Self::Windows1252 => Some(
                body.iter()
                    .map(|&b| {
                        if (0x80..0xa0).contains(&b) {
                            WINDOWS_1252[(b - 0x80) as usize]
                        } else {
                            b as char
                        }
                    })
                    .collect(),
            ),
            Self::Latin1 => Some(body.iter().map(|&b| b as char).collect()),
            Self::Legacy(encoding) => encoding
                .decode_without_bom_handling_and_without_replacement(body)
                .map(|text| text.into_owned()),
        }
    }
    fn encode(self, text: &str, out: &mut Vec<u8>) -> Result<()> {
        let refuse = |c: char| {
            format!(
                "“{c}” cannot be saved as {}. Choose UTF-8, or take it out; nothing was written.",
                self.name()
            )
        };
        match self {
            Self::Utf8 => out.extend_from_slice(text.as_bytes()),
            Self::Utf16Le | Self::Utf16Be => {
                for unit in text.encode_utf16() {
                    out.extend_from_slice(&if self == Self::Utf16Le {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    });
                }
            }
            Self::Windows1252 => {
                for c in text.chars() {
                    let byte = match c as u32 {
                        code @ (0..0x80 | 0xa0..0x100) => code as u8,
                        _ => match WINDOWS_1252.iter().position(|&mapped| mapped == c) {
                            Some(at) => 0x80 + at as u8,
                            None => return Err(refuse(c)),
                        },
                    };
                    out.push(byte);
                }
            }
            Self::Latin1 => {
                for c in text.chars() {
                    if (c as u32) > 0xff {
                        return Err(refuse(c));
                    }
                    out.push(c as u32 as u8);
                }
            }
            Self::Legacy(encoding) => {
                let (bytes, _, unmappable) = encoding.encode(text);
                if unmappable {
                    // The first character it cannot hold, so the person knows what to change.
                    let c = text
                        .chars()
                        .find(|c| encoding.encode(&c.to_string()).2)
                        .unwrap_or('?');
                    return Err(refuse(c));
                }
                out.extend_from_slice(&bytes);
            }
        }
        Ok(())
    }
}
/// Bytes that are rarely in text: a few of them mean a file is not text in that encoding.
fn mostly_text(text: &str) -> bool {
    let odd = text
        .chars()
        .filter(|c| {
            c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\u{c}' | '\u{b}' | '\u{1b}')
        })
        .count();
    odd * 100 <= text.chars().count()
}
/// A file opened for editing. `version` identifies the exact bytes it was decoded from.
#[derive(Clone, Serialize)]
pub struct RemoteText {
    pub job_id: u64,
    pub path: String,
    pub version: String,
    pub size: u64,
    pub line_ending: LineEnding,
    /// Both line endings occur; saving writes `line_ending` throughout.
    pub mixed_line_endings: bool,
    pub bom: bool,
    pub encoding: Encoding,
    /// The encoding was worked out from the bytes rather than marked, so it could be wrong.
    pub guessed_encoding: bool,
    pub text: String,
}
#[derive(Clone, Serialize, Default)]
pub struct EditInfo {
    pub path: String,
    pub version: String,
    pub size: u64,
    /// The file changed on the server since `version`; nothing was written.
    pub conflict: bool,
}
/// The outcome of the latest edit job, kept when a later job replaces `snapshot.job`.
#[derive(Clone, Serialize, Default)]
pub struct EditResult {
    pub job_id: u64,
    pub state: String,
    pub message: String,
    pub edit: Option<EditInfo>,
}

pub(super) fn version_of(bytes: &[u8]) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{}:{:016x}", bytes.len(), hasher.finish())
}
struct Decoded {
    text: String,
    line_ending: LineEnding,
    mixed: bool,
    bom: bool,
    encoding: Encoding,
    guessed: bool,
}
const BOM: &[u8] = &[0xef, 0xbb, 0xbf];
/// Works out the encoding unless one is given: a byte order mark decides it, then UTF-8 if the bytes
/// are, then UTF-16 if every other byte is zero, and otherwise Windows-1252, marked as a guess.
fn decode(bytes: &[u8], given: Option<Encoding>) -> Result<Decoded> {
    let binary =
        "This file is not text this editor can show. Download it instead; nothing was changed.";
    let marked = [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be]
        .into_iter()
        .find(|e| bytes.starts_with(e.mark()));
    let (encoding, bom, guessed) = match (given, marked) {
        (Some(given), _) => (
            given,
            !given.mark().is_empty() && bytes.starts_with(given.mark()),
            false,
        ),
        (None, Some(marked)) => (marked, true, false),
        (None, None) if std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0) => {
            (Encoding::Utf8, false, false)
        }
        (None, None) if bytes.len().is_multiple_of(2) && bytes.contains(&0) => {
            let zero = |at: usize| {
                bytes
                    .iter()
                    .skip(at)
                    .step_by(2)
                    .filter(|&&b| b == 0)
                    .count()
            };
            let pairs = bytes.len() / 2;
            if zero(1) * 3 >= pairs && zero(0) == 0 {
                (Encoding::Utf16Le, false, true)
            } else if zero(0) * 3 >= pairs && zero(1) == 0 {
                (Encoding::Utf16Be, false, true)
            } else {
                return Err(binary.into());
            }
        }
        (None, None) if bytes.contains(&0) => return Err(binary.into()),
        (None, None) => (Encoding::Windows1252, false, true),
    };
    let body = if bom {
        &bytes[encoding.mark().len()..]
    } else {
        bytes
    };
    let text = encoding.decode(body).ok_or_else(|| {
        format!("This file is not {} text. Reopen it as another encoding, or download it; nothing was changed.", encoding.name())
    })?;
    // Some of these encodings have more than one way to write a character, so a file opens in
    // one only if saving it unchanged would give back exactly the bytes it has.
    if let Encoding::Legacy(_) = encoding {
        let mut again = Vec::with_capacity(body.len());
        if encoding.encode(&text, &mut again).is_err() || again != body {
            return Err(format!("This file would not save back exactly as {}. Reopen it as another encoding, or download it; nothing was changed.", encoding.name()));
        }
    }
    if guessed && !mostly_text(&text) {
        return Err(binary.into());
    }
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    Ok(Decoded {
        text: if crlf > 0 {
            text.replace("\r\n", "\n")
        } else {
            text
        },
        line_ending: if crlf > lf {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        },
        mixed: crlf > 0 && lf > 0,
        bom,
        encoding,
        guessed,
    })
}
pub(super) fn encode(
    text: &str,
    line_ending: LineEnding,
    bom: bool,
    encoding: Encoding,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() + 16);
    if bom {
        bytes.extend_from_slice(encoding.mark());
    }
    match line_ending {
        LineEnding::Lf => encoding.encode(text, &mut bytes)?,
        LineEnding::Crlf => encoding.encode(
            &text.replace("\r\n", "\n").replace('\n', "\r\n"),
            &mut bytes,
        )?,
    }
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}
/// A file on this computer as the editor opens it, with the same detection and
/// the same limits as a remote file.
#[derive(Clone, Debug, Serialize)]
pub struct LocalText {
    pub text: String,
    pub encoding: String,
    pub encoding_name: String,
    pub line_ending: LineEnding,
    pub bom: bool,
    pub mixed: bool,
    pub guessed: bool,
    pub version: String,
}

pub fn open_local_text(bytes: &[u8], encoding: Option<&str>) -> Result<LocalText> {
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(too_large());
    }
    let given = match encoding {
        Some(id) => Some(Encoding::from_id(id).ok_or("LinXTerm does not know that encoding.")?),
        None => None,
    };
    let decoded = decode(bytes, given)?;
    Ok(LocalText {
        text: decoded.text,
        encoding: decoded.encoding.id().to_string(),
        encoding_name: decoded.encoding.name().to_string(),
        line_ending: decoded.line_ending,
        bom: decoded.bom,
        mixed: decoded.mixed,
        guessed: decoded.guessed,
        version: version_of(bytes),
    })
}

/// The bytes of edited text, in its encoding, line ending and byte order mark.
pub fn save_local_text(
    text: &str,
    line_ending: LineEnding,
    bom: bool,
    encoding: &str,
) -> Result<Vec<u8>> {
    let encoding = Encoding::from_id(encoding).ok_or("LinXTerm does not know that encoding.")?;
    encode(text, line_ending, bom, encoding)
}

/// What a file's bytes were when opened, to see whether it changed since.
pub fn local_version(bytes: &[u8]) -> String {
    version_of(bytes)
}

fn too_large() -> String {
    "The editor handles text files up to 4 MiB. Download larger files instead.".into()
}
/// Reads a whole file below the limit, always closing its handle. `None` means over the limit.
async fn read_bytes(raw: &RawSftpSession, shared: &Shared, path: &str) -> Result<Option<Vec<u8>>> {
    let handle = bounded(shared, async {
        let opened = raw
            .open(path, OpenFlags::READ, FileAttributes::empty())
            .await?;
        Ok::<_, russh_sftp::client::error::Error>(opened.handle)
    })
    .await?;
    let result = async {
        let mut bytes = Vec::new();
        loop {
            let page = tokio::select! {
                _=shared.cancelled()=>return Err("Operation cancelled.".to_string()),
                page=tokio::time::timeout(Duration::from_secs(20),raw.read(handle.clone(),bytes.len() as u64,CHUNK))=>page.map_err(|_|"The SFTP server did not respond in time.".to_string())?,
            };
            match page {
                Ok(data) if data.data.is_empty() => {
                    return Err("The server returned empty file data without EOF.".to_string())
                }
                Ok(data) => {
                    bytes.extend_from_slice(&data.data);
                    if bytes.len() as u64 > MAX_TEXT_BYTES {
                        return Ok(None);
                    }
                }
                Err(russh_sftp::client::error::Error::Status(s))
                    if s.status_code == StatusCode::Eof =>
                {
                    return Ok(Some(bytes))
                }
                Err(error) => return Err(error.to_string()),
            }
        }
    }
    .await;
    let _ = tokio::time::timeout(Duration::from_millis(250), raw.close(handle)).await;
    result
}
fn regular(attrs: &FileAttributes) -> bool {
    attrs.permissions.map(|p| p & 0xf000) == Some(0x8000)
}
pub(super) async fn read_text(
    raw: &RawSftpSession,
    shared: &Shared,
    path: String,
    encoding: Option<Encoding>,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Opening…".into();
    });
    // Editing a link edits its target; the real path is what gets staged beside and replaced.
    let real = canonical(raw, shared, &path).await?;
    let attrs = bounded(shared, raw.lstat(real.clone())).await?.attrs;
    if !regular(&attrs) {
        return Err("Only regular files can be edited.".into());
    }
    if attrs.size.is_some_and(|size| size > MAX_TEXT_BYTES) {
        return Err(too_large());
    }
    let bytes = read_bytes(raw, shared, &real)
        .await?
        .ok_or_else(too_large)?;
    publish_text(shared, real, &bytes, encoding)
}
/// Decodes what was read, and offers it to the editor.
pub(super) fn publish_text(
    shared: &Shared,
    real: String,
    bytes: &[u8],
    encoding: Option<Encoding>,
) -> Result<()> {
    let decoded = decode(bytes, encoding)?;
    let version = version_of(bytes);
    let size = bytes.len() as u64;
    let mut inner = shared.inner.lock().unwrap();
    let job_id = inner.snapshot.job.id;
    inner.snapshot.job.edit = Some(EditInfo {
        path: real.clone(),
        version: version.clone(),
        size,
        conflict: false,
    });
    inner.snapshot.job.message = "Opened.".into();
    // Kept until fetched, beside others opened at the same time; the oldest goes past the limit.
    if inner.texts.len() >= super::MOST_OPEN_TEXTS {
        inner.texts.remove(0);
    }
    inner.texts.push(Arc::new(RemoteText {
        job_id,
        path: real,
        version,
        size,
        line_ending: decoded.line_ending,
        mixed_line_endings: decoded.mixed,
        bom: decoded.bom,
        encoding: decoded.encoding,
        guessed_encoding: decoded.guessed,
        text: decoded.text,
    }));
    Ok(())
}
pub(super) fn conflict(shared: &Shared, path: &str, message: &str) -> Result<()> {
    shared.update(|s| {
        s.job.edit = Some(EditInfo {
            path: path.into(),
            conflict: true,
            ..Default::default()
        })
    });
    Err(message.into())
}
pub(super) struct Save {
    pub path: String,
    pub text: String,
    pub line_ending: LineEnding,
    pub bom: bool,
    pub encoding: Encoding,
    pub version: Option<String>,
    pub force: bool,
}
pub(super) async fn write_text(
    raw: &RawSftpSession,
    shared: &Shared,
    replace: bool,
    save: Save,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Saving…".into();
    });
    let bytes = encode(&save.text, save.line_ending, save.bom, save.encoding)?;
    let Some(expected) = save.version else {
        return create(raw, shared, &save.path, &bytes).await;
    };
    let present = remote_attributes(raw, shared, &save.path).await?;
    let (real, previous) = match present {
        Ok(_) => {
            let real = canonical(raw, shared, &save.path).await?;
            let attrs = bounded(shared, raw.lstat(real.clone())).await?.attrs;
            if !regular(&attrs) {
                return Err("Only regular files can be edited.".into());
            }
            // A rename could replace this regardless of its mode; do not defeat that intent.
            if attrs.permissions.is_some_and(|p| p & 0o222 == 0) {
                return Err("This file is read-only on the server, so it was not changed.".into());
            }
            if !save.force {
                let current = read_bytes(raw, shared, &real).await?;
                if current.is_none_or(|bytes| version_of(&bytes) != expected) {
                    return conflict(
                        shared,
                        &real,
                        "This file changed on the server since you opened it. Nothing was written.",
                    );
                }
            }
            (real, Some(attrs))
        }
        Err(error) if missing(&error) => {
            if !save.force {
                return conflict(
                    shared,
                    &save.path,
                    "This file no longer exists on the server. Nothing was written.",
                );
            }
            (save.path.clone(), None)
        }
        Err(error) => return Err(format!("Cannot read {}: {error}", save.path)),
    };
    if previous.is_some() && !replace {
        return Err(
            "This server does not support atomic replacement, so the file was not changed.".into(),
        );
    }
    let parent = real
        .rsplit_once('/')
        .map(|(p, _)| if p.is_empty() { "/" } else { p })
        .ok_or("Remote path has no parent.")?;
    let temporary = remote_join(parent, &transfer::temporary_name())?;
    let handle = bounded(shared, async {
        let opened = raw
            .open(
                temporary.clone(),
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
                FileAttributes {
                    permissions: Some(0o600),
                    ..FileAttributes::empty()
                },
            )
            .await?;
        Ok::<_, russh_sftp::client::error::Error>(opened.handle)
    })
    .await
    .map_err(|e| {
        format!("Cannot create a temporary file beside it, so the file was not changed: {e}")
    })?;
    let written = write_all(raw, shared, &handle, &bytes).await;
    let closed = tokio::time::timeout(Duration::from_secs(1), raw.close(handle))
        .await
        .map_err(|_| "The file handle did not close.".to_string())
        .and_then(|v| v.map(|_| ()).map_err(|e| e.to_string()));
    let result = async {
        written?;
        closed?;
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err("Save cancelled; the file was not changed.".into());
        }
        if let Some(attrs) = &previous {
            keep_owner(raw, shared, &temporary, attrs).await?;
            bounded(
                shared,
                raw.setstat(
                    temporary.clone(),
                    FileAttributes {
                        permissions: attrs.permissions.map(|p| p & 0o777),
                        ..FileAttributes::empty()
                    },
                ),
            )
            .await?;
            transfer::replace_file(raw, shared, &temporary, &real).await
        } else {
            bounded(shared, raw.rename(temporary.clone(), real.clone()))
                .await
                .map(|_| ())
        }
    }
    .await;
    if let Err(error) = result {
        let removed =
            tokio::time::timeout(Duration::from_millis(500), raw.remove(temporary.clone())).await;
        return Err(if matches!(removed, Ok(Ok(_))) {
            error
        } else {
            format!("{error} A temporary file may remain at {temporary}")
        });
    }
    saved(shared, real, &bytes);
    Ok(())
}
/// Replacing by rename gives the file this account's owner. Keep the original owner where the
/// server allows it, and refuse rather than silently handing someone's file to this account.
async fn keep_owner(
    raw: &RawSftpSession,
    shared: &Shared,
    temporary: &str,
    previous: &FileAttributes,
) -> Result<()> {
    let staged = bounded(shared, raw.lstat(temporary.to_string()))
        .await?
        .attrs;
    let differs = |a: Option<u32>, b: Option<u32>| matches!((a, b), (Some(a), Some(b)) if a != b);
    if !differs(previous.uid, staged.uid) && !differs(previous.gid, staged.gid) {
        return Ok(());
    }
    bounded(
        shared,
        raw.setstat(
            temporary.to_string(),
            FileAttributes {
                uid: previous.uid,
                gid: previous.gid,
                ..FileAttributes::empty()
            },
        ),
    )
    .await
    .map(|_| ())
    .map_err(|_| {
        "Saving would change this file's owner or group, and the server refused to keep them. The file was not changed.".to_string()
    })
}
async fn write_all(
    raw: &RawSftpSession,
    shared: &Shared,
    handle: &russh_sftp::protocol::SftpHandle,
    bytes: &[u8],
) -> Result<()> {
    for (index, chunk) in bytes.chunks(CHUNK as usize).enumerate() {
        bounded(
            shared,
            raw.write(
                handle.clone(),
                (index * CHUNK as usize) as u64,
                chunk.to_vec(),
            ),
        )
        .await?;
    }
    Ok(())
}
/// New files only: the server refuses if the name appeared, so nothing can be overwritten.
async fn create(raw: &RawSftpSession, shared: &Shared, path: &str, bytes: &[u8]) -> Result<()> {
    if remote_attributes(raw, shared, path).await?.is_ok() {
        return Err(format!("{path} already exists."));
    }
    let handle = bounded(shared, async {
        let opened = raw
            .open(
                path,
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
                FileAttributes {
                    permissions: Some(0o644),
                    ..FileAttributes::empty()
                },
            )
            .await?;
        Ok::<_, russh_sftp::client::error::Error>(opened.handle)
    })
    .await?;
    let written = write_all(raw, shared, &handle, bytes).await;
    let _ = tokio::time::timeout(Duration::from_secs(1), raw.close(handle)).await;
    if let Err(error) = written {
        let _ =
            tokio::time::timeout(Duration::from_millis(500), raw.remove(path.to_string())).await;
        return Err(error);
    }
    saved(shared, path.to_string(), bytes);
    Ok(())
}
pub(super) fn saved(shared: &Shared, path: String, bytes: &[u8]) {
    shared.update(|s| {
        s.job.edit = Some(EditInfo {
            path,
            version: version_of(bytes),
            size: bytes.len() as u64,
            conflict: false,
        });
        s.job.message = "Saved.".into();
    });
}
