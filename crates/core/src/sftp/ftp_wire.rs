//! What FTP servers send, read without touching a socket, so that it is tested on hostile input.
use super::folder::valid_remote_name;
use super::{Entry, Result};

/// Far longer than any real reply, and bounds what a server can make this client hold.
pub(super) const MOST_REPLY_BYTES: usize = 64 * 1024;

/// A command goes on one line, so a path holding a line break could smuggle in another command.
pub(super) fn safe_argument(value: &str) -> Result<&str> {
    if value.contains(['\r', '\n', '\0']) {
        return Err("A name holding a line break cannot be sent to an FTP server.".into());
    }
    Ok(value)
}

/// Removes what a terminal would act on, before a server's words are shown there.
pub(super) fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(1024)
        .collect()
}

/// The code of a reply's last line, or none while more lines are due.
pub(super) fn reply_code(line: &str, started: Option<u16>) -> Option<u16> {
    let bytes = line.as_bytes();
    if bytes.len() < 3 || !bytes[..3].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let code: u16 = line[..3].parse().ok()?;
    let ends = bytes.get(3).is_none_or(|b| *b != b'-');
    match started {
        Some(first) if first != code => None,
        _ if ends => Some(code),
        _ => None,
    }
}

pub(super) fn starts_multiline(line: &str) -> Option<u16> {
    let bytes = line.as_bytes();
    if bytes.len() >= 4 && bytes[..3].iter().all(u8::is_ascii_digit) && bytes[3] == b'-' {
        line[..3].parse().ok()
    } else {
        None
    }
}

/// `229 Entering Extended Passive Mode (|||6446|)`
pub(super) fn parse_epsv(text: &str) -> Option<u16> {
    let open = text.find('(')?;
    let close = open + text[open..].find(')')?;
    let inner = &text[open + 1..close];
    let delimiter = inner.chars().next()?;
    let parts: Vec<&str> = inner.split(delimiter).collect();
    if parts.len() != 5 {
        return None;
    }
    parts[3].parse().ok().filter(|port| *port != 0)
}

/// `227 Entering Passive Mode (h1,h2,h3,h4,p1,p2)`. Only the port is used: connecting to an
/// address the server names would let it aim this client at another machine.
pub(super) fn parse_pasv(text: &str) -> Option<u16> {
    let numbers: Vec<u16> = text
        .get(3..)?
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    let at = numbers
        .windows(6)
        .rposition(|w| w.iter().all(|n| *n <= 255))?;
    let (high, low) = (numbers[at + 4], numbers[at + 5]);
    Some(high * 256 + low).filter(|port| *port != 0)
}

/// `257 "/some ""quoted"" folder" is current`
pub(super) fn parse_pwd(text: &str) -> Option<String> {
    let mut chars = text[text.find('"')? + 1..].chars().peekable();
    let mut path = String::new();
    while let Some(c) = chars.next() {
        if c == '"' {
            if chars.peek() == Some(&'"') {
                path.push('"');
                chars.next();
            } else {
                return (!path.is_empty()).then_some(path);
            }
        } else {
            path.push(c);
        }
    }
    None
}

/// Days from 1970-01-01, for dates with no time zone library to hand.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = (i64::from(month) + 9) % 12;
    let of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

