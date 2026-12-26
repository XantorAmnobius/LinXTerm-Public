//! Browser favorites and history, kept on this computer, and importing them from Chrome's own files.
//!
//! Nothing here reaches Chrome's servers or its passwords and cookies: Chrome keeps its bookmarks and
//! history in files in the person's profile, and an import reads a copy of those once, when asked.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Enough to be useful, and small enough to write whole after each page.
pub const MOST_HISTORY: usize = 5000;
pub const MOST_FAVORITES: usize = 20_000;
const MOST_FILE: u64 = 64 * 1024 * 1024;
const MOST_TEXT: usize = 4096;
/// Chrome counts microseconds from 1601; this many seconds before 1970.
const CHROME_EPOCH_OFFSET: u64 = 11_644_473_600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Favorite {
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// Seconds since 1970.
    pub last: u64,
    pub visits: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub version: u32,
    pub favorites: Vec<Favorite>,
    pub history: Vec<Visit>,
}

/// Most extensions remembered as switched on.
pub const MOST_EXTENSIONS: usize = 100;

/// The added browser extensions that are switched on. The engine starts every extension off, so
/// LinXTerm keeps which ones a person turned on, beside the favorites, and turns them on again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionsOn {
    pub version: u32,
    pub on: Vec<String>,
    /// Where each extension came from, for updates: those from the Chrome Web Store by id.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub sources: std::collections::BTreeMap<String, ExtensionSource>,
    /// Days between asking the Chrome Web Store for newer versions by itself: one of
    /// CHECK_EVERY, or none, when the store is asked only when a person presses the button.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub check_days: u32,
    /// When the store was last asked on the schedule, in seconds since 1970.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub last_checked: u64,
    /// Newer versions the store named on the schedule, by id, waiting for a person to review them.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub waiting: std::collections::BTreeMap<String, String>,
    /// The browser engine's Chrome version, which the store is told; kept so that the schedule
    /// does not need the engine loaded.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chrome: String,
    /// Sites a person keeps out of extensions' blocking rules: each name covers the names under it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unblocked: Vec<String>,
}

/// How many sites may be kept out of blocking.
pub const MOST_UNBLOCKED: usize = 500;

/// A site's name as kept out of blocking: lowercase, without a leading www.
pub fn site_name(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    let good = !host.is_empty()
        && host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    good.then_some(host)
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}
fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

/// How often the store may be asked by itself: never, or every day, week or month.
pub const CHECK_EVERY: [u32; 4] = [0, 1, 7, 30];

fn version_text(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 40
        && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// Where an added extension came from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionSource {
    /// From the Chrome Web Store, signed by it; updated from there.
    #[serde(default)]
    pub store: bool,
    #[serde(default)]
    pub version: String,
}

/// An extension's id as the engine gives it: 32 letters a to p.
pub fn extension_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

