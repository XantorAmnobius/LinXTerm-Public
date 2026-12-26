//! How many items a folder shows: one setting for the file panels (SFTP, SCP, FTP,
//! S3, Windows shares, the remote desktop's file helper and browsing as root), the local file list
//! and the database tree. Zero means no limit. It was 10,000 for remote folders and 20,000 for the
//! local list and the database tree, fixed, before.
use std::sync::atomic::{AtomicU32, Ordering};

/// The default: what the local list and the database tree showed before.
pub const DEFAULT: u32 = 20_000;
/// The most a person may type; zero is no limit at all.
pub const MOST: u32 = 10_000_000;

static SETTING: AtomicU32 = AtomicU32::new(DEFAULT);

/// Applies to folders listed after this is set.
pub fn set(items: u32) {
    SETTING.store(items, Ordering::Relaxed);
}

/// The setting as chosen: zero for no limit.
pub fn setting() -> u32 {
    SETTING.load(Ordering::Relaxed)
}

/// The most items a folder may show now.
pub fn most() -> usize {
    most_for(setting())
}
fn most_for(setting: u32) -> usize {
    match setting {
        0 => usize::MAX,
        n => n as usize,
    }
}

/// The most bytes a remote folder's listing may take: room for every item allowed, at least as
/// much as before (4 MiB for SFTP, 16 MiB for FTP), and no limit when the items have none.
pub fn most_bytes(at_least: usize) -> usize {
    bytes_for(setting(), at_least)
}
fn bytes_for(setting: u32, at_least: usize) -> usize {
    match setting {
        0 => usize::MAX,
        n => at_least.max(n as usize * 512),
    }
}

/// What a folder with more items than the setting says.
pub fn too_many() -> String {
    too_many_for(setting())
}
fn too_many_for(setting: u32) -> String {
    format!(
        "This folder holds more than {} items, the most a folder shows. Raise the limit, or set it to 0 for no limit, in Settings › Configuration › SSH › File connections, then open the folder again.",
        group(setting)
    )
}

/// What the database tree says when a folder was cut short.
pub fn shown_of(shown: usize, total: usize) -> String {
    format!(
        "Showing {} of {} items, the most a folder shows; raise the limit in Settings › Configuration › SSH › File connections.",
        group(shown as u32),
        group(total.min(u32::MAX as usize) as u32)
    )
}

fn group(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