fn epoch(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Option<u32> {
    if !(1970..=2106).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let seconds =
        days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    u32::try_from(seconds).ok()
}

fn civil_year(seconds: u64) -> i64 {
    // Close enough for choosing a year: only ever compared with a date a few months away.
    1970 + (seconds / 31_556_952) as i64
}

fn entry(
    name: &str,
    kind: &str,
    size: Option<u64>,
    modified: Option<u32>,
    permissions: String,
    owner: Option<String>,
    group: Option<String>,
) -> Option<Entry> {
    if !valid_remote_name(name) || name.chars().any(char::is_control) || name.len() > 8192 {
        return None;
    }
    Some(Entry {
        name: name.to_string(),
        kind: kind.to_string(),
        size,
        modified,
        permissions,
        owner,
        group,
        uid: None,
        gid: None,
    })
}

/// RFC 3659: `type=file;size=12;modify=20240102030405; name`. The facts come before the first space.
pub(super) fn parse_mlsd(line: &str) -> Option<Entry> {
    let (facts, name) = line.split_once(' ')?;
    if name == "." || name == ".." {
        return None;
    }
    let mut kind = None;
    let mut size = None;
    let mut modified = None;
    let mut mode = None;
    let mut owner = None;
    let mut group = None;
    for fact in facts.split(';') {
        let Some((key, value)) = fact.split_once('=') else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "type" => {
                kind = Some(match value.to_ascii_lowercase().as_str() {
                    "dir" => "directory",
                    "file" => "file",
                    "cdir" | "pdir" => return None,
                    other
                        if other.starts_with("os.unix=slink")
                            || other.starts_with("os.unix=symlink") =>
                    {
                        "link"
                    }
                    _ => "other",
                })
            }
            "size" | "sizd" => size = value.parse().ok(),
            "modify" if value.len() >= 14 && value.is_ascii() => {
                modified = epoch(
                    value[..4].parse().ok()?,
                    value[4..6].parse().ok()?,
                    value[6..8].parse().ok()?,
                    value[8..10].parse().ok()?,
                    value[10..12].parse().ok()?,
                    value[12..14].parse().ok()?,
                )
            }
            "unix.mode" => mode = u32::from_str_radix(value, 8).ok(),
            "unix.owner" | "unix.ownername" => owner = Some(value.to_string()),
            "unix.group" | "unix.groupname" => group = Some(value.to_string()),
            _ => {}
        }
    }
    let kind = kind?;
    let type_bits = match kind {
        "directory" => 0x4000,
        "link" => 0xa000,
        "file" => 0x8000,
        _ => 0,
    };
    let permissions = mode.map_or_else(String::new, |mode| {
        super::permission_text(type_bits | (mode & 0o7777))
    });
    entry(name, kind, size, modified, permissions, owner, group)
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Splits off `count` words, and returns what follows the last one with its spacing intact.
fn fields(line: &str, count: usize) -> Option<(Vec<&str>, &str)> {
    let mut rest = line;
    let mut found = Vec::with_capacity(count);
    for _ in 0..count {
        rest = rest.trim_start_matches(' ');
        let end = rest.find(' ')?;
        found.push(&rest[..end]);
        rest = &rest[end..];
    }
    let rest = rest.strip_prefix(' ')?;
    Some((found, rest.trim_start_matches(' ')))
}

/// Unix style: `drwxr-xr-x 2 owner group 4096 Jan  2 03:04 name`, or a year in place of the time.
pub(super) fn parse_unix_list(line: &str, now: u64) -> Option<Entry> {
    let first = line.chars().next()?;
    if !matches!(first, '-' | 'd' | 'l' | 'b' | 'c' | 'p' | 's') {
        return None;
    }
    // Some servers leave out the group.
    let (words, name) = fields(line, 8)
        .filter(|(words, _)| words[4].parse::<u64>().is_ok() && month(words[5]).is_some())
        .or_else(|| {
            fields(line, 7)
                .filter(|(words, _)| words[3].parse::<u64>().is_ok() && month(words[4]).is_some())
        })?;
    let with_group = words.len() == 8;
    let at = if with_group { 4 } else { 3 };
    let size = words[at].parse().ok();
    let mon = month(words[at + 1])?;
    let day: u32 = words[at + 2].parse().ok()?;
    let when = words[at + 3];
    let modified = if let Some((hour, minute)) = when.split_once(':') {
        let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
        let year = civil_year(now);
        epoch(year, mon, day, hour, minute, 0).map(|value| {
            // A listing without a year means within the last six months or so.
            if u64::from(value) > now + 86_400 {
                epoch(year - 1, mon, day, hour, minute, 0).unwrap_or(value)
            } else {
                value
            }
        })
    } else {
        epoch(when.parse().ok()?, mon, day, 0, 0, 0)
    };
    let (kind, name) = match first {
        'd' => ("directory", name),
        'l' => ("link", name.split(" -> ").next().unwrap_or(name)),
        '-' => ("file", name),
        _ => ("other", name),
    };
    if name == "." || name == ".." {
        return None;
    }
    entry(
        name,
        kind,
        size,
        modified,
        words[0].chars().take(11).collect(),
        Some(words[2].to_string()),
        with_group.then(|| words[3].to_string()),
    )
}

fn month(word: &str) -> Option<u32> {
    MONTHS
        .iter()
        .position(|m| word.eq_ignore_ascii_case(m))
        .map(|i| i as u32 + 1)
}

/// Windows style: `01-02-24  03:04PM  <DIR>  name`, or a size in place of `<DIR>`.
pub(super) fn parse_dos_list(line: &str) -> Option<Entry> {
    let (words, name) = fields(line, 3)?;
    let date: Vec<&str> = words[0].split('-').collect();
    if date.len() != 3 || words[1].len() < 6 {
        return None;
    }
    let (mon, day): (u32, u32) = (date[0].parse().ok()?, date[1].parse().ok()?);
    let year: i64 = date[2].parse().ok()?;
    let year = if year < 70 {
        year + 2000
    } else if year < 100 {
        year + 1900
    } else {
        year
    };
    // The time is ASCII, as `03:04PM`; anything else is not this format (and splitting it by
    // bytes could fall inside a character, as robustness checks found).
    if !words[1].is_ascii() {
        return None;
    }
    let (time, half) = words[1].split_at(words[1].len() - 2);
    let (hour, minute) = time.split_once(':')?;
    let hour: u32 = hour.parse().ok()?;
    let hour = match half.to_ascii_uppercase().as_str() {
        "AM" => hour % 12,
        "PM" => hour % 12 + 12,
        _ => return None,
    };
    let modified = epoch(year, mon, day, hour, minute.parse().ok()?, 0);
    if words[2].eq_ignore_ascii_case("<DIR>") {
        if name == "." || name == ".." {
            return None;
        }
        entry(name, "directory", None, modified, String::new(), None, None)
    } else {
        entry(
            name,
            "file",
            words[2].parse().ok(),
            modified,
            String::new(),
            None,
            None,
        )
    }
}

pub(super) fn parse_list_line(line: &str, now: u64) -> Option<Entry> {
    parse_unix_list(line, now).or_else(|| parse_dos_list(line))
}