impl ExtensionsOn {
    pub fn load(path: &Path) -> ExtensionsOn {
        crate::workspace::read_saved(path, 64 * 1024, |_: &ExtensionsOn| true)
            .map(|mut saved| {
                saved.on.retain(|id| extension_id(id));
                saved.on.truncate(MOST_EXTENSIONS);
                saved.sources.retain(|id, source| {
                    extension_id(id)
                        && source.version.len() <= 40
                        && source
                            .version
                            .bytes()
                            .all(|b| b.is_ascii_digit() || b == b'.')
                });
                while saved.sources.len() > MOST_EXTENSIONS {
                    saved.sources.pop_last();
                }
                if !CHECK_EVERY.contains(&saved.check_days) {
                    saved.check_days = 0;
                }
                let known = saved.sources.clone();
                saved
                    .waiting
                    .retain(|id, version| known.contains_key(id) && version_text(version));
                if !saved.chrome.is_empty() && !version_text(&saved.chrome) {
                    saved.chrome.clear();
                }
                let mut sites: Vec<String> = saved
                    .unblocked
                    .iter()
                    .filter_map(|s| site_name(s))
                    .collect();
                sites.sort();
                sites.dedup();
                sites.truncate(MOST_UNBLOCKED);
                saved.unblocked = sites;
                saved
            })
            .unwrap_or_default()
    }
    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.version = 1;
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(path, &text)
    }
    /// Keeps a site out of extensions' blocking rules, or lets them block there again. Says
    /// whether anything changed.
    pub fn set_unblocked(&mut self, host: &str, unblocked: bool) -> Result<bool, String> {
        let site = site_name(host).ok_or("That is not a site's name.")?;
        let was = self.unblocked.contains(&site);
        if unblocked && !was {
            if self.unblocked.len() >= MOST_UNBLOCKED {
                return Err(format!(
                    "At most {MOST_UNBLOCKED} sites are kept out of blocking."
                ));
            }
            self.unblocked.push(site);
            self.unblocked.sort();
        } else if !unblocked && was {
            self.unblocked.retain(|s| *s != site);
        }
        Ok(unblocked != was)
    }
    /// Remembers one as on or off. Says whether anything changed.
    pub fn set(&mut self, id: &str, on: bool) -> Result<bool, String> {
        if !extension_id(id) {
            return Err("That is not an extension's id.".into());
        }
        let was = self.on.iter().any(|i| i == id);
        if on && !was {
            if self.on.len() >= MOST_EXTENSIONS {
                return Err(format!("At most {MOST_EXTENSIONS} extensions can be on."));
            }
            self.on.push(id.to_string());
        } else if !on {
            self.on.retain(|i| i != id);
        }
        Ok(on != was)
    }
    /// Sets how often the store is asked by itself; never stops it.
    pub fn set_check_days(&mut self, days: u32) -> Result<(), String> {
        if !CHECK_EVERY.contains(&days) {
            return Err("Check for updates never, or every day, week or month.".into());
        }
        self.check_days = days;
        if days == 0 {
            self.waiting.clear();
        }
        Ok(())
    }
    /// The extensions to ask the store about now, by id with their versions, if the schedule says
    /// so: one is chosen, some came from the store, the engine's version is known, and it was never
    /// asked or the days have passed since.
    pub fn due(&self, now: u64) -> Option<Vec<(String, String)>> {
        let asked: Vec<(String, String)> = self
            .sources
            .iter()
            .filter(|(_, s)| s.store && !s.version.is_empty())
            .map(|(id, s)| (id.clone(), s.version.clone()))
            .collect();
        let days = u64::from(self.check_days);
        (days > 0
            && !asked.is_empty()
            && !self.chrome.is_empty()
            && (self.last_checked == 0 || now >= self.last_checked.saturating_add(days * 86_400)))
        .then_some(asked)
    }
    /// What the store said on the schedule: the newer versions it named, by id.
    pub fn checked(&mut self, now: u64, newer: std::collections::BTreeMap<String, String>) {
        self.last_checked = now;
        self.waiting = newer
            .into_iter()
            .filter(|(id, version)| self.sources.contains_key(id) && version_text(version))
            .collect();
    }
    /// Remembers the engine's Chrome version, which the store is told.
    pub fn set_chrome(&mut self, version: &str) -> bool {
        if !version_text(version) || self.chrome == version {
            return false;
        }
        self.chrome = version.to_string();
        true
    }
    /// Remembers where an extension came from, or forgets it when it is removed.
    pub fn set_source(&mut self, id: &str, source: Option<ExtensionSource>) -> Result<(), String> {
        if !extension_id(id) {
            return Err("That is not an extension's id.".into());
        }
        match source {
            Some(source) => {
                // A version the schedule found waiting is no longer waiting once it is here.
                if self
                    .waiting
                    .get(id)
                    .is_some_and(|w| !crate::crx::newer(w, &source.version))
                {
                    self.waiting.remove(id);
                }
                if !source
                    .version
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b == b'.')
                    || source.version.len() > 40
                {
                    return Err("That is not an extension's version.".into());
                }
                if !self.sources.contains_key(id) && self.sources.len() >= MOST_EXTENSIONS {
                    return Err(format!("At most {MOST_EXTENSIONS} extensions are kept."));
                }
                self.sources.insert(id.to_string(), source);
            }
            None => {
                self.sources.remove(id);
                self.waiting.remove(id);
            }
        }
        Ok(())
    }
}

