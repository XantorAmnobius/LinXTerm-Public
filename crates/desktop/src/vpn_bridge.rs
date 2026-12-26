//! The VPN window's actions: saved VPNs (no passwords), connecting and disconnecting, answering a
//! sign-in's question or passing on the pages of a web sign-in, trusting a certificate a person
//! checked, and forwarded ports; and sessions that go through a VPN, routed as they connect.
use super::*;
use linxterm_core::vpn::{self, Phase, Profile, Profiles};
use serde_json::{json, Value};
use zeroize::Zeroizing;

/// The vault's key for a VPN's password, or for a WireGuard VPN's keys.
fn vpn_secret_key(profile: &Profile, user: &str) -> String {
    if profile.kind == "wireguard" {
        format!("vpn-wireguard:{}", profile.id)
    } else {
        format!("vpn:{}:{}", profile.id, user.to_lowercase())
    }
}

impl qobject::SessionManager {
    fn vpn_secret(&self, key: &str) -> Option<Zeroizing<String>> {
        linxterm_core::credentials::saved_secret(key)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
    }
    fn keep_vpn_secret(self: Pin<&mut Self>, key: &str, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(v) => linxterm_core::credentials::save_secret(key, v),
            None => linxterm_core::credentials::forget(key),
        }
    }
    /// Passwords waiting for their VPN to connect are kept once it has, and dropped if it failed.
    pub(super) fn settle_vpn_passwords(mut self: Pin<&mut Self>) {
        let waiting: Vec<String> = self.rust().vpn_remember.keys().cloned().collect();
        for id in waiting {
            let phase = self.rust().vpns.get(&id).map(|c| c.status().phase);
            match phase {
                Some(Phase::Connected) => {
                    if let Some((key, secret)) = self.as_mut().rust_mut().vpn_remember.remove(&id) {
                        let _ = self.as_mut().keep_vpn_secret(&key, Some(&secret));
                    }
                }
                Some(Phase::Failed | Phase::Stopped) | None => {
                    self.as_mut().rust_mut().vpn_remember.remove(&id);
                }
                _ => {}
            }
        }
    }

    pub(super) fn vpn_path(&self) -> Result<std::path::PathBuf, String> {
        self.rust()
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(|folder| folder.join("vpn.json"))
            .ok_or_else(|| "LinXTerm has no data folder.".to_string())
    }

    fn vpn_view(&self, profiles: &Profiles) -> Value {
        let connections: serde_json::Map<String, Value> = self
            .rust()
            .vpns
            .iter()
            .map(|(id, connection)| {
                (
                    id.clone(),
                    serde_json::to_value(connection.status()).unwrap_or(Value::Null),
                )
            })
            .collect();
        // Whether each VPN has a password or key in the vault, never the secret itself.
        let remembered: serde_json::Map<String, Value> = profiles
            .profiles
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    json!(self.vpn_secret(&vpn_secret_key(p, &p.user)).is_some()),
                )
            })
            .collect();
        json!({
            "profiles": profiles.profiles,
            "connections": connections,
            "remembered": remembered,
            "kinds": [{"id":"globalprotect","name":"GlobalProtect"},{"id":"anyconnect","name":"Cisco AnyConnect"},
                {"id":"fortinet","name":"FortiGate SSL VPN"},{"id":"wireguard","name":"WireGuard"}],
        })
    }

    /// The VPN a session goes through, connected, with its name; or why the session cannot go.
    fn vpn_for(&self, session: &Session) -> Result<Option<(String, vpn::Status)>, String> {
        let Some(id) = session.vpn.clone() else {
            return Ok(None);
        };
        let profiles = Profiles::load(&self.vpn_path()?)?;
        let name = profiles.get(&id).map(|p| p.name.clone()).ok_or_else(|| {
            format!(
                "{} goes through a VPN that is no longer saved: choose another in its settings.",
                session.name
            )
        })?;
        let status = self
            .rust()
            .vpns
            .get(&id)
            .map(vpn::Vpn::status)
            .filter(|s| matches!(s.phase, Phase::Connected | Phase::Reconnecting))
            .ok_or_else(|| {
                format!(
                    "Connect the VPN {name} first: {} goes through it.",
                    session.name
                )
            })?;
        Ok(Some((id, status)))
    }

    /// The saved VPNs and their connections, for an agent: no password is ever held here.
    pub(super) fn vpn_for_agent(&self) -> Result<Value, String> {
        let profiles = Profiles::load(&self.vpn_path()?)?;
        let mut view = self.vpn_view(&profiles);
        view["untrusted"] = json!(true);
        view["next"] = json!("Connect, disconnect or forward with control_gui_vpn; a person types the password in the window.");
        Ok(view)
    }

    /// A saved VPN an agent names.
    pub(super) fn vpn_profile(&self, id: &str) -> Result<Profile, String> {
        Profiles::load(&self.vpn_path()?)?
            .get(id)
            .cloned()
            .ok_or_else(|| "Choose a saved VPN from list_gui_vpns.".to_string())
    }

    /// A tab's session as it is to connect now. One that went through a VPN when its tab opened names
    /// that VPN again, so that it takes the VPN's present port, or asks for the VPN to be connected.
    pub(super) fn with_its_vpn(&self, mut session: Session) -> Session {
        if session.vpn.is_none() {
            session.vpn = self
                .rust()
                .store
                .sessions
                .iter()
                .find(|s| s.id == session.id && s.host == session.host && s.port == session.port)
                .and_then(|s| s.vpn.clone());
        }
        session
    }

    /// A session as it connects: one set to go through a VPN goes through its SOCKS5 port.
    pub(super) fn vpn_route(&self, session: Session) -> Result<Session, String> {
        Ok(match self.vpn_for(&session)? {
            Some((_, status)) => session.through_vpn_socks(status.socks_port),
            None => session,
        })
    }

    /// For a client with no proxy setting: a port on this computer forwarded through the VPN to
    /// the session's computer.
    pub(super) fn vpn_forward_for(&self, session: &Session) -> Result<u16, String> {
        let (id, _) = self
            .vpn_for(session)?
            .ok_or("This session does not go through a VPN.")?;
        self.rust()
            .vpns
            .get(&id)
            .ok_or("The VPN is not connected.")?
            .forward(0, &session.host, session.port)
    }

    /// Closes the port forwarded for a tab, if it had one.
    pub(super) fn vpn_unforward_tab(mut self: Pin<&mut Self>, tab: &str) {
        if let Some((id, port)) = self.as_mut().rust_mut().vpn_forwards.remove(tab) {
            if let Some(connection) = self.rust().vpns.get(&id) {
                connection.unforward(port);
            }
        }
    }

    /// Stops every VPN when LinXTerm closes; their sign-outs finish on their own.
    pub(super) fn stop_all_vpns(mut self: Pin<&mut Self>) {
        let vpns = std::mem::take(&mut self.as_mut().rust_mut().vpns);
        for connection in vpns.values() {
            connection.stop();
        }
        if !vpns.is_empty() {
            std::thread::spawn(move || drop(vpns));
        }
    }

    /// The VPNs connected or connecting, for the status bar.
    pub(super) fn vpn_summary(&self) -> Vec<Value> {
        self.rust()
            .vpns
            .iter()
            .map(|(id, c)| {
                let s = c.status();
                json!({"id":id,"phase":s.phase,"socks_port":s.socks_port})
            })
            .filter(|v| !matches!(v["phase"].as_str(), Some("stopped") | Some("failed")))
            .collect()
    }

    pub(super) fn vpn_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| payload[key].as_str().unwrap_or("").to_string();
        if action == "vpn_summary" {
            return Ok(json!({"vpns": self.vpn_summary()}));
        }
        let path = self.vpn_path()?;
        let mut profiles = Profiles::load(&path)?;
        // Finished connections stay to show how they ended until connected again or removed.
        let id = text("id");
        let connected = |s: &Self, id: &str| s.rust().vpns.get(id).is_some_and(|c| !c.finished());
        match action {
            "vpn_list" => {}
            "vpn_save" => {
                let profile: Profile = serde_json::from_value(payload["profile"].clone())
                    .map_err(|e| format!("The VPN's settings: {e}"))?;
                if !profile.id.is_empty() && connected(&self, &profile.id) {
                    return Err("Disconnect the VPN before changing it.".into());
                }
                if let Some(old) = profiles.get(&profile.id) {
                    // A trusted certificate is changed only by trusting or forgetting it.
                    if old.accepted_certificate != profile.accepted_certificate
                        && !profile.accepted_certificate.is_empty()
                    {
                        return Err("Trust a certificate from the VPN's refusal, after checking its fingerprint.".into());
                    }
                } else if !profile.accepted_certificate.is_empty() {
                    return Err("Trust a certificate from the VPN's refusal, after checking its fingerprint.".into());
                }
                let saved = profiles.put(profile)?;
                profiles.save(&path)?;
                let mut view = self.vpn_view(&profiles);
                view["saved"] = json!(saved);
                return Ok(view);
            }
            "vpn_remove" => {
                if connected(&self, &id) {
                    return Err("Disconnect the VPN before removing it.".into());
                }
                let removed = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                profiles.remove(&id);
                profiles.save(&path)?;
                self.as_mut().rust_mut().vpns.remove(&id);
                self.as_mut().rust_mut().vpn_remember.remove(&id);
                // Its password goes with it: a VPN added later under the same name has the same
                // id, and must not sign in at another server with this one's password.
                let key = vpn_secret_key(&removed, &removed.user);
                if self.vpn_secret(&key).is_some() {
                    self.as_mut().keep_vpn_secret(&key, None).map_err(|e| {
                        format!("The VPN was removed, but its saved password was not: {e}")
                    })?;
                }
            }
            "vpn_connect" => {
                let profile = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                if connected(&self, &id) {
                    return Err("That VPN is connected already.".into());
                }
                let user = if text("user").trim().is_empty() {
                    profile.user.clone()
                } else {
                    text("user")
                };
                let key = vpn_secret_key(&profile, &user);
                let typed = Zeroizing::new(text("password"));
                // A WireGuard VPN signs in with its keys, from the vault; the others with what was
                // typed, or the password the vault keeps.
                let password = if profile.kind == "wireguard" {
                    self.vpn_secret(&key).ok_or("This WireGuard VPN has no key on this computer yet: import its configuration, or make a new key.")?
                } else if typed.is_empty() {
                    self.vpn_secret(&key).unwrap_or_default()
                } else {
                    typed.clone()
                };
                let connection = vpn::connect(&profile, &user, password)?;
                self.as_mut().rust_mut().vpns.insert(id.clone(), connection);
                if payload["remember"] == true && !typed.is_empty() && profile.kind != "wireguard" {
                    self.as_mut()
                        .rust_mut()
                        .vpn_remember
                        .insert(id.clone(), (key, typed));
                }
            }
            "vpn_answer" => {
                let connection = self
                    .rust()
                    .vpns
                    .get(&id)
                    .ok_or("That VPN is not connecting.")?;
                connection.answer(Zeroizing::new(text("answer")))?;
            }
            // A page the web sign-in reached: the core believes it only from the portal's or
            // gateway's own address.
            "vpn_answer_page" => {
                self.rust()
                    .vpns
                    .get(&id)
                    .ok_or("That VPN is not connecting.")?
                    .answer_page(&text("url"), &text("html"))?;
            }
            "vpn_disconnect" => {
                self.rust()
                    .vpns
                    .get(&id)
                    .ok_or("That VPN is not connected.")?
                    .stop();
            }
            // Only the certificate the VPN just showed and was refused for, so a person checks
            // the fingerprint they were shown.
            "vpn_trust" => {
                let shown = self
                    .rust()
                    .vpns
                    .get(&id)
                    .map(|c| c.status().untrusted_certificate)
                    .unwrap_or_default();
                let fingerprint = text("fingerprint");
                if shown.is_empty() || shown != fingerprint {
                    return Err("Trust only the certificate the VPN was refused for, after checking its fingerprint.".into());
                }
                let mut profile = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                profile.accepted_certificate = fingerprint;
                profiles.put(profile)?;
                profiles.save(&path)?;
                self.as_mut().rust_mut().vpns.remove(&id);
            }
            "vpn_forget_password" => {
                let profile = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                self.as_mut()
                    .keep_vpn_secret(&vpn_secret_key(&profile, &profile.user), None)?;
            }
            // A WireGuard configuration file: the VPN saved from it, its keys in the vault.
            "vpn_import_wireguard" => {
                let text_of = if text("path").trim().is_empty() {
                    text("text")
                } else {
                    linxterm_core::workspace::read_text(
                        std::path::Path::new(text("path").trim()),
                        65536,
                    )?
                };
                let imported = vpn::wireguard::read_conf(&text_of)?;
                let name = if text("name").trim().is_empty() {
                    "WireGuard".to_string()
                } else {
                    text("name").trim().to_string()
                };
                let profile = Profile {
                    id: String::new(),
                    name,
                    kind: "wireguard".into(),
                    address: imported.endpoint.clone(),
                    wireguard: Some(imported.peer.clone()),
                    ..Profile::default()
                };
                let saved = profiles.put(profile)?;
                let stored = profiles
                    .get(&saved)
                    .cloned()
                    .ok_or("The VPN was not kept.")?;
                self.as_mut()
                    .keep_vpn_secret(&vpn_secret_key(&stored, ""), Some(&imported.secret))?;
                profiles.save(&path)?;
                let mut view = self.vpn_view(&profiles);
                view["saved"] = json!(saved);
                return Ok(view);
            }
            // This computer's WireGuard key: shown as its public half, or made anew.
            "vpn_wireguard_key" => {
                let profile = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                if profile.kind != "wireguard" {
                    return Err("Only a WireGuard VPN has keys.".into());
                }
                let key = vpn_secret_key(&profile, "");
                if payload["new"] == true {
                    if connected(&self, &id) {
                        return Err("Disconnect the VPN before changing its key.".into());
                    }
                    let fresh = vpn::wireguard::new_private_key()?;
                    self.as_mut().keep_vpn_secret(&key, Some(&fresh))?;
                }
                let secret = self
                    .vpn_secret(&key)
                    .ok_or("This WireGuard VPN has no key on this computer yet.")?;
                let mut view = self.vpn_view(&profiles);
                view["public_key"] = json!(vpn::wireguard::public_key_of(&secret)?);
                return Ok(view);
            }
            "vpn_forget_certificate" => {
                if connected(&self, &id) {
                    return Err("Disconnect the VPN before forgetting its certificate.".into());
                }
                let mut profile = profiles.get(&id).cloned().ok_or("There is no such VPN.")?;
                profile.accepted_certificate.clear();
                profiles.put(profile)?;
                profiles.save(&path)?;
            }
            "vpn_forward" => {
                let port = payload["port"].as_u64().unwrap_or(0);
                let to = payload["target_port"].as_u64().unwrap_or(0);
                if port > 65535 || to == 0 || to > 65535 {
                    return Err("Enter ports from 1 to 65535 (0 for any free local port).".into());
                }
                let connection = self
                    .rust()
                    .vpns
                    .get(&id)
                    .ok_or("That VPN is not connected.")?;
                let opened = connection.forward(port as u16, &text("target"), to as u16)?;
                let mut view = self.vpn_view(&profiles);
                view["forwarded"] = json!(opened);
                return Ok(view);
            }
            "vpn_unforward" => {
                let port = payload["port"].as_u64().unwrap_or(0) as u16;
                let connection = self
                    .rust()
                    .vpns
                    .get(&id)
                    .ok_or("That VPN is not connected.")?;
                if !connection.unforward(port) {
                    return Err("That port is not forwarded.".into());
                }
            }
            _ => return Err(format!("Unknown VPN action {action}.")),
        }
        Ok(self.vpn_view(&profiles))
    }
}
