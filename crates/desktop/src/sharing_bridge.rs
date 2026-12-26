//! Sharing: shared session lists read from a team's file, and terminal tabs shared
//! live with another person. A shared list's sessions sit in the session store in memory only:
//! saving writes the person's own sessions, and a shared session that was changed becomes their own
//! copy. A shared tab's guests are let in by the person, in the window; agents cannot share a tab
//! or answer a guest.
use super::*;
use linxterm_core::shared_sessions::{self, is_shared};
use linxterm_core::Session;
use serde_json::{json, Value};

impl qobject::SessionManager {
    /// Reads every shared list again, and puts its sessions beside the person's own.
    pub(super) fn read_shared_lists(mut self: Pin<&mut Self>) {
        let sources = self.rust().workspace.preferences.shared_sessions.clone();
        let own: Vec<Session> = self
            .rust()
            .store
            .sessions
            .iter()
            .filter(|s| !is_shared(&s.id))
            .cloned()
            .collect();
        let (shared, said) = shared_sessions::read_all(&sources, &own);
        let said: Vec<Value> = said
            .into_iter()
            .map(|(name, result)| match result {
                Ok(count) => json!({"name": name, "sessions": count}),
                Err(error) => json!({"name": name, "error": error}),
            })
            .collect();
        let mut sessions = own;
        sessions.extend(shared.iter().cloned());
        self.as_mut().rust_mut().store.sessions = sessions;
        self.as_mut().rust_mut().shared_sessions = shared;
        self.as_mut().rust_mut().shared_said = Value::Array(said);
        self.as_mut().refresh();
    }

    /// The sessions to save: the person's own, with a changed shared session as their own copy.
    /// Returns the store to save and how many copies were made.
    pub(super) fn own_sessions(&self, mut candidate: SessionStore) -> (SessionStore, usize) {
        let shared = &self.rust().shared_sessions;
        let mut copies = 0;
        let mut kept: Vec<Session> = Vec::with_capacity(candidate.sessions.len());
        let taken: Vec<String> = candidate
            .sessions
            .iter()
            .filter(|s| !is_shared(&s.id))
            .map(|s| s.id.clone())
            .collect();
        let mut taken = taken;
        for mut session in std::mem::take(&mut candidate.sessions) {
            if !is_shared(&session.id) {
                kept.push(session);
                continue;
            }
            if shared.contains(&session) {
                continue;
            }
            // "shared-<mark>-<id>" becomes "<id>", or "<id>-copy", "<id>-copy-2" if that is taken.
            let plain = session
                .id
                .splitn(3, '-')
                .nth(2)
                .unwrap_or("copy")
                .to_string();
            let mut id = plain.clone();
            let mut n = 1;
            while taken.contains(&id) {
                id = if n == 1 {
                    format!("{plain}-copy")
                } else {
                    format!("{plain}-copy-{n}")
                };
                n += 1;
            }
            taken.push(id.clone());
            session.id = id;
            session.folder = session
                .folder
                .strip_prefix("Shared/")
                .unwrap_or(&session.folder)
                .to_string();
            kept.push(session);
            copies += 1;
        }
        candidate.sessions = kept;
        (candidate, copies)
    }

    /// The saved store again with the shared lists' sessions beside it.
    pub(super) fn with_shared(&self, saved: SessionStore) -> SessionStore {
        let mut store = saved;
        let shared: Vec<Session> = self
            .rust()
            .shared_sessions
            .iter()
            .filter(|s| !store.sessions.iter().any(|o| o.id == s.id))
            .cloned()
            .collect();
        store.sessions.extend(shared);
        store
    }

    fn share_of(
        &self,
        id: &str,
    ) -> Result<std::sync::Arc<linxterm_core::tab_sharing::Share>, String> {
        self.rust()
            .terminals
            .get(id)
            .ok_or("Choose an open terminal tab.")?
            .2
            .share()
            .filter(|s| !s.is_stopped())
            .cloned()
            .ok_or_else(|| "This tab is not shared.".to_string())
    }

    fn share_view(share: &linxterm_core::tab_sharing::Share) -> Value {
        let status = share.status();
        let host = match status.listening.parse::<std::net::IpAddr>() {
            Ok(ip) if ip.is_unspecified() => linxterm_core::tab_sharing::outward_address()
                .map(|a| a.to_string())
                .unwrap_or_else(|| "127.0.0.1".into()),
            _ => status.listening.clone(),
        };
        json!({
            "invitation": share.invitation(&host),
            "host": host,
            "status": status,
        })
    }