fn web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")) && url.len() <= MOST_TEXT
}

fn clipped(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MOST_TEXT)
        .collect()
}

impl Library {
    pub fn load(path: &Path) -> Library {
        crate::workspace::read_saved(path, MOST_FILE, |_| true).unwrap_or_default()
    }
    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.version = 1;
        self.history.truncate(MOST_HISTORY);
        self.favorites.truncate(MOST_FAVORITES);
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(path, &text)
    }
    pub fn is_favorite(&self, url: &str) -> bool {
        self.favorites.iter().any(|f| f.url == url)
    }
    /// Adds it, or takes it away if it is there. Says which: true when it is now a favorite.
    pub fn toggle_favorite(&mut self, url: &str, title: &str) -> Result<bool, String> {
        if !web(url) {
            return Err("Only web pages can be favorites.".into());
        }
        if self.is_favorite(url) {
            self.favorites.retain(|f| f.url != url);
            return Ok(false);
        }
        if self.favorites.len() >= MOST_FAVORITES {
            return Err("There are too many favorites.".into());
        }
        self.favorites.push(Favorite {
            url: url.to_string(),
            title: clipped(title),
            folder: String::new(),
        });
        Ok(true)
    }
    pub fn remove_favorite(&mut self, url: &str) {
        self.favorites.retain(|f| f.url != url);
    }
    /// Newest first; a page visited again moves up.
    pub fn record(&mut self, url: &str, title: &str, now: u64) {
        if !web(url) {
            return;
        }
        let mut visits = 1;
        if let Some(at) = self.history.iter().position(|v| v.url == url) {
            visits = self.history.remove(at).visits.saturating_add(1);
        }
        self.history.insert(
            0,
            Visit {
                url: url.to_string(),
                title: clipped(title),
                last: now,
                visits,
            },
        );
        self.history.truncate(MOST_HISTORY);
    }
    pub fn clear_history(&mut self) {
        self.history.clear();
    }
    pub fn remove_visit(&mut self, url: &str) {
        self.history.retain(|v| v.url != url);
    }
    /// What the address bar offers for what is typed so far: pages whose address or title holds every
    /// word typed. Addresses that start with it come first, then those with a word that does, and
    /// among equals the pages visited most and most recently. With nothing typed, the newest pages and
    /// then favorites. `history` off leaves favorites alone, for a session that keeps none.
    pub fn suggest(&self, typed: &str, history: bool, limit: usize, now: u64) -> Suggestions {
        let typed: String = typed.trim_start().chars().take(MOST_TEXT).collect();
        let (scheme, rest) = match typed.split_once("://") {
            Some((scheme, rest)) => (Some(scheme.to_ascii_lowercase()), rest),
            None => (None, typed.as_str()),
        };
        let wanted_www = rest.len() >= 4 && rest.as_bytes()[..4].eq_ignore_ascii_case(b"www.");
        let needle = if wanted_www { &rest[4..] } else { rest }.to_lowercase();
        let words: Vec<&str> = needle.split_whitespace().collect();
        if words.is_empty() && !typed.trim().is_empty() {
            return Suggestions::default();
        }
        let visits = if history { &self.history[..] } else { &[] };
        // One entry for a page, whether it is visited, a favorite or both, and over http or https.
        let mut found: Vec<Found> = Vec::new();
        let mut seen = std::collections::HashMap::<String, usize>::new();
        let rows = visits
            .iter()
            .map(|v| (&v.url, &v.title, v.last, v.visits, false))
            .chain(
                self.favorites
                    .iter()
                    .map(|f| (&f.url, &f.title, 0, 0, true)),
            );
        for (url, title, last, count, favorite) in rows {
            let (own_scheme, www, bare) = parts(url);
            if scheme.as_deref().is_some_and(|s| s != own_scheme) || (wanted_www && !www) {
                continue;
            }
            let lower = bare.to_ascii_lowercase();
            let Some(tier) = tier(&words, &lower, &title.to_lowercase()) else {
                continue;
            };
            if let Some(&at) = seen.get(lower.trim_end_matches('/')) {
                let known: &mut Found = &mut found[at];
                known.favorite |= favorite;
                known.visits = known.visits.saturating_add(count);
                // https is the one to open where both were used.
                if own_scheme == "https" && parts(known.url).0 == "http" {
                    known.url = url;
                }
                continue;
            }
            seen.insert(lower.trim_end_matches('/').to_string(), found.len());
            found.push(Found {
                url,
                title,
                last,
                visits: count,
                favorite,
                tier,
            });
        }
        let completion = complete(&typed, &needle, &words, &found, now);
        if !words.is_empty() {
            found.sort_by(|a, b| {
                (b.tier, b.score(now), b.last)
                    .cmp(&(a.tier, a.score(now), a.last))
                    .then_with(|| a.url.len().cmp(&b.url.len()))
                    .then_with(|| a.url.cmp(b.url))
            });
        }
        found.truncate(limit);
        Suggestions {
            items: found
                .into_iter()
                .map(|f| Suggestion {
                    url: f.url.to_string(),
                    title: f.title.to_string(),
                    favorite: f.favorite,
                    visited: f.last > 0,
                })
                .collect(),
            completion,
        }
    }
    pub fn search_favorites(&self, query: &str, limit: usize) -> Vec<&Favorite> {
        let query = query.to_lowercase();
        self.favorites
            .iter()
            .filter(|f| {
                f.title.to_lowercase().contains(&query) || f.url.to_lowercase().contains(&query)
            })
            .take(limit)
            .collect()
    }
    pub fn search_history(&self, query: &str, limit: usize) -> Vec<&Visit> {
        let query = query.to_lowercase();
        self.history
            .iter()
            .filter(|v| {
                v.title.to_lowercase().contains(&query) || v.url.to_lowercase().contains(&query)
            })
            .take(limit)
            .collect()
    }
}

