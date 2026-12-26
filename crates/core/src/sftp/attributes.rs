//! Permissions, owner and group of remote items: the selected ones, or everything inside them
//! as well.
//!
//! A preview reads the selection (and, when asked, everything inside it), with the server's user
//! and group names, and issues a `confirm` value bound to exactly those paths and types, as
//! deleting does. Applying reads them again and changes nothing if the value no longer matches.
//! Links are left as they are: SFTP's setstat would change the item a link leads to.
use super::folder::{read_folder, remote_attributes, valid_remote_name};
use super::remove::outermost;
use super::*;
use russh_sftp::protocol::OpenFlags;
use std::hash::{Hash, Hasher};

const MAX_ITEMS: usize = 10000;
const MAX_DEPTH: usize = 64;
const MOST_ACCOUNTS_BYTES: usize = 1024 * 1024;
const MOST_ACCOUNTS: usize = 5000;
/// Mode bits a person may set: permissions, set-user-ID, set-group-ID and sticky.
pub const MODE_BITS: u32 = 0o7777;

/// A user or group of the server, from its /etc/passwd or /etc/group.
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub id: u32,
}

#[derive(Clone, Serialize, Default, Debug)]
pub struct AttributesSummary {
    pub items: u64,
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    pub other: u64,
    /// Whether everything inside the selected folders was read too.
    pub recursive: bool,
    /// The first selected item's own values, which the dialog starts from.
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
    /// Whether the selected items (not what is inside them) differ.
    pub mixed_mode: bool,
    pub mixed_owner: bool,
    pub mixed_group: bool,
    /// Items inside the selected folders, links aside, whose permissions, owner or group differ
    /// from the first selected item's: what "Apply to everything inside" would reach.
    pub modes_inside: u64,
    pub owners_inside: u64,
    pub groups_inside: u64,
    /// The server's users and groups, when it lets them be read; numbers work without them.
    pub users: Vec<Account>,
    pub groups: Vec<Account>,
    /// Not a secret: it binds a change to the listing that was shown, within this process.
    pub confirm: String,
}

/// What applying changes, for the dialog's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    /// Inside the selected folders: whether files and folders take the new mode. The selected
    /// items always do, and owner and group go to everything.
    pub files: bool,
    pub folders: bool,
}

#[derive(Debug, Clone)]
struct Item {
    path: String,
    kind: u32,
    mode: Option<u32>,
    uid: Option<u32>,
    gid: Option<u32>,
    selected: bool,
}

/// With neither `files` nor `folders`, only the selected items take new permissions.
pub(super) fn valid_change(
    mode: Option<u32>,
    _files: bool,
    _folders: bool,
    owner: Option<u32>,
    group: Option<u32>,
) -> Result<()> {
    if mode.is_some_and(|m| m & !MODE_BITS != 0) {
        return Err("Permissions are a mode from 0000 to 7777.".into());
    }
    if mode.is_none() && owner.is_none() && group.is_none() {
        return Err("Choose permissions, an owner or a group to change.".into());
    }
    Ok(())
}

/// Reads `name:x:id:...` lines, as /etc/passwd and /etc/group are written.
pub fn parse_accounts(text: &str) -> Vec<Account> {
    let mut accounts: Vec<Account> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?.trim();
            let _password = fields.next()?;
            let id = fields.next()?.trim().parse::<u32>().ok()?;
            (!name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)).then(
                || Account {
                    name: name.to_string(),
                    id,
                },
            )
        })
        .take(MOST_ACCOUNTS)
        .collect();
    accounts.sort_by(|a, b| a.name.cmp(&b.name));
    accounts.dedup_by(|a, b| a.name == b.name);
    accounts
}

/// A small text file, or nothing when it cannot be read.
async fn small_text(raw: &RawSftpSession, shared: &Shared, path: &str) -> Option<String> {
    let handle = bounded(
        shared,
        raw.open(path, OpenFlags::READ, FileAttributes::empty()),
    )
    .await
    .ok()?
    .handle;
    let mut bytes = Vec::new();
    let complete = loop {
        let data = tokio::select! {
            _=shared.cancelled()=>break false,
            data=tokio::time::timeout(Duration::from_secs(20),raw.read(handle.clone(),bytes.len() as u64,32768))=>data,
        };
        match data {
            Ok(Ok(data)) if !data.data.is_empty() => {
                if bytes.len() + data.data.len() > MOST_ACCOUNTS_BYTES {
                    break false;
                }
                bytes.extend_from_slice(&data.data);
            }
            Ok(Ok(_)) => break true,
            Ok(Err(russh_sftp::client::error::Error::Status(s)))
                if s.status_code == StatusCode::Eof =>
            {
                break true
            }
            _ => break false,
        }
    };
    let _ = tokio::time::timeout(Duration::from_millis(250), raw.close(handle)).await;
    if complete {
        String::from_utf8(bytes).ok()
    } else {
        None
    }
}