    pub(super) fn share_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| {
            payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let id = text("id");
        let guest = payload.get("guest").and_then(Value::as_u64).unwrap_or(0);
        let typing = payload
            .get("typing")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        match action {
            // The shared session lists, read again, and what each said.
            "shared_lists" => {
                if payload.get("reload").and_then(Value::as_bool) == Some(true) {
                    self.as_mut().read_shared_lists();
                }
                Ok(json!({
                    "lists": self.rust().shared_said,
                    "sessions": self.rust().shared_sessions.len(),
                }))
            }
            "share_start" => {
                let bind: std::net::IpAddr = match text("address").as_str() {
                    "" | "local" => std::net::Ipv4Addr::LOCALHOST.into(),
                    "all" => std::net::Ipv4Addr::UNSPECIFIED.into(),
                    other => other
                        .parse()
                        .map_err(|_| format!("{other} is not an address of this computer."))?,
                };
                let port = payload.get("port").and_then(Value::as_u64).unwrap_or(0);
                let port = u16::try_from(port).map_err(|_| "Choose a port up to 65535.")?;
                let share = self
                    .as_mut()
                    .rust_mut()
                    .terminals
                    .get_mut(&id)
                    .ok_or("Choose an open terminal tab.")?
                    .2
                    .start_share(bind, port)?;
                let view = Self::share_view(&share);
                self.as_mut().set_notice(QString::from(
                    "This tab is shared. Guests wait for your yes.",
                ));
                Ok(view)
            }
            "share_status" => {
                let share = self.share_of(&id)?;
                Ok(Self::share_view(&share))
            }
            // Every shared tab, and its guests waiting for an answer.
            "share_list" => {
                let tabs: Vec<Value> = self
                    .rust()
                    .terminals
                    .iter()
                    .filter_map(|(key, (name, _, terminal))| {
                        let share = terminal.share().filter(|s| !s.is_stopped())?;
                        let status = share.status();
                        let waiting = status
                            .guests
                            .iter()
                            .filter(|g| g.phase == linxterm_core::tab_sharing::Phase::Asking)
                            .count();
                        Some(json!({"id": key, "name": name, "guests": status.guests.len(), "waiting": waiting}))
                    })
                    .collect();
                Ok(Value::Array(tabs))
            }
            "share_admit" => {
                self.share_of(&id)?.admit(guest, typing)?;
                Ok(Value::Null)
            }
            "share_refuse" => {
                self.share_of(&id)?.refuse(guest)?;
                Ok(Value::Null)
            }
            "share_typing" => {
                self.share_of(&id)?.set_typing(guest, typing)?;
                Ok(Value::Null)
            }
            "share_stop" => {
                if let Some((_, _, terminal)) = self.as_mut().rust_mut().terminals.get_mut(&id) {
                    terminal.stop_share();
                }
                self.as_mut()
                    .set_notice(QString::from("This tab is no longer shared."));
                Ok(Value::Null)
            }
            // Another person's shared tab, in a tab of its own here.
            "share_join" => {
                let name = text("name");
                let name = if name.trim().is_empty() {
                    std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" })
                        .unwrap_or_else(|_| "A guest".into())
                } else {
                    name
                };
                let mut terminal = Terminal::shared_guest(&text("invitation"), &name, 30, 100)?;
                let shown = linxterm_core::tab_sharing::Invitation::parse(&text("invitation"))
                    .map(|i| format!("Shared tab on {}", i.host))
                    .unwrap_or_else(|_| "Shared tab".into());
                self.as_mut().prepare_terminal(&mut terminal, &shown, None);
                self.as_mut().rust_mut().next_terminal += 1;
                let key = format!("terminal-{}", self.rust().next_terminal);
                self.as_mut()
                    .rust_mut()
                    .terminals
                    .insert(key.clone(), (shown, "shared".to_string(), terminal));
                self.as_mut().rust_mut().origins.insert(key.clone(), None);
                self.as_mut().refresh_terminals();
                Ok(json!({"id": key}))
            }
            _ => Err(format!("Unknown sharing action {action}.")),
        }
    }
}
