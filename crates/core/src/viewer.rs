//! The File viewer in the Tools panel: a file on this computer as text, as a picture, or as hex,
//! a part at a time. Read only.
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};

/// Bytes shown at once as hex, and as text.
pub const HEX_PAGE: u64 = 16 * 1024;
pub const MOST_TEXT: u64 = 1024 * 1024;

#[derive(Debug, Serialize, PartialEq)]
pub struct View {
    pub size: u64,
    pub offset: u64,
    pub hex: String,
    /// The file as text, when it is UTF-8 and small enough; none otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Whether it looks like a picture Qt can show, from its first bytes.
    pub picture: bool,
}

/// Offset, sixteen bytes in hex, and the printable ones, a line each.
pub fn hex_dump(bytes: &[u8], offset: u64) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 + 16);
    for (i, line) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", offset + (i * 16) as u64));
        for j in 0..16 {
            match line.get(j) {
                Some(b) => out.push_str(&format!("{b:02x} ")),
                None => out.push_str("   "),
            }
            if j == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        out.extend(line.iter().map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        }));
        out.push_str("|\n");
    }
    out
}

fn looks_like_picture(head: &[u8]) -> bool {
    head.starts_with(b"\x89PNG\r\n\x1a\n")
        || head.starts_with(&[0xff, 0xd8, 0xff])
        || head.starts_with(b"GIF8")
        || head.starts_with(b"BM")
        || (head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP")
        || head.starts_with(b"<svg")
        || head.starts_with(b"<?xml") && head.windows(4).any(|w| w == b"<svg")
}

/// A page of the file from `offset`, and the whole of it as text when that is possible.
pub fn view(path: &std::path::Path, offset: u64) -> Result<View, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{} is not a file.", path.display()));
    }
    let size = meta.len();
    let offset = offset.min(size.saturating_sub(1)) / 16 * 16;
    let mut head = vec![0u8; 512.min(size as usize)];
    file.read_exact(&mut head).map_err(|e| e.to_string())?;
    let text = (size <= MOST_TEXT)
        .then(|| {
            let mut all = Vec::with_capacity(size as usize);
            file.seek(SeekFrom::Start(0)).ok()?;
            file.read_to_end(&mut all).ok()?;
            String::from_utf8(all).ok().filter(|t| !t.contains('\0'))
        })
        .flatten();
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| e.to_string())?;
    let mut page = Vec::with_capacity(HEX_PAGE as usize);
    file.take(HEX_PAGE)
        .read_to_end(&mut page)
        .map_err(|e| e.to_string())?;
    Ok(View {
        size,
        offset,
        hex: hex_dump(&page, offset),
        text,
        picture: looks_like_picture(&head),
    })
}