/// One page the address bar offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub favorite: bool,
    /// In the history, so it can be taken out of it.
    pub visited: bool,
}

/// The rest of the address being typed: what the field shows, starting with what was typed, and the
/// address it stands for, with the scheme the site was visited over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Completion {
    pub text: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Suggestions {
    pub items: Vec<Suggestion>,
    pub completion: Option<Completion>,
}

struct Found<'a> {
    url: &'a str,
    title: &'a str,
    last: u64,
    visits: u32,
    favorite: bool,
    tier: u8,
}

impl Found<'_> {
    /// Visits, worth less the longer ago the last one was; a favorite counts as a few recent ones.
    fn score(&self, now: u64) -> u64 {
        let days = now.saturating_sub(self.last) / 86_400;
        let worth = match days {
            0..=1 => 100,
            2..=7 => 70,
            8..=30 => 50,
            31..=90 => 30,
            _ => 10,
        };
        u64::from(self.visits.min(100)) * worth + if self.favorite { 300 } else { 0 }
    }
}

/// An address's scheme, whether its host starts with www., and the rest without either.
fn parts(url: &str) -> (&'static str, bool, &str) {
    let (scheme, rest) = if url.len() >= 8 && url.as_bytes()[..8].eq_ignore_ascii_case(b"https://")
    {
        ("https", &url[8..])
    } else if url.len() >= 7 && url.as_bytes()[..7].eq_ignore_ascii_case(b"http://") {
        ("http", &url[7..])
    } else {
        ("", url)
    };
    if rest.len() >= 4 && rest.as_bytes()[..4].eq_ignore_ascii_case(b"www.") {
        (scheme, true, &rest[4..])
    } else {
        (scheme, false, rest)
    }
}