fn confirm_value(items: &[Item], recursive: bool) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    recursive.hash(&mut hasher);
    items.len().hash(&mut hasher);
    for item in items {
        item.path.hash(&mut hasher);
        item.kind.hash(&mut hasher);
        item.selected.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn too_large() -> String {
    "This selection exceeds 10,000 items or 64 folder levels; nothing was changed.".into()
}

async fn scan(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
    recursive: bool,
) -> Result<Vec<Item>> {
    let mut named = Vec::with_capacity(paths.len());
    for path in paths {
        let trimmed = path.trim_end_matches('/');
        let (parent, name) = trimmed
            .rsplit_once('/')
            .ok_or("Choose named remote items.")?;
        if !valid_remote_name(name) {
            return Err(format!("Cannot change {path}: choose a named item."));
        }
        // Only the parent is resolved, so a selected link stays a link.
        let parent = canonical(raw, shared, if parent.is_empty() { "/" } else { parent }).await?;
        named.push(remote_join(&parent, name)?);
    }
    let roots = if recursive { outermost(named) } else { named };
    let mut items: Vec<Item> = Vec::new();
    for path in roots {
        let attrs = match remote_attributes(raw, shared, &path).await? {
            Ok(attrs) => attrs,
            Err(error) => return Err(format!("Cannot read {path}: {error}. Nothing was changed.")),
        };
        let kind = attrs
            .permissions
            .map(|m| m & 0xf000)
            .ok_or_else(|| format!("{path} has no reported type; nothing was changed."))?;
        if items.len() >= MAX_ITEMS {
            return Err(too_large());
        }
        items.push(Item {
            path: path.clone(),
            kind,
            mode: attrs.permissions.map(|m| m & MODE_BITS),
            uid: attrs.uid,
            gid: attrs.gid,
            selected: true,
        });
        if !recursive || kind != 0x4000 {
            continue;
        }
        if path == "/" {
            return Err(
                "Changing everything inside / is refused; choose a folder inside it.".into(),
            );
        }
        let mut stack = vec![(path.clone(), 1usize)];
        while let Some((folder, depth)) = stack.pop() {
            shared.update(|s| {
                s.job.item_name = folder.clone();
                s.job.item_count = items.len() as u64;
            });
            let files = match read_folder(raw, shared, &folder).await {
                Ok(Some(files)) => files,
                Ok(None) => {
                    return Err("Cancelled while reading the folders; nothing was changed.".into())
                }
                Err(error) => {
                    return Err(format!(
                        "Cannot read {folder}: {error}. Nothing was changed."
                    ))
                }
            };
            for file in files {
                if file.filename == "." || file.filename == ".." {
                    continue;
                }
                if !valid_remote_name(&file.filename) || file.filename.contains('\u{fffd}') {
                    return Err(format!("{folder} contains a name that cannot be asked for back; nothing was changed."));
                }
                let child = remote_join(&folder, &file.filename)?;
                if items.len() >= MAX_ITEMS || depth > MAX_DEPTH {
                    return Err(too_large());
                }
                let attrs = match file.attrs.permissions {
                    Some(_) => file.attrs,
                    // Never guess: a type-less entry might be a link.
                    None => match remote_attributes(raw, shared, &child).await? {
                        Ok(attrs) if attrs.permissions.is_some() => attrs,
                        _ => {
                            return Err(format!(
                                "{child} has no reported type; nothing was changed."
                            ))
                        }
                    },
                };
                let kind = attrs.permissions.unwrap_or(0) & 0xf000;
                if kind == 0x4000 {
                    stack.push((child.clone(), depth + 1));
                }
                items.push(Item {
                    path: child,
                    kind,
                    mode: attrs.permissions.map(|m| m & MODE_BITS),
                    uid: attrs.uid,
                    gid: attrs.gid,
                    selected: false,
                });
            }
        }
    }
    Ok(items)
}

fn summary_of(
    items: &[Item],
    recursive: bool,
    users: Vec<Account>,
    groups: Vec<Account>,
) -> AttributesSummary {
    let mut summary = AttributesSummary {
        recursive,
        users,
        groups,
        ..Default::default()
    };
    for item in items {
        summary.items += 1;
        match item.kind {
            0x4000 => summary.folders += 1,
            0x8000 => summary.files += 1,
            0xa000 => summary.links += 1,
            _ => summary.other += 1,
        }
    }
    let selected: Vec<&Item> = items.iter().filter(|i| i.selected).collect();
    if let Some(first) = selected.first() {
        summary.mode = first.mode;
        summary.uid = first.uid;
        summary.gid = first.gid;
        summary.mixed_mode = selected.iter().any(|i| i.mode != first.mode);
        summary.mixed_owner = selected.iter().any(|i| i.uid != first.uid);
        summary.mixed_group = selected.iter().any(|i| i.gid != first.gid);
        for item in items.iter().filter(|i| !i.selected && i.kind != 0xa000) {
            summary.modes_inside += u64::from(item.mode != first.mode);
            summary.owners_inside += u64::from(item.uid != first.uid);
            summary.groups_inside += u64::from(item.gid != first.gid);
        }
    }
    summary.owner = summary.uid.and_then(|id| {
        summary
            .users
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
    });
    summary.group = summary.gid.and_then(|id| {
        summary
            .groups
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
    });
    summary.confirm = confirm_value(items, recursive);
    summary
}

pub(super) async fn preview(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
    recursive: bool,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Reading the selected items…".into();
    });
    let items = scan(raw, shared, paths, recursive).await?;
    let users = small_text(raw, shared, "/etc/passwd")
        .await
        .map(|t| parse_accounts(&t))
        .unwrap_or_default();
    let groups = small_text(raw, shared, "/etc/group")
        .await
        .map(|t| parse_accounts(&t))
        .unwrap_or_default();
    let summary = summary_of(&items, recursive, users, groups);
    shared.update(|s| {
        s.job.item_count = summary.items;
        s.job.message = format!("{} items read.", summary.items);
        s.job.attributes = Some(summary);
    });
    Ok(())
}

