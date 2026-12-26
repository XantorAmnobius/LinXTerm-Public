use super::*;
use linxterm_core::sftp::queue::TransferQueue;
use linxterm_core::sftp::{Operation, SftpConnection};
use serde_json::{json, Value};
/// Where each system's monitoring choice is kept, beside the sessions.
fn remembered_path(sessions: Option<&std::path::Path>) -> Option<PathBuf> {
    Some(sessions?.parent()?.join("monitoring.json"))
}
/// Where unfinished transfers wait for their session's next connection, beside the sessions.
fn kept_queues_path(sessions: Option<&std::path::Path>) -> Option<PathBuf> {
    Some(sessions?.parent()?.join("transfer-queues.json"))
}
const KEPT_QUEUES_FORMAT: u64 = 1;
/// LinXTerm's own folder for files fetched to be dragged out, one folder per tab below it.
pub(super) fn drag_root(sessions: Option<&std::path::Path>) -> Option<PathBuf> {
    Some(sessions?.parent()?.join("drag-out"))
}
/// A tab's drag folder: its id, spelt so that any id is one plain folder name.
pub(super) fn drag_folder(sessions: Option<&std::path::Path>, tab: &str) -> Option<PathBuf> {
    let name: String = tab.bytes().map(|b| format!("{b:02x}")).collect();
    Some(drag_root(sessions)?.join(name))
}
/// A file pane's own bookmarks, beside the sessions.
fn bookmarks_path(sessions: Option<&std::path::Path>) -> Option<PathBuf> {
    Some(sessions?.parent()?.join("file-bookmarks.json"))
}
/// The place a file connection's bookmarks belong to: this computer, or its server and account.
fn bookmark_place(session: &Session) -> Option<String> {
    use linxterm_core::file_bookmarks::{place, THIS_COMPUTER};
    let (kind, user) = match &session.settings {
        Settings::File { .. } => return Some(THIS_COMPUTER.into()),
        Settings::Ssh { username, .. } | Settings::Sftp { username, .. } => {
            ("ssh", username.as_str())
        }
        Settings::Ftp { username, .. } => ("ftp", username.as_str()),
        Settings::S3 { .. } => ("s3", ""),
        Settings::Rdp { username, .. } => ("rdp", username.as_str()),
        _ => return None,
    };
    Some(place(kind, user, &session.host, session.port))
}
fn read_kept(path: &std::path::Path) -> serde_json::Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|value| value["format"] == KEPT_QUEUES_FORMAT)
        .and_then(|value| value["sessions"].as_object().cloned())
        .unwrap_or_default()
}

/// The ending of the id of a File tab's second pane on this computer.
pub(super) const LOCAL_PANE: &str = "#local";
/// Between a server tab's id and a File tab's: that File tab's second connection to the same
/// server, so that both its panes can show folders of one server.
pub(super) const SECOND_PANE: &str = "#second:";
/// The tab a file connection belongs to: itself, the File tab whose second pane on this computer
/// it is, or the server tab a File tab's second connection goes to.
pub(super) fn origin_tab(id: &str) -> &str {
    id.split('#').next().unwrap_or(id)
}
/// Whether a file connection is a File tab's second connection to a server tab's server.
pub(super) fn is_second(id: &str) -> bool {
    id.contains(SECOND_PANE)
}
/// Whether a file connection belongs to a tab that is closing: its own, its second pane on this
/// computer, a File tab's second connection to its server, or its own second connection to another.
pub(super) fn goes_with(id: &str, tab: &str) -> bool {
    id == tab
        || id == format!("{tab}{LOCAL_PANE}")
        || id.starts_with(&format!("{tab}{SECOND_PANE}"))
        || (is_second(id) && id.ends_with(&format!("{SECOND_PANE}{tab}")))
}

