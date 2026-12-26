//! The history of polling reports: each finished run or period, kept as the JSON it finished with,
//! one file each in a folder of its own, for as many days as the person chooses (30 unless they
//! choose otherwise) and within a size limit. A file's name says whose it is and when it ran, so
//! that the history is listed without reading every file:
//! `{report id}-{from}-{to}-{kind}.json`, the times in seconds since 1970. Files of earlier
//! candidates, `{report id}-{finished}.json`, are listed as periods that finished then.
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The history never grows past this, whatever the days: the oldest go first.
pub const MOST_BYTES: u64 = 512 * 1024 * 1024;
/// A file larger than this is not read back: no report LinXTerm writes is near it.
const LARGEST_FILE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// The file's name, which also names it to read it back.
    pub file: String,
    pub report_id: String,
    /// "once", "run" or "period", as in a report's results.
    pub kind: String,
    /// Seconds since 1970; an earlier version's file knows only when it finished.
    pub from: u64,
    pub to: u64,
    pub bytes: u64,
}

/// A report id as it goes into a file name: letters, digits and underscores only.
fn safe(id: &str) -> Option<String> {
    let kept: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    (!kept.is_empty()).then_some(kept)
}

pub fn file_name(report_id: &str, kind: &str, from: u64, to: u64) -> Option<String> {
    let kind = crate::reports::kind_of(kind);
    Some(format!("{}-{from}-{to}-{kind}.json", safe(report_id)?))
}

/// What a file's name says, if it is one the history wrote.
pub fn parse_name(name: &str) -> Option<Entry> {
    let stem = name.strip_suffix(".json")?;
    let parts: Vec<&str> = stem.split('-').collect();
    let id_ok = |id: &str| safe(id).as_deref() == Some(id);
    let number = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.len() <= 12 && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let (report_id, kind, from, to) = match parts.as_slice() {
        [id, from, to, kind] if matches!(*kind, "once" | "run" | "period") => {
            (*id, *kind, number(from)?, number(to)?)
        }
        // An earlier version's file: a period that finished then.
        [id, finished] => (*id, "period", number(finished)?, number(finished)?),
        _ => return None,
    };
    if !id_ok(report_id) || to < from {
        return None;
    }
    Some(Entry {
        file: name.to_string(),
        report_id: report_id.to_string(),
        kind: kind.to_string(),
        from,
        to,
        bytes: 0,
    })
}

/// Keeps a finished run's results, given as the JSON a report's results make.
pub fn write(
    folder: &Path,
    report_id: &str,
    kind: &str,
    from: u64,
    to: u64,
    text: &str,
) -> Result<String, String> {
    let name = file_name(report_id, kind, from, to)
        .ok_or("The report's id cannot name a file in the history.")?;
    std::fs::create_dir_all(folder).map_err(|e| format!("Cannot keep the history: {e}"))?;
    let folder = std::path::absolute(folder).map_err(|e| e.to_string())?;
    crate::workspace::write_text(&folder.join(&name), text)
        .map_err(|e| format!("Cannot keep the history: {e}"))?;
    Ok(name)
}

/// Every run kept, newest first.
pub fn list(folder: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<Entry> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let mut entry = parse_name(e.file_name().to_str()?)?;
            entry.bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
            Some(entry)
        })
        .collect();
    found.sort_by(|a, b| (b.to, b.from, &b.file).cmp(&(a.to, a.from, &a.file)));
    found
}

/// One kept run's JSON, named as `list` names it; any other name is refused, so nothing outside
/// the folder is read.
pub fn read(folder: &Path, file: &str) -> Result<String, String> {
    if parse_name(file).is_none() {
        return Err("There is no such run in the history.".into());
    }
    let path: PathBuf = folder.join(file);
    let size = std::fs::metadata(&path)
        .map_err(|_| "There is no such run in the history.".to_string())?
        .len();
    if size > LARGEST_FILE {
        return Err("The run is too large to show.".into());
    }
    std::fs::read_to_string(&path).map_err(|e| format!("Cannot read the run: {e}"))
}

/// Removes one kept run.
pub fn remove(folder: &Path, file: &str) -> Result<(), String> {
    if parse_name(file).is_none() {
        return Err("There is no such run in the history.".into());
    }
    std::fs::remove_file(folder.join(file)).map_err(|e| format!("Cannot remove the run: {e}"))
}

/// Removes runs that ended more than `keep_days` before `now`, then the oldest while the history
/// is larger than MOST_BYTES. Returns how many went. Only files the history wrote are touched.
pub fn prune(folder: &Path, now: u64, keep_days: u32) -> usize {
    let oldest = now.saturating_sub(u64::from(keep_days) * 86_400);
    let mut kept = list(folder);
    let mut removed = 0;
    kept.retain(|entry| {
        if entry.to < oldest && std::fs::remove_file(folder.join(&entry.file)).is_ok() {
            removed += 1;
            return false;
        }
        true
    });
    let mut total: u64 = kept.iter().map(|e| e.bytes).sum();
    while total > MOST_BYTES {
        let Some(entry) = kept.pop() else { break };
        if std::fs::remove_file(folder.join(&entry.file)).is_ok() {
            removed += 1;
        }
        total = total.saturating_sub(entry.bytes);
    }
    removed
}
