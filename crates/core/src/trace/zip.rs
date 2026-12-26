//! The trace's zip: deflated entries at its top level, and a reader for LinXTerm's own zips only,
//! for the person to review what a trace holds before sending it.
use std::io::{Read, Write};

/// A zip of the files given, each deflated, dated `when` (seconds since 1970, UTC).
pub fn write(files: &[(String, Vec<u8>)], when: u64) -> std::io::Result<Vec<u8>> {
    let (date, time) = dos_stamp(when);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let mut deflater =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        deflater.write_all(data)?;
        let packed = deflater.finish()?;
        let crc = crc32fast::hash(data);
        let offset = u32::try_from(out.len()).map_err(|_| too_large())?;
        let packed_len = u32::try_from(packed.len()).map_err(|_| too_large())?;
        let plain_len = u32::try_from(data.len()).map_err(|_| too_large())?;
        let header = |central_entry: bool| {
            let mut h = if central_entry {
                vec![0x50, 0x4b, 0x01, 0x02, 20, 0]
            } else {
                vec![0x50, 0x4b, 0x03, 0x04]
            };
            h.extend_from_slice(&20u16.to_le_bytes());
            // Bit 11: the name is UTF-8.
            h.extend_from_slice(&0x0800u16.to_le_bytes());
            h.extend_from_slice(&8u16.to_le_bytes());
            h.extend_from_slice(&time.to_le_bytes());
            h.extend_from_slice(&date.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&packed_len.to_le_bytes());
            h.extend_from_slice(&plain_len.to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            if central_entry {
                h.extend_from_slice(&[0; 6]);
                h.extend_from_slice(&0u32.to_le_bytes());
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(header(false));
        out.extend(&packed);
        central.extend(header(true));
    }
    let at = u32::try_from(out.len()).map_err(|_| too_large())?;
    out.extend(&central);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

fn too_large() -> std::io::Error {
    std::io::Error::other("The trace is too large for a zip.")
}

/// The entries of a zip `write` made, in order, each cut at `most` bytes.
pub fn read(bytes: &[u8], most: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let damaged = || "The trace file is damaged or not one of LinXTerm's.".to_string();
    let u16_at = |at: usize| -> Option<usize> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
    };
    let u32_at = |at: usize| -> Option<usize> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
    };
    let mut entries = Vec::new();
    let mut at = 0;
    while bytes.get(at..at + 4) == Some(&[0x50, 0x4b, 0x03, 0x04]) {
        let method = u16_at(at + 8).ok_or_else(damaged)?;
        let packed = u32_at(at + 18).ok_or_else(damaged)?;
        let name_len = u16_at(at + 26).ok_or_else(damaged)?;
        let extra = u16_at(at + 28).ok_or_else(damaged)?;
        let name = bytes
            .get(at + 30..at + 30 + name_len)
            .and_then(|n| std::str::from_utf8(n).ok())
            .ok_or_else(damaged)?
            .to_string();
        let start = at + 30 + name_len + extra;
        let data = bytes.get(start..start + packed).ok_or_else(damaged)?;
        let mut plain = Vec::new();
        match method {
            0 => plain.extend_from_slice(&data[..data.len().min(most)]),
            8 => {
                flate2::read::DeflateDecoder::new(data)
                    .take(most as u64)
                    .read_to_end(&mut plain)
                    .map_err(|_| damaged())?;
            }
            _ => return Err(damaged()),
        }
        entries.push((name, plain));
        at = start + packed;
        if entries.len() > 10_000 {
            return Err(damaged());
        }
    }
    if entries.is_empty() {
        return Err(damaged());
    }
    Ok(entries)
}

/// The civil date of a day since 1970 (Howard Hinnant's method): year, month and day.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn dos_stamp(seconds: u64) -> (u16, u16) {
    let (year, month, day) = civil((seconds / 86_400) as i64);
    let in_day = seconds % 86_400;
    let date = (((year - 1980).clamp(0, 127) as u16) << 9) | ((month as u16) << 5) | day as u16;
    let time = (((in_day / 3600) as u16) << 11)
        | ((((in_day % 3600) / 60) as u16) << 5)
        | ((in_day % 60) / 2) as u16;
    (date, time)
}