impl qobject::SessionManager {
    /// A file pane's bookmarks: `bookmarks` lists them, `bookmark_add`, `bookmark_remove` and
    /// `bookmark_shift` change them. They belong to the pane's server and account, or to this
    /// computer for a File tab, so every pane on the same place shares them.
    pub(super) fn bookmark_action(
        &self,
        id: &str,
        command: &str,
        value: &Value,
    ) -> Result<Value, String> {
        use linxterm_core::file_bookmarks::Bookmarks;
        let file = bookmarks_path(self.rust().path.as_deref())
            .ok_or("LinXTerm has no data folder for bookmarks.")?;
        let session = self
            .rust()
            .origins
            .get(origin_tab(id))
            .cloned()
            .flatten()
            .ok_or("This pane has no connection to keep folders for.")?;
        let place =
            bookmark_place(&session).ok_or("This kind of connection has no folders to keep.")?;
        let mut kept = Bookmarks::load(&file);
        let path = value["path"].as_str().unwrap_or("");
        let changed = match command {
            "bookmarks" => false,
            "bookmark_add" => {
                kept.add(&place, path, value["name"].as_str().unwrap_or(""))?;
                true
            }
            "bookmark_remove" => kept.remove(&place, path),
            "bookmark_shift" => kept.shift(&place, path, value["up"].as_bool().unwrap_or(true)),
            _ => return Err("Unknown bookmark action.".into()),
        };
        if changed {
            kept.save(&file)?;
        }
        Ok(json!({"ok":true,"place":place,"bookmarks":kept.of(&place)}))
    }
}
impl qobject::SessionManager {
    /// The system a tab connects to, as its monitoring choice is remembered.
    fn monitoring_key(&self, id: &str) -> Option<String> {
        let session = self.rust().origins.get(id)?.as_ref()?;
        let username = match &session.settings {
            Settings::Ssh { username, .. } | Settings::Sftp { username, .. } => username.clone(),
            _ => return None,
        };
        Some(linxterm_core::monitoring::Remembered::key(
            &username,
            &session.host,
            session.port,
        ))
    }
    /// Whether a tab's first connection starts monitoring.
    pub(super) fn monitoring_choice(&self, id: &str) -> bool {
        let default = self.rust().workspace.preferences.monitoring_default;
        let Some(key) = self.monitoring_key(id) else {
            return default;
        };
        remembered_path(self.rust().path.as_deref())
            .map(|path| linxterm_core::monitoring::Remembered::load(&path).initial(&key, default))
            .unwrap_or(default)
    }
    pub(super) fn remember_monitoring(&self, id: &str, enabled: bool) {
        let (Some(key), Some(path)) = (
            self.monitoring_key(id),
            remembered_path(self.rust().path.as_deref()),
        ) else {
            return;
        };
        let mut remembered = linxterm_core::monitoring::Remembered::load(&path);
        if remembered.get(&key) != Some(enabled) {
            remembered.set(&key, enabled);
            let _ = remembered.save(&path);
        }
    }
}

