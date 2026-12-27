use super::*;
use serde_json::{json, Value};
impl qobject::SessionManager {
    pub(super) fn password_entries(&self) -> BTreeMap<String, String> {
        let mut entries = BTreeMap::new();
        for session in &self.rust().store.sessions {
            if let Settings::Rdp {
                username, domain, ..
            } = &session.settings
            {
                entries.insert(
                    linxterm_core::credentials::rdp_password_key(
                        &session.host,
                        session.port,
                        username,
                        domain,
                    ),
                    format!(
                        "{} · RDP · {}@{}:{}",
                        session.name,
                        username,
                        session.host.trim_matches(['[', ']']),
                        session.port
                    ),
                );
            }

            if let Settings::Ssh {
                username, options, ..
            } = &session.settings
            {
                let user = if username.is_empty() {
                    std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" })
                        .unwrap_or_default()
                } else {
                    username.clone()
                };
                let host = session.host.trim_matches(['[', ']']);
                entries.insert(
                    linxterm_core::credentials::password_key(host, session.port, &user),
                    format!("{} · {user}@{host}:{}", session.name, session.port),
                );
                if !options.jump_host.is_empty() {
                    if let Ok((user, host, port)) =
                        linxterm_core::sftp::jump_endpoint(&options.jump_host, &user)
                    {
                        entries.insert(
                            linxterm_core::credentials::password_key(&host, port, &user),
                            format!("{} gateway · {user}@{host}:{port}", session.name),
                        );
                    }
                }
            }
        }
        for (id, (_, session)) in &self.rust().desktops {
            if let Some(runtime) = self.rust().reconnects.get(id) {
                if !runtime.rdp_vault.key().is_empty() {
                    entries.insert(
                        runtime.rdp_vault.key().to_owned(),
                        format!(
                            "{} · RDP · {}@{}:{}",
                            session.name,
                            runtime.username,
                            session.host.trim_matches(['[', ']']),
                            session.port
                        ),
                    );
                }
            }
        }
        entries
    }
    pub(super) fn managed_ssh(
        &self,
        session: &Session,
    ) -> Result<(Terminal, linxterm_core::credentials::Broker), String> {
        self.managed_ssh_cached(session, Default::default())
    }
    pub(super) fn managed_ssh_cached(
        &self,
        session: &Session,
        cache: std::sync::Arc<linxterm_core::credentials::Cache>,
    ) -> Result<(Terminal, linxterm_core::credentials::Broker), String> {
        let runtime = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .ok_or("Application data unavailable.")?
            .join("ssh-runtime");
        let persistent = self.rust().store.sessions.iter().any(|s| {
            s.id == session.id
                && s.host == session.host
                && s.port == session.port
                // One that goes through a VPN is the saved session with the VPN's port as its proxy.
                && (s.settings == session.settings || s.vpn.is_some() && s.goes_as(session))
        });
        let policy = if persistent {
            self.rust().workspace.preferences.password_policy.as_str()
        } else {
            "never"
        };
        let auth = linxterm_core::credentials::Broker::with_cache(
            session.clone(),
            &runtime,
            policy,
            false,
            cache,
        )?;
        let directory = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .ok_or("Cannot locate sign-in helper.")?
            .to_path_buf();
        let deployed = directory.join(if cfg!(windows) {
            "LinXTerm-MCP.exe"
        } else {
            "LinXTerm-MCP"
        });
        // OpenSSH starts it: from the Microsoft Store, by the name Windows keeps for it.
        let kept = linxterm_core::store_app::name_for("LinXTerm-MCP.exe");
        let helper = if let Some(kept) = kept {
            kept
        } else if deployed.is_file() {
            deployed
        } else {
            directory.join(if cfg!(windows) {
                "linxterm-cli.exe"
            } else {
                "linxterm-cli"
            })
        };
        // X11 forwarding only once allowed in Settings, whatever the session asks.
        let without_x11;
        let session = if self.rust().workspace.preferences.x11_allowed {
            session
        } else {
            without_x11 = linxterm_core::without_x11(session);
            &without_x11
        };
        let terminal = Terminal::ssh_managed(session, 30, 100, None, Some((&auth, &helper)))?;
        Ok((terminal, auth))
    }
    pub fn ssh_action(
        mut self: Pin<&mut Self>,
        command: &QString,
        payload: &QString,
        secret: &QString,
    ) -> QString {
        let result = (|| -> Result<Value, String> {
            let value: Value =
                serde_json::from_str(&payload.to_string()).map_err(|e| e.to_string())?;
            let id = value["id"].as_str().unwrap_or("");
            match command.to_string().as_str() {
                "credentials" => {
                    return Ok(
                        json!({"entries":self.password_entries().into_iter().map(|(key,name)|json!({"key":key,"name":name})).collect::<Vec<_>>()}),
                    )
                }
                "poll" => {
                    let statuses: Vec<_> = self
                        .rust()
                        .ssh_auth
                        .iter()
                        .map(|(id, b)| (id.clone(), b.status()))
                        .collect();
                    for (id, status) in &statuses {
                        if status.authenticated && !self.rust().files_started.contains(id) {
                            self.as_mut().rust_mut().files_started.insert(id.clone());
                            let session = self
                                .rust()
                                .origins
                                .get(id)
                                .and_then(|s| s.clone())
                                .ok_or("SSH tab closed.")?;
                            let cache = self.rust().ssh_auth[id].cache.clone();
                            let known = None;
                            if self.rust().files.len() < self.file_limit() {
                                let connection =
                                    linxterm_core::sftp::SftpConnection::connect_with_credentials(
                                        session,
                                        known,
                                        Some(cache),
                                    )?;
                                let initial = self.as_ref().monitoring_choice(id);
                                let (follow, monitoring) = {
                                    let mut owner = self.as_mut().rust_mut();
                                    let runtime = owner.reconnects.entry(id.clone()).or_default();
                                    if !runtime.monitoring_decided {
                                        runtime.monitoring_decided = true;
                                        runtime.monitoring = initial;
                                    }
                                    (runtime.follow_folder, runtime.monitoring)
                                };
                                connection.set_follow_folder(follow);
                                connection.set_monitoring(monitoring, false);
                                self.as_mut()
                                    .rust_mut()
                                    .files
                                    .insert(id.clone(), connection);
                            } else {
                                self.as_mut().set_notice(QString::from("SSH connected; the file connection limit is reached. Disconnect a file browser, or allow more in Settings, SSH."));
                            }
                        }
                    }
                    return Ok(
                        json!({"connections":statuses.into_iter().map(|(id,status)|json!({"id":id,"status":status})).collect::<Vec<_>>(),"credential_notice":self.rust().credential_notice.lock().unwrap().clone()}),
                    );
                }
                "respond" | "reject" => {
                    let auth = self.rust().ssh_auth.get(id).ok_or("SSH sign-in ended.")?;
                    let request = value["request_id"]
                        .as_u64()
                        .ok_or("Invalid sign-in request.")?;
                    if command.to_string() == "respond" {
                        auth.respond(
                            request,
                            secret.to_string(),
                            value["remember"].as_bool().unwrap_or(false),
                        )?;
                        if let Some(runtime) = self.as_mut().rust_mut().reconnects.get_mut(id) {
                            runtime.state.stopped = false;
                        }
                    } else {
                        auth.reject(request)?;
                        if let Some(runtime) = self.as_mut().rust_mut().reconnects.get_mut(id) {
                            runtime.state.stop();
                            runtime.forget_password();
                        }
                    }
                }
                "forget" => {
                    let key = value["key"]
                        .as_str()
                        .ok_or("Choose a saved account.")?
                        .to_string();
                    if !self.password_entries().contains_key(&key) {
                        return Err("Choose an account listed by the password manager.".into());
                    }
                    let notice = self.rust().credential_notice.clone();
                    *notice.lock().unwrap() = "Removing saved password…".into();
                    std::thread::spawn(move || {
                        *notice.lock().unwrap() = match linxterm_core::credentials::forget(&key) {
                            Ok(()) => {
                                "Saved password removed; open connections are unaffected.".into()
                            }
                            Err(e) => format!("Could not remove saved password: {e}"),
                        };
                    });
                }
                _ => return Err("Unknown SSH action.".into()),
            }
            Ok(json!({}))
        })();
        QString::from(
            match result {
                Ok(value) => json!({"ok":true,"value":value}),
                Err(error) => json!({"ok":false,"error":error}),
            }
            .to_string()
            .as_str(),
        )
    }
}