/// How well a page answers the words typed: 3 when its address starts with them, 2 when each starts a
/// word of its address or title, 1 when each is somewhere in them, and none otherwise.
fn tier(words: &[&str], address: &str, title: &str) -> Option<u8> {
    let starts = |text: &str, word: &str| {
        text.match_indices(word).any(|(at, _)| {
            text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric())
        })
    };
    if !words
        .iter()
        .all(|w| address.contains(w) || title.contains(w))
    {
        return None;
    }
    Some(match words {
        [only] if address.starts_with(only) => 3,
        _ if words.iter().all(|w| starts(address, w) || starts(title, w)) => 2,
        _ => 1,
    })
}

/// The address finished from what is typed: its site until a path is begun, then the whole page.
fn complete(
    typed: &str,
    needle: &str,
    words: &[&str],
    found: &[Found],
    now: u64,
) -> Option<Completion> {
    // A space, also at the end, means words are being searched for and not an address typed.
    let [only] = words else { return None };
    if *only != needle {
        return None;
    }
    let close = found.iter().filter(|f| f.tier == 3);
    if needle.contains('/') {
        let best = close.max_by_key(|f| (f.score(now), f.last, std::cmp::Reverse(f.url.len())))?;
        return Some(Completion {
            text: format!("{typed}{}", &parts(best.url).2[needle.len()..]),
            url: best.url.to_string(),
        });
    }
    let host = |f: &Found| {
        let bare = parts(f.url).2;
        let end = bare.find(['/', '?', '#']).unwrap_or(bare.len());
        bare[..end].to_ascii_lowercase()
    };
    let mut sites = std::collections::BTreeMap::<String, (u64, &Found)>::new();
    for f in close {
        let site = sites.entry(host(f)).or_insert((0, f));
        site.0 += f.score(now);
        // Opened over https when any of its pages was.
        if parts(site.1.url).0 == "http" && parts(f.url).0 == "https" {
            site.1 = f;
        }
    }
    let (site, (_, page)) = sites
        .into_iter()
        .filter(|(site, _)| site.starts_with(needle))
        .max_by(|a, b| {
            (a.1 .0)
                .cmp(&b.1 .0)
                .then_with(|| b.0.len().cmp(&a.0.len()))
                .then_with(|| b.0.cmp(&a.0))
        })?;
    let (scheme, www, _) = parts(page.url);
    Some(Completion {
        text: format!("{typed}{}", &site[needle.len()..]),
        url: format!("{scheme}://{}{site}/", if www { "www." } else { "" }),
    })
}