/// Whether the change reaches this item's mode.
fn takes_mode(item: &Item, change: &Change) -> bool {
    item.selected
        || (item.kind == 0x8000 && change.files)
        || (item.kind == 0x4000 && change.folders)
}

pub(super) async fn apply(
    raw: &RawSftpSession,
    shared: &Shared,
    paths: Vec<String>,
    recursive: bool,
    change: Change,
    confirm: String,
) -> Result<()> {
    shared.update(|s| {
        s.job.batch = true;
        s.job.message = "Reading the selected items again…".into();
    });
    let items = scan(raw, shared, paths, recursive).await?;
    if confirm_value(&items, recursive) != confirm {
        return Err("The items changed since they were counted; nothing was changed. Open Properties again.".into());
    }
    let total = items.len() as u64;
    let (mut changed, mut failed, mut links) = (0u64, 0u64, 0u64);
    let mut first_failure = String::new();
    for (index, item) in items.iter().enumerate() {
        if shared.stop.load(Ordering::SeqCst) || shared.cancel.load(Ordering::SeqCst) {
            return Err(format!(
                "Cancelled after {changed} of {total} items were changed."
            ));
        }
        if item.kind == 0xa000 {
            links += 1;
            continue;
        }
        let mode = change.mode.filter(|_| takes_mode(item, &change));
        // SFTP sets owner and group together, so the one not being changed keeps its value.
        let (uid, gid) = if change.uid.is_some() || change.gid.is_some() {
            match (change.uid.or(item.uid), change.gid.or(item.gid)) {
                (Some(uid), Some(gid)) => (Some(uid), Some(gid)),
                _ => {
                    failed += 1;
                    if first_failure.is_empty() {
                        first_failure = format!(
                            "{}: the server did not report its owner and group",
                            item.path
                        );
                    }
                    continue;
                }
            }
        } else {
            (None, None)
        };
        let nothing_new = mode.is_none_or(|m| item.mode == Some(m))
            && uid.is_none_or(|u| item.uid == Some(u))
            && gid.is_none_or(|g| item.gid == Some(g));
        if nothing_new {
            continue;
        }
        shared.update(|s| {
            s.job.item_name = item.path.clone();
            s.job.item_index = index as u64 + 1;
            s.job.item_count = total;
        });
        let attrs = FileAttributes {
            permissions: mode,
            uid,
            gid,
            ..FileAttributes::empty()
        };
        match bounded(shared, raw.setstat(item.path.clone(), attrs)).await {
            Ok(_) => changed += 1,
            Err(error) => {
                failed += 1;
                if first_failure.is_empty() {
                    first_failure = format!("{}: {error}", item.path);
                }
            }
        }
        shared.update(|s| s.job.completed = changed);
    }
    let left = if links > 0 {
        format!(" {links} links were left as they are.")
    } else {
        String::new()
    };
    if failed > 0 {
        return Err(format!(
            "{changed} items changed; {failed} could not be, first {first_failure}.{left}"
        ));
    }
    shared.update(|s| s.job.message = format!("{changed} items changed.{left}"));
    Ok(())
}
