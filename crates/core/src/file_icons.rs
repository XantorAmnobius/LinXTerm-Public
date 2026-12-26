//! Which icon a file gets in the file lists, by its name and what it is. The table is in
//! `file_icons.json`; the drawings are the window's, `file-*.svg`, made by `scripts/make-file-icons.py`.
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A file of no known type.
const UNKNOWN: &str = "document";
const LINK: &str = "file-shortcut";
/// Endings that say little: a name such as `README.md` or `docker-compose.yml` says more.
const SAY_LITTLE: [&str; 3] = ["file-text", "file-markdown", "file-yaml"];

#[derive(Deserialize)]
struct Written {
    icons: Vec<Row>,
}

/// Endings and names are lists with a space between them, in small letters. A `*` in a name stands for anything.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    icon: String,
    #[serde(default)]
    endings: String,
    #[serde(default)]
    names: String,
}

struct Table {
    icons: Vec<String>,
    endings: HashMap<String, usize>,
    names: HashMap<String, usize>,
    /// What is before the `*`, what is after it, and the icon.
    patterns: Vec<(String, String, usize)>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let written: Written =
        serde_json::from_str(include_str!("file_icons.json")).expect("file_icons.json");
    let mut table = Table {
        icons: Vec::new(),
        endings: HashMap::new(),
        names: HashMap::new(),
        patterns: Vec::new(),
    };
    for (at, row) in written.icons.into_iter().enumerate() {
        for ending in row.endings.split(' ').filter(|e| !e.is_empty()) {
            table.endings.insert(ending.into(), at);
        }
        for name in row.names.split(' ').filter(|n| !n.is_empty()) {
            match name.split_once('*') {
                Some((before, after)) => {
                    table.patterns.push((before.into(), after.into(), at));
                }
                None => {
                    table.names.insert(name.into(), at);
                }
            }
        }
        table.icons.push(row.icon);
    }
    table
});

/// The icon of a file of this name, if its type is known.
fn known(name: &str) -> Option<&'static str> {
    let table = &*TABLE;
    let icon = |at: usize| table.icons[at].as_str();
    if let Some(&at) = table.names.get(name) {
        return Some(icon(at));
    }
    let ending = match name.rsplit_once('.') {
        Some((_, ending)) => table.endings.get(ending).map(|&at| icon(at)),
        None => None,
    };
    if ending.is_none_or(|e| SAY_LITTLE.contains(&e)) {
        let named = table.patterns.iter().find(|(before, after, _)| {
            name.len() >= before.len() + after.len()
                && name.starts_with(before)
                && name.ends_with(after)
        });
        if let Some(&(_, _, at)) = named {
            return Some(icon(at));
        }
    }
    ending
}

/// `libssl.so.3`, `app.log.1` and `app.log-20261226` without what counts them, if there is something.
fn without_number(name: &str) -> Option<&str> {
    let rest = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let shorter = rest.strip_suffix(['.', '-'])?;
    (rest.len() < name.len() && !shorter.is_empty()).then_some(shorter)
}

/// The icon for an entry of a file list. `kind` is "directory", "file", "link" or "other", and `access` the rights
/// as `ls` writes them, or nothing where they are not known.
pub fn icon(name: &str, kind: &str, access: &str) -> &'static str {
    if kind == "directory" {
        return "folder";
    }
    let small = name.to_lowercase();
    let mut at = small.as_str();
    loop {
        if let Some(found) = known(at) {
            return found;
        }
        match without_number(at) {
            Some(shorter) => at = shorter,
            None => break,
        }
    }
    if small.len() > 1 && (small.ends_with('~') || (small.starts_with('#') && small.ends_with('#')))
    {
        return "file-backup";
    }
    if small.starts_with('.') && small.ends_with("rc") {
        return "file-config";
    }
    match kind {
        "link" => LINK,
        "other" => "file-device",
        // Programs on Linux and a Mac have no ending; their rights say that they can be run. Every right for everyone
        // says nothing: so are all files on Windows, and on a Windows disk seen from Linux.
        "file"
            if !at.contains('.')
                && access.as_bytes().get(3) == Some(&b'x')
                && access.get(1..10) != Some("rwxrwxrwx") =>
        {
            "file-program"
        }
        _ => UNKNOWN,
    }
}