/// Where Chrome keeps its profiles on this computer.
pub fn chrome_root() -> Option<PathBuf> {
    if cfg!(windows) {
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Google/Chrome/User Data"))
    } else if cfg!(target_os = "macos") {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(home.join("Library/Application Support/Google/Chrome"))
    } else {
        Some(PathBuf::from(std::env::var_os("HOME")?).join(".config/google-chrome"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChromeProfile {
    pub folder: String,
    pub name: String,
}

/// The profiles that have bookmarks or history to offer.
pub fn chrome_profiles(root: &Path) -> Vec<ChromeProfile> {
    let names: Value = crate::workspace::read_text(&root.join("Local State"), MOST_FILE)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return found;
    };
    for entry in entries.flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if !(path.join("Bookmarks").is_file() || path.join("History").is_file()) {
            continue;
        }
        let name = names["profile"]["info_cache"][&folder]["name"]
            .as_str()
            .unwrap_or(&folder)
            .to_string();
        found.push(ChromeProfile { folder, name });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn walk_bookmarks(node: &Value, folder: &str, out: &mut Vec<Favorite>) {
    match node["type"].as_str() {
        Some("url") => {
            let url = node["url"].as_str().unwrap_or("");
            if web(url) {
                out.push(Favorite {
                    url: url.to_string(),
                    title: clipped(node["name"].as_str().unwrap_or(url)),
                    folder: clipped(folder),
                });
            }
        }
        Some("folder") => {
            let name = node["name"].as_str().unwrap_or("");
            let path = if folder.is_empty() {
                name.to_string()
            } else {
                format!("{folder} / {name}")
            };
            for child in node["children"].as_array().into_iter().flatten() {
                walk_bookmarks(child, &path, out);
            }
        }
        _ => {}
    }
}

/// What Chrome's Bookmarks file holds.
pub fn read_chrome_bookmarks(text: &str) -> Result<Vec<Favorite>, String> {
    let file: Value =
        serde_json::from_str(text).map_err(|_| "Chrome's bookmarks could not be read.")?;
    let mut out = Vec::new();
    for root in file["roots"]
        .as_object()
        .into_iter()
        .flat_map(|r| r.values())
    {
        if root.is_object() {
            walk_bookmarks(root, "", &mut out);
        }
    }
    Ok(out)
}

/// A copy of Chrome's History file, which is a SQLite database.
pub fn read_chrome_history(copy: &Path) -> Result<Vec<Visit>, String> {
    let connection = rusqlite::Connection::open_with_flags(
        copy,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Chrome's history could not be opened: {e}"))?;
    let mut statement = connection
        .prepare(
            "SELECT url, title, visit_count, last_visit_time FROM urls \
             WHERE hidden = 0 ORDER BY last_visit_time DESC LIMIT ?1",
        )
        .map_err(|e| format!("Chrome's history could not be read: {e}"))?;
    let rows = statement
        .query_map([MOST_HISTORY as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, i64>(2).unwrap_or(1),
                row.get::<_, i64>(3).unwrap_or(0),
            ))
        })
        .map_err(|e| format!("Chrome's history could not be read: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let (url, title, visits, last) =
            row.map_err(|e| format!("Chrome's history could not be read: {e}"))?;
        if web(&url) {
            out.push(Visit {
                url,
                title: clipped(&title),
                last: (last.max(0) as u64 / 1_000_000).saturating_sub(CHROME_EPOCH_OFFSET),
                visits: visits.clamp(1, u32::MAX as i64) as u32,
            });
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Imported {
    pub favorites: usize,
    pub history: usize,
}

/// Adds what one Chrome profile has to `library`. Passwords and cookies are never looked at.
pub fn import_chrome(
    library: &mut Library,
    profile: &Path,
    favorites: bool,
    history: bool,
    scratch: &Path,
) -> Result<Imported, String> {
    let mut done = Imported::default();
    if favorites {
        let file = profile.join("Bookmarks");
        if file.is_file() {
            let text = crate::workspace::read_text(&file, MOST_FILE)?;
            for item in read_chrome_bookmarks(&text)? {
                if !library.is_favorite(&item.url) && library.favorites.len() < MOST_FAVORITES {
                    library.favorites.push(item);
                    done.favorites += 1;
                }
            }
        }
    }
    if history {
        let file = profile.join("History");
        if file.is_file() {
            std::fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
            let copy = scratch.join(format!("chrome-history-{}", std::process::id()));
            // Chrome holds the file while it runs; this is a copy so that it is never touched.
            std::fs::copy(&file, &copy).map_err(|e| {
                format!("Chrome's history could not be copied, which usually means Chrome is running. Close it and try again. ({e})")
            })?;
            let visits = read_chrome_history(&copy);
            let _ = std::fs::remove_file(&copy);
            let visits = visits?;
            for visit in visits {
                match library.history.iter_mut().find(|v| v.url == visit.url) {
                    Some(known) => {
                        known.last = known.last.max(visit.last);
                        known.visits = known.visits.saturating_add(visit.visits);
                    }
                    None => {
                        library.history.push(visit);
                        done.history += 1;
                    }
                }
            }
            library
                .history
                .sort_by_key(|entry| std::cmp::Reverse(entry.last));
            library.history.truncate(MOST_HISTORY);
        }
    }
    Ok(done)
}