impl qobject::SessionManager {
    /// The saved session a tab was opened from; quick connections have none and keep nothing.
    fn saved_session(&self, tab: &str) -> Option<String> {
        let id = &self.rust().origins.get(tab)?.as_ref()?.id;
        self.rust()
            .store
            .sessions
            .iter()
            .any(|s| &s.id == id)
            .then(|| id.clone())
    }
    /// A tab's first look at its queue brings back what its session left unfinished, paused,
    /// unless another open tab of that session already holds it.
    fn restore_queue(mut self: Pin<&mut Self>, tab: &str) {
        let (Some(session), Some(path)) = (
            self.as_ref().saved_session(tab),
            kept_queues_path(self.rust().path.as_deref()),
        ) else {
            return;
        };
        let held =
            self.rust().queues.keys().any(|other| {
                self.as_ref().saved_session(other).as_deref() == Some(session.as_str())
            });
        if held {
            return;
        }
        let operations = read_kept(&path)
            .get(&session)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if operations.is_empty() {
            return;
        }
        let mut queue = linxterm_core::sftp::queue::TransferQueue::default();
        queue.restore(operations);
        self.as_mut()
            .rust_mut()
            .queues
            .insert(tab.to_string(), queue);
    }
    /// Writes each saved session's unfinished transfers, when they change. A closed tab's
    /// entry stays as it was last written, for the session's next connection.
    pub(super) fn keep_queues(mut self: Pin<&mut Self>) {
        let Some(path) = kept_queues_path(self.rust().path.as_deref()) else {
            return;
        };
        let mut current = std::collections::BTreeMap::new();
        // A fetch to drag out goes into a folder that ends with its tab, so it is not kept.
        let dragging = drag_root(self.rust().path.as_deref());
        // Nor is a browser download on its way, since its private copy ends with this run.
        let staging = super::browser_bridge::staging_root(self.rust().path.as_deref());
        for (tab, queue) in &self.rust().queues {
            if let Some(session) = self.as_ref().saved_session(tab) {
                let operations: Vec<Value> = queue
                    .unfinished()
                    .into_iter()
                    .filter(|operation| {
                        !operation["local"].as_str().is_some_and(|local| {
                            dragging
                                .as_ref()
                                .is_some_and(|root| std::path::Path::new(local).starts_with(root))
                        }) && !operation["locals"][0].as_str().is_some_and(|local| {
                            staging
                                .as_ref()
                                .is_some_and(|root| std::path::Path::new(local).starts_with(root))
                        })
                    })
                    .collect();
                current.insert(session, operations);
            }
        }
        let summary = serde_json::to_string(&current).unwrap_or_default();
        if summary == self.rust().kept_queues {
            return;
        }
        let mut kept = read_kept(&path);
        for (session, operations) in current {
            if operations.is_empty() {
                kept.remove(&session);
            } else {
                kept.insert(session, Value::Array(operations));
            }
        }
        // Sessions since deleted keep nothing.
        let saved: std::collections::BTreeSet<String> = self
            .rust()
            .store
            .sessions
            .iter()
            .map(|s| s.id.clone())
            .collect();
        kept.retain(|session, _| saved.contains(session));
        let text = json!({"format":KEPT_QUEUES_FORMAT,"sessions":kept}).to_string();
        let staged = path.with_extension("json.part");
        if std::fs::write(&staged, text).is_ok() && std::fs::rename(&staged, &path).is_ok() {
            self.as_mut().rust_mut().kept_queues = summary;
        }
    }
    /// Transfers wait here, and each file connection runs them one at a time.
    pub(super) fn queue_action(
        mut self: Pin<&mut Self>,
        command: &str,
        id: &str,
        value: &Value,
    ) -> Result<Value, String> {
        let item = || value["item"].as_u64().ok_or("Choose a transfer.");
        let mut cancel_running = false;
        let mut added = 0;
        if command == "queue_status" && !self.rust().queues.contains_key(id) {
            self.as_mut().restore_queue(id);
        }
        {
            let mut owner = self.as_mut().rust_mut();
            if command == "queue_status" && !owner.queues.contains_key(id) {
                return Ok(json!({"ok":true,"queue":TransferQueue::default().view()}));
            }
            let queue = owner.queues.entry(id.to_string()).or_default();
            match command {
                "queue_status" => {}
                "queue_add" => {
                    added = queue.add(value["operation"].clone())?;
                }
                "queue_shift" => {
                    queue.shift(item()?, value["earlier"].as_bool().unwrap_or(true))?
                }
                "queue_remove" => queue.remove(item()?)?,
                "queue_retry" => queue.retry(item()?)?,
                "queue_clear" => queue.clear_finished(),
                "queue_pause" => queue.set_paused(value["paused"].as_bool().unwrap_or(false)),
                "queue_cancel_all" => cancel_running = queue.cancel_all(),
                _ => return Err("Unknown transfer queue action.".into()),
            }
        }
        if cancel_running {
            if let Some(connection) = self.rust().files.get(id) {
                connection.cancel();
            }
        }
        self.as_mut().pump_transfer_queues();
        let queue = self.rust().queues.get(id);
        let job_id = queue.map_or(0, |queue| queue.job_of(added));
        Ok(json!({"ok":true,"queue":queue.map(TransferQueue::view),"job_id":job_id,"item":added}))
    }
    pub(super) fn pump_transfer_queues(mut self: Pin<&mut Self>) {
        let now = std::time::Instant::now();
        let mut queues = std::mem::take(&mut self.as_mut().rust_mut().queues);
        for (id, queue) in &mut queues {
            match self.rust().files.get(id) {
                Some(connection) => queue.step(connection, now),
                None => queue.connection_lost(),
            }
        }
        self.as_mut().rust_mut().queues = queues;
        self.as_mut().keep_queues();
    }
    pub fn sftp_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
        secret: &QString,
    ) -> QString {
        let result = (|| -> Result<Value, String> {
            let value: Value =
                serde_json::from_str(&payload.to_string()).map_err(|e| e.to_string())?;
            let id = value["id"]
                .as_str()
                .ok_or("Choose an SSH tab.")?
                .to_string();
            // A fresh folder for one fetch to drag out, so nothing there is in the way.
            if command.to_string() == "drag_folder" {
                let folder = drag_folder(self.rust().path.as_deref(), &id)
                    .ok_or("LinXTerm has no data folder for dragging files out.")?;
                let fresh = folder.join(format!(
                    "{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                ));
                std::fs::create_dir_all(&fresh)
                    .map_err(|e| format!("Cannot make a folder to drag from: {e}"))?;
                return Ok(json!({"ok":true,"path":fresh.to_string_lossy()}));
            }
            if command.to_string().starts_with("bookmark") {
                return self.bookmark_action(&id, &command.to_string(), &value);
            }
            if command.to_string().starts_with("queue_") {
                return self
                    .as_mut()
                    .queue_action(&command.to_string(), &id, &value);
            }
            let session = self
                .rust()
                .origins
                .get(origin_tab(&id))
                .and_then(|s| s.as_ref())
                .filter(|s| {
                    id == origin_tab(&id)
                        || (id.ends_with(LOCAL_PANE) && matches!(s.settings, Settings::File { .. }))
                        || (is_second(&id)
                            && matches!(
                                s.settings,
                                Settings::Ssh { .. }
                                    | Settings::Sftp { .. }
                                    | Settings::Ftp { .. }
                                    | Settings::S3 { .. }
                            ))
                })
                .filter(|s| {
                    matches!(
                        s.settings,
                        Settings::Ssh { .. }
                            | Settings::Ftp { .. }
                            | Settings::File { .. }
                            | Settings::S3 { .. }
                            | Settings::Sftp { .. }
                            | Settings::Rdp {
                                file_helper: true,
                                ..
                            }
                    )
                })
                .map(linxterm_core::Session::for_files)
                .ok_or("Select an open SSH, SFTP or FTP tab, or an RDP tab with its file panel on, to use its file browser.")?;
            // An RDP tab's files come through the helper, once it runs in the remote computer.
            if let Settings::Rdp {
                username, domain, ..
            } = &session.settings
            {
                if command.to_string() == "helper_status" {
                    let (state, sessions) = super::rdp_files::state(&id);
                    return Ok(json!({"ok":true,"state":state,"sessions":sessions,
                        "problem":super::rdp_files::problem(&id),
                        "unsent":super::rdp_files::unsent(&id),
                        "connected":self.rust().files.contains_key(&id)}));
                }
                if command.to_string() == "helper_start" {
                    return self.as_ref().start_helper_step(&id, &value);
                }
                // Or its Windows file shares, through LinXTerm's file share bridge, signed in
                // with the password the person typed for this connection.
                if command.to_string() == "connect" && value["via"] == "smb" {
                    if self.rust().files.len() >= self.file_limit()
                        && !self.rust().files.contains_key(&id)
                    {
                        return Err(
                            "Close a file connection before opening another, or allow more in Settings, SSH.".into(),
                        );
                    }
                    // The bridge connects directly, and what answers cannot prove which computer it is.
                    if session.reached_indirectly() {
                        return Err("This session goes through a VPN, a proxy or a gateway, which its computer's file shares cannot. Use the file helper, or its OpenSSH Server.".into());
                    }
                    let port = u16::try_from(value["port"].as_u64().unwrap_or(445))
                        .ok()
                        .filter(|p| *p > 0)
                        .ok_or("Choose a port from 1 to 65535.")?;
                    let account = match value["username"].as_str().map(str::trim) {
                        Some(name) if !name.is_empty() => name.to_string(),
                        _ if domain.is_empty() || username.contains(['\\', '@']) => {
                            username.clone()
                        }
                        _ => format!("{domain}\\{username}"),
                    };
                    let share = value["share"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                    let program = super::rdp_files::share_bridge()
                        .ok_or("LinXTerm's file share bridge is missing from this installation.")?;
                    self.as_mut().rust_mut().files.remove(&id);
                    let connection = SftpConnection::connect_smb(
                        linxterm_core::sftp::ShareTarget {
                            host: session.host.clone(),
                            port,
                            share,
                            username: account,
                            password: secret.to_string(),
                        },
                        program,
                    )?;
                    self.as_mut()
                        .rust_mut()
                        .files
                        .insert(id.clone(), connection);
                    if let Some(queue) = self.as_mut().rust_mut().queues.get_mut(&id) {
                        queue.connection_lost();
                        queue.set_paused(true);
                    }
                    let connection = &self.rust().files[&id];
                    let mut value = serde_json::to_value(connection.snapshot()).unwrap_or_default();
                    value["ok"] = json!(true);
                    return Ok(value);
                }
                // The fallback: the same computer's own OpenSSH Server, when the person asks.
                if command.to_string() == "connect" && value["via"] == "ssh" {
                    if self.rust().files.len() >= self.file_limit()
                        && !self.rust().files.contains_key(&id)
                    {
                        return Err(
                            "Close a file connection before opening another, or allow more in Settings, SSH.".into(),
                        );
                    }
                    let port = u16::try_from(value["port"].as_u64().unwrap_or(22))
                        .map_err(|_| "Choose a port from 1 to 65535.".to_string())?;
                    let ssh = session.rdp_over_ssh(port, value["username"].as_str())?;
                    let ssh = self.vpn_route(ssh)?;
                    self.as_mut().rust_mut().files.remove(&id);
                    let known_hosts = None;
                    let connection = SftpConnection::connect_as(ssh, known_hosts, None, false)?;
                    self.as_mut()
                        .rust_mut()
                        .files
                        .insert(id.clone(), connection);
                    if let Some(queue) = self.as_mut().rust_mut().queues.get_mut(&id) {
                        queue.connection_lost();
                        queue.set_paused(true);
                    }
                    let connection = &self.rust().files[&id];
                    let mut value = serde_json::to_value(connection.snapshot()).unwrap_or_default();
                    value["ok"] = json!(true);
                    return Ok(value);
                }
                if command.to_string() == "connect" {
                    if self.rust().files.len() >= self.file_limit()
                        && !self.rust().files.contains_key(&id)
                    {
                        return Err(
                            "Close a file connection before opening another, or allow more in Settings, SSH.".into(),
                        );
                    }
                    let link = super::rdp_files::take(&id).ok_or(
                        "Start the file helper in the remote computer first, then connect.",
                    )?;
                    let user = if domain.is_empty() {
                        username.clone()
                    } else {
                        format!("{domain}\\{username}")
                    };
                    let connection = SftpConnection::connect_channel(&session.host, &user, link)?;
                    self.as_mut()
                        .rust_mut()
                        .files
                        .insert(id.clone(), connection);
                    if let Some(queue) = self.as_mut().rust_mut().queues.get_mut(&id) {
                        queue.connection_lost();
                        queue.set_paused(true);
                    }
                    let connection = &self.rust().files[&id];
                    let mut value = serde_json::to_value(connection.snapshot()).unwrap_or_default();
                    value["ok"] = json!(true);
                    return Ok(value);
                }
            }
            if command.to_string() == "connect" {
                if self.rust().files.len() >= self.file_limit()
                    && !self.rust().files.contains_key(&id)
                {
                    return Err(
                        "Close an SFTP connection before opening another, or allow more in Settings, SSH.".into(),
                    );
                }
                self.as_mut().rust_mut().files.remove(&id);
                let mut session = session;
                if let Some(user) = value["username"].as_str() {
                    if let Settings::Ssh { username, .. } = &mut session.settings {
                        *username = user.into();
                    }
                }
                let known_hosts = None;
                // A second connection uses what its tab's terminal sign-in holds, as the tab's own
                // file connection does; without it, it asks in its pane.
                let cache = self
                    .rust()
                    .ssh_auth
                    .get(origin_tab(&id))
                    .map(|a| a.cache.clone());
                let as_root = value["as_root"].as_bool().unwrap_or(false);
                let connection = SftpConnection::connect_as(session, known_hosts, cache, as_root)?;
                self.as_mut()
                    .rust_mut()
                    .files
                    .insert(id.clone(), connection);
                // What waits was asked for as the previous user, so it must not run as this one.
                if let Some(queue) = self.as_mut().rust_mut().queues.get_mut(&id) {
                    queue.connection_lost();
                    queue.set_paused(true);
                }
            } else if command.to_string() == "disconnect" {
                if let Some(connection) = self.as_mut().rust_mut().files.remove(&id) {
                    connection.close_in_background();
                }
                return Ok(
                    json!({"ok":true,"phase":"disconnected","message":"SFTP disconnected."}),
                );
            } else if command.to_string() == "status" && !self.rust().files.contains_key(&id) {
                return Ok(
                    json!({"ok":true,"phase":"not_connected","message":"Connect SFTP to browse this SSH host.","entries":[]}),
                );
            }
            let connection = self.rust().files.get(&id).ok_or("Connect SFTP first.")?;
            if command.to_string() == "services" {
                return Ok(connection.services());
            }
            match command.to_string().as_str() {
                "connect" | "status" => (),
                "follow" => connection.set_follow_folder(
                    value["enabled"]
                        .as_bool()
                        .ok_or("Choose whether to follow the terminal folder.")?,
                ),
                "monitoring" => {
                    let enabled = value["enabled"]
                        .as_bool()
                        .ok_or("Choose whether to monitor this connection.")?;
                    connection.set_monitoring(enabled, true);
                    // Remembered for this system, so its next connections start the same way.
                    self.as_ref().remember_monitoring(&id, enabled);
                }
                "monitoring_processes" => connection.set_processes(
                    value["enabled"]
                        .as_bool()
                        .ok_or("Choose whether to read the processes.")?,
                ),
                "folder_setup" => {
                    return Ok(json!({"ok":true,"command":linxterm_core::directory::BASH_SETUP}))
                }
                "respond" => connection.respond(
                    value["request_id"]
                        .as_u64()
                        .ok_or("Invalid sign-in request.")?,
                    secret.to_string(),
                )?,
                "resolve_conflict" => connection.resolve_conflict(
                    value["request_id"]
                        .as_u64()
                        .ok_or("Invalid file conflict request.")?,
                    serde_json::from_value(value["choice"].clone())
                        .map_err(|_| "Choose skip, replace or cancel.".to_string())?,
                    value["apply_all"].as_bool().unwrap_or(false),
                )?,
                "read_text" => {
                    let job = value["job"].as_u64().ok_or("Invalid file job.")?;
                    let text = connection
                        .remote_text(job)
                        .ok_or("This file is no longer available. Reload it.")?;
                    let mut result = serde_json::to_value(text.as_ref()).unwrap();
                    result["ok"] = json!(true);
                    return Ok(result);
                }
                "release_text" => connection.release_text(value["job"].as_u64()),
                // A finished disk scan, with the last one of the same folder on the same system,
                // which it then replaces.
                "disk_read" => {
                    let job = value["job"].as_u64().ok_or("Invalid disk job.")?;
                    let scan = connection
                        .disk_scan(job)
                        .ok_or("This scan is no longer kept. Measure again.")?;
                    let snapshot = connection.snapshot();
                    let key = format!("{}@{}:{}", snapshot.username, snapshot.host, scan.root);
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or_default();
                    let previous = self.rust().path.as_ref().and_then(|data| {
                        linxterm_core::sftp::disk::remember(
                            &data.with_file_name("disk-scans.json"),
                            &key,
                            &scan,
                            now,
                        )
                    });
                    connection.release_disk_scan(job);
                    return Ok(
                        json!({"ok":true,"scan":scan.as_ref(),"previous":previous,"host":snapshot.host}),
                    );
                }
                // Two panes' listed trees, matched. Waits while either listing runs.
                "compare" => {
                    let other_id = value["right"].as_str().ok_or("Choose the other pane.")?;
                    let other = self
                        .rust()
                        .files
                        .get(other_id)
                        .ok_or("The other pane is not connected.")?;
                    let tree_of = |c: &SftpConnection,
                                   job: Option<u64>|
                     -> Result<Option<_>, String> {
                        let job = job.ok_or("Compare again: a listing is missing.")?;
                        if let Some(tree) = c.remote_tree(job) {
                            return Ok(Some(tree));
                        }
                        let snapshot = c.snapshot();
                        if snapshot.job.id == job && snapshot.job.state == "running" {
                            return Ok(None);
                        }
                        if snapshot.job.id == job && !snapshot.job.message.is_empty() {
                            return Err(snapshot.job.message);
                        }
                        Err("The listing ended before it could be compared. Compare again.".into())
                    };
                    let left = tree_of(connection, value["left_job"].as_u64())?;
                    let right = tree_of(other, value["right_job"].as_u64())?;
                    let (Some(left), Some(right)) = (left, right) else {
                        return Ok(json!({"ok":true,"waiting":true}));
                    };
                    let fold = value["fold_case"].as_bool().unwrap_or(false);
                    let differences =
                        linxterm_core::sftp::compare::compare(&left.entries, &right.entries, fold);
                    connection.release_tree(left.job_id);
                    other.release_tree(right.job_id);
                    return Ok(
                        json!({"ok":true,"waiting":false,"left_root":left.root,"right_root":right.root,
                        "left_items":left.entries.len(),"right_items":right.entries.len(),"differences":differences}),
                    );
                }
                // The server copies the files itself: within itself, or to the other pane's server
                // with its own scp, told the host key this computer checked for that server.
                "server_copy" => {
                    let sources: Vec<String> = serde_json::from_value(value["sources"].clone())
                        .map_err(|_| "Choose what to copy.".to_string())?;
                    let destination = value["destination"]
                        .as_str()
                        .ok_or("Choose the folder to copy into.")?
                        .to_string();
                    let to = match value["to"].as_str().filter(|s| !s.is_empty()) {
                        None => None,
                        Some(other_id) => {
                            let other = self
                                .rust()
                                .files
                                .get(other_id)
                                .ok_or("The other pane is not connected.")?;
                            let session = self
                                .rust()
                                .origins
                                .get(origin_tab(other_id))
                                .cloned()
                                .flatten()
                                .ok_or("The other pane's server is not known.")?;
                            if !matches!(
                                session.settings,
                                Settings::Ssh { .. } | Settings::Sftp { .. }
                            ) {
                                return Err(
                                    "Only an SSH or SFTP server can receive what a server sends."
                                        .into(),
                                );
                            }
                            let snapshot = other.snapshot();
                            Some(linxterm_core::sftp::CopyTarget {
                                host: session.host.clone(),
                                port: session.port,
                                user: snapshot.username.clone(),
                                identity: value["identity"].as_str().unwrap_or("").trim().into(),
                                host_key: other.host_key().ok_or(
                                    "LinXTerm has no checked host key for the other server, so it cannot tell this server which key to expect.",
                                )?,
                            })
                        }
                    };
                    let job = connection.submit(Operation::ServerCopy {
                        sources,
                        destination,
                        to,
                    })?;
                    return Ok(json!({"ok":true,"job_id":job}));
                }
                "add_forward" => {
                    let spec = serde_json::from_value(value["forward"].clone())
                        .map_err(|e| format!("Check the tunnel settings: {e}"))?;
                    return Ok(json!({"ok":true,"forward_id":connection.add_forward(spec)?}));
                }
                "remove_forward" => connection
                    .remove_forward(value["forward_id"].as_u64().ok_or("Choose a tunnel.")?)?,
                "cancel" => connection.cancel(),
                "submit" => {
                    let operation: Operation = serde_json::from_value(value["operation"].clone())
                        .map_err(|e| e.to_string())?;
                    let job = connection.submit(operation)?;
                    return Ok(json!({"ok":true,"job_id":job}));
                }
                _ => return Err("Unknown SFTP action.".into()),
            }
            let mut snapshot = serde_json::to_value(connection.snapshot()).unwrap();
            snapshot["ok"] = json!(true);
            Ok(snapshot)
        })();
        QString::from(
            match result {
                Ok(value) => value.to_string(),
                Err(error) => json!({"ok":false,"error":error}).to_string(),
            }
            .as_str(),
        )
    }
}
