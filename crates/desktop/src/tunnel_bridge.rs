//! The tunnel manager: every saved tunnel of every SSH session in one place, each started and stopped
//! on its own. A tunnel signs in to its host in the background, with no terminal, asking any host key
//! or password question in the manager. Nothing starts until a person asks, or has set a tunnel to
//! start with its session or with LinXTerm and confirmed that.
use super::*;
use linxterm_core::{
    sftp::{ForwardSpec, SftpConnection},
    TunnelStart,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

/// Tries before a lost connection is left for a person to start again.
const MOST_RETRIES: u32 = 12;

fn retry_delay(attempts: u32) -> Duration {
    Duration::from_secs((5u64 << attempts.min(4)).min(60))
}

struct Retry {
    due: Instant,
    attempts: u32,
    names: Vec<String>,
}

pub(super) struct Host {
    connection: SftpConnection,
    /// Forwards for RDP tabs that go through this session as their SSH gateway, by name, which
    /// are not saved tunnels.
    gateway: BTreeMap<String, ForwardSpec>,
    /// Tunnels asked for before the connection was ready.
    wanted: Vec<String>,
    /// Running tunnels by name, and the connection's own number for each.
    running: BTreeMap<String, u64>,
    errors: BTreeMap<String, String>,
    retry: Option<Retry>,
}

impl Host {
    fn ended(&self) -> bool {
        matches!(
            self.connection.snapshot().phase.as_str(),
            "error" | "disconnected"
        )
    }
    /// Asks for a tunnel, on the next try at once when the connection is being made again.
    fn want(&mut self, name: String) {
        self.errors.remove(&name);
        let now = Instant::now();
        match &mut self.retry {
            Some(retry) if retry.due < now + Duration::from_secs(3600) => {
                retry.due = now;
                retry.names.push(name);
            }
            Some(retry) => {
                retry.names.push(name.clone());
                self.wanted.push(name);
            }
            None => self.wanted.push(name),
        }
    }
}

/// Ends a host's connection away from the window: dropping it waits for its worker, which may
/// still be looking up or reaching a host that does not answer.
fn end_in_background(host: Option<Host>) {
    if let Some(host) = host {
        host.connection.close_in_background();
    }
}

#[derive(Default)]
pub(super) struct TunnelHosts {
    hosts: BTreeMap<String, Host>,
    /// Tabs whose connect-time tunnels have been started on their current file connection.
    tabs_started: BTreeSet<String>,
}

fn saved(session: &Session, name: &str) -> Result<ForwardSpec, String> {
    session
        .tunnels
        .iter()
        .find(|t| t.name == name)
        .map(|t| t.forward.clone())
        .ok_or_else(|| "That tunnel is not saved in this session.".to_string())
}

impl qobject::SessionManager {
    fn tunnel_session(&self, id: &str) -> Result<Session, String> {
        self.rust()
            .store
            .sessions
            .iter()
            .find(|s| s.id == id && matches!(s.settings, Settings::Ssh { .. }))
            .cloned()
            .ok_or_else(|| "Choose a saved SSH session.".to_string())
    }

    /// Starts what was asked for once its connection is ready, and gives up on it if the connection
    /// could not be made.
    pub(super) fn pump_tunnels(mut self: Pin<&mut Self>) {
        let ids: Vec<String> = self.rust().tunnels.hosts.keys().cloned().collect();
        let mut events = Vec::new();
        for id in ids {
            let Ok(session) = self.tunnel_session(&id) else {
                end_in_background(self.as_mut().rust_mut().tunnels.hosts.remove(&id));
                continue;
            };
            // A lost connection is made again when its time comes, and its tunnels started on it.
            let again = self
                .rust()
                .tunnels
                .hosts
                .get(&id)
                .is_some_and(|host| {
                    host.retry.as_ref().is_some_and(|r| Instant::now() >= r.due) && host.ended()
                })
                .then(|| self.tunnel_connection(&session));
            let tunnels = &mut self.as_mut().rust_mut().tunnels;
            let Some(host) = tunnels.hosts.get_mut(&id) else {
                continue;
            };
            if let Some(again) = again {
                let retry = host.retry.as_mut().unwrap();
                match again {
                    Ok(connection) => {
                        host.connection = connection;
                        host.wanted = retry.names.clone();
                        retry.due = Instant::now() + Duration::from_secs(86400);
                    }
                    // Its VPN is on its way back too.
                    Err(_) if session.vpn.is_some() && retry.attempts < MOST_RETRIES => {
                        retry.due = Instant::now() + retry_delay(retry.attempts);
                        retry.attempts += 1;
                    }
                    Err(error) => {
                        let names = host.retry.take().unwrap().names;
                        for name in names {
                            host.errors.insert(name, error.clone());
                        }
                    }
                }
                continue;
            }
            let snapshot = host.connection.snapshot();
            match snapshot.phase.as_str() {
                "ready" | "busy" => {
                    if host.retry.take().is_some() {
                        events.push(
                            json!({"event":"tunnel_host","session":id,"state":"reconnected"}),
                        );
                    }
                    for name in std::mem::take(&mut host.wanted) {
                        let spec = match host.gateway.get(&name) {
                            Some(spec) => Ok(spec.clone()),
                            None => saved(&session, &name),
                        };
                        match spec.and_then(|spec| host.connection.add_forward(spec)) {
                            Ok(forward) => {
                                host.errors.remove(&name);
                                host.running.insert(name, forward);
                            }
                            Err(error) => {
                                host.errors.insert(name, error);
                            }
                        }
                    }
                }
                "error" | "disconnected" => {
                    let lost: Vec<String> = host
                        .running
                        .keys()
                        .chain(host.wanted.iter())
                        .chain(host.retry.iter().flat_map(|r| r.names.iter()))
                        .cloned()
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let gateways: BTreeSet<String> = host.gateway.keys().cloned().collect();
                    let again: Vec<String> = lost
                        .iter()
                        .filter(|name| {
                            gateways.contains(*name)
                                || session
                                    .tunnels
                                    .iter()
                                    .any(|t| &t.name == *name && t.reconnect)
                        })
                        .cloned()
                        .collect();
                    let attempts = host.retry.as_ref().map_or(0, |r| r.attempts);
                    let waiting = host
                        .retry
                        .as_ref()
                        .is_some_and(|r| r.due > Instant::now() + Duration::from_secs(3600));
                    if !again.is_empty()
                        && attempts < MOST_RETRIES
                        && (host.retry.is_none() || waiting)
                    {
                        for name in &again {
                            host.running.remove(name);
                        }
                        host.wanted.retain(|name| !again.contains(name));
                        for name in &again {
                            host.errors.remove(name);
                        }
                        events.push(json!({"event":"tunnel_host","session":id,"state":"reconnecting","attempt":attempts + 1}));
                        host.retry = Some(Retry {
                            due: Instant::now() + retry_delay(attempts),
                            attempts: attempts + 1,
                            names: again,
                        });
                    } else if !again.is_empty() && attempts >= MOST_RETRIES {
                        host.retry = None;
                        for name in again {
                            host.errors.insert(
                                name,
                                format!("Stopped after {MOST_RETRIES} tries: {}", snapshot.message),
                            );
                        }
                    }
                    // The rest ended with the connection, and are started again by a person.
                    let ended = std::mem::take(&mut host.running).into_keys();
                    for name in std::mem::take(&mut host.wanted).into_iter().chain(ended) {
                        host.errors.insert(name, snapshot.message.clone());
                    }
                }
                _ => {}
            }
        }
        for event in events {
            self.as_mut().rust_mut().live.note_workspace_event(event);
        }
    }

    /// Starts on an SSH tab's file connection the tunnels set to start with the session. Each is
    /// started once per connection, and a tab reconnecting gets a new connection and starts them again.
    pub(super) fn start_connect_tunnels(mut self: Pin<&mut Self>) {
        let tabs: Vec<(String, Vec<linxterm_core::SavedTunnel>)> = self
            .rust()
            .origins
            .iter()
            .filter(|(id, _)| self.rust().files.contains_key(*id))
            .filter_map(|(id, origin)| {
                let saved = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .find(|s| Some(&s.id) == origin.as_ref().map(|o| &o.id))?;
                let due: Vec<_> = saved
                    .tunnels
                    .iter()
                    .filter(|t| t.start == TunnelStart::Connect)
                    .cloned()
                    .collect();
                (!due.is_empty()).then(|| (id.clone(), due))
            })
            .collect();
        for (tab, due) in tabs {
            let Some(connection) = self.rust().files.get(&tab) else {
                continue;
            };
            let phase = connection.snapshot().phase;
            if !matches!(phase.as_str(), "ready" | "busy") {
                self.as_mut().rust_mut().tunnels.tabs_started.remove(&tab);
                continue;
            }
            if self.rust().tunnels.tabs_started.contains(&tab) {
                continue;
            }
            let mut problems = Vec::new();
            for tunnel in due {
                let Some(connection) = self.rust().files.get(&tab) else {
                    break;
                };
                if let Err(error) = connection.add_forward(tunnel.forward.clone()) {
                    problems.push(format!("{}: {error}", tunnel.name));
                }
            }
            self.as_mut().rust_mut().tunnels.tabs_started.insert(tab);
            if !problems.is_empty() {
                self.as_mut().set_notice(QString::from(&format!(
                    "A tunnel set to start with this session did not start. {}",
                    problems.join(" ")
                )));
            }
        }
        let open = self.rust().files.keys().cloned().collect::<BTreeSet<_>>();
        self.as_mut()
            .rust_mut()
            .tunnels
            .tabs_started
            .retain(|tab| open.contains(tab));
    }

    /// A connection for a host's tunnels, through its session's VPN when it has one.
    fn tunnel_connection(&self, session: &Session) -> Result<SftpConnection, String> {
        SftpConnection::connect_with_credentials(
            self.vpn_route(session.clone())?.for_files(),
            None,
            None,
        )
    }

    /// Sees to a host's connection for a tunnel about to start: made when there is none, and made
    /// again when the one there has ended.
    fn tunnel_host(mut self: Pin<&mut Self>, id: &str, session: &Session) -> Result<(), String> {
        let hosts = &self.rust().tunnels.hosts;
        match hosts.get(id) {
            Some(host) if host.retry.is_some() || !host.ended() => return Ok(()),
            Some(_) => {}
            None if self.rust().files.len() + hosts.len() >= self.file_limit() => {
                return Err(
                    "Close a file connection or stop a host's tunnels first, or allow more in Settings, SSH.".into(),
                );
            }
            None => {}
        }
        let connection = self.tunnel_connection(session)?;
        let hosts = &mut self.as_mut().rust_mut().tunnels.hosts;
        if let Some(host) = hosts.get_mut(id) {
            host.connection = connection;
            return Ok(());
        }
        hosts.insert(
            id.to_string(),
            Host {
                connection,
                gateway: BTreeMap::new(),
                wanted: Vec::new(),
                running: BTreeMap::new(),
                errors: BTreeMap::new(),
                retry: None,
            },
        );
        Ok(())
    }

    fn start_tunnel(mut self: Pin<&mut Self>, id: &str, name: &str) -> Result<(), String> {
        let session = self.tunnel_session(id)?;
        saved(&session, name)?;
        if let Some(host) = self.rust().tunnels.hosts.get(id) {
            if host.running.contains_key(name)
                || host.wanted.iter().any(|n| n == name)
                || host
                    .retry
                    .as_ref()
                    .is_some_and(|r| r.names.iter().any(|n| n == name))
            {
                return Err("That tunnel is already started.".into());
            }
        }
        self.as_mut().tunnel_host(id, &session)?;
        if let Some(host) = self.as_mut().rust_mut().tunnels.hosts.get_mut(id) {
            host.want(name.to_string());
        }
        self.as_mut().rust_mut().live.note_workspace_event(
            json!({"event":"tunnel","session":id,"name":name,"state":"starting"}),
        );
        self.as_mut().pump_tunnels();
        Ok(())
    }

    /// Starts an RDP tab's way through a saved SSH session: a forward on that
    /// session's connection, made once it has signed in, asking any question in the tunnel
    /// manager. FreeRDP takes a SOCKS5 port and keeps the computer's own name; Windows' RDP control
    /// takes a port forwarded to the computer.
    pub(super) fn rdp_gateway_start(
        mut self: Pin<&mut Self>,
        tab: &str,
        gateway: &str,
        rdp: &Session,
    ) -> Result<(), String> {
        let session = self
            .tunnel_session(gateway)
            .map_err(|_| "The SSH gateway must be one of the saved SSH sessions.".to_string())?;
        let spec = if cfg!(windows) {
            ForwardSpec::Local {
                bind: "127.0.0.1".into(),
                port: 0,
                target_host: rdp.host.clone(),
                target_port: rdp.port,
                allow_external: false,
            }
        } else {
            ForwardSpec::Dynamic {
                bind: "127.0.0.1".into(),
                port: 0,
                allow_external: false,
            }
        };
        self.as_mut().tunnel_host(gateway, &session)?;
        let name = format!("RDP: {} ({tab})", rdp.name);
        if let Some(host) = self.as_mut().rust_mut().tunnels.hosts.get_mut(gateway) {
            host.gateway.insert(name.clone(), spec);
            host.want(name);
        }
        self.as_mut()
            .rust_mut()
            .rdp_gateways
            .insert(tab.to_string(), gateway.to_string());
        self.as_mut().pump_tunnels();
        Ok(())
    }

    fn rdp_gateway_name(&self, tab: &str) -> Option<(String, String)> {
        let gateway = self.rust().rdp_gateways.get(tab)?.clone();
        let host = self.rust().tunnels.hosts.get(&gateway)?;
        let suffix = format!(" ({tab})");
        let name = host.gateway.keys().find(|n| n.ends_with(&suffix))?.clone();
        Some((gateway, name))
    }

    /// The port an RDP tab's gateway listens on, once it is ready: None for a tab with no gateway,
    /// or why it is not ready and whether a question waits in the tunnel manager.
    pub(super) fn rdp_gateway_route(
        mut self: Pin<&mut Self>,
        tab: &str,
    ) -> Result<Option<u16>, (String, bool)> {
        if !self.rust().rdp_gateways.contains_key(tab) {
            return Ok(None);
        }
        self.as_mut().pump_tunnels();
        let Some((gateway, name)) = self.rdp_gateway_name(tab) else {
            return Err((
                "The SSH gateway's connection ended. Close the tab and open the session again."
                    .into(),
                false,
            ));
        };
        let gateway_name = self
            .rust()
            .store
            .sessions
            .iter()
            .find(|s| s.id == gateway)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let host = &self.rust().tunnels.hosts[&gateway];
        let snapshot = host.connection.snapshot();
        if let Some(forward) = host
            .running
            .get(&name)
            .and_then(|id| snapshot.forwards.iter().find(|f| f.id == *id))
        {
            return match forward.state.as_str() {
                "active" => Ok(Some(forward.port)),
                "failed" => Err((
                    format!(
                        "The SSH gateway {gateway_name} could not carry the connection: {}",
                        forward.error
                    ),
                    false,
                )),
                _ => Err((
                    format!("Waiting for the SSH gateway {gateway_name}…"),
                    false,
                )),
            };
        }
        if let Some(error) = host.errors.get(&name) {
            return Err((
                format!("The SSH gateway {gateway_name} did not connect: {error}"),
                false,
            ));
        }
        if snapshot.challenge.is_some() {
            return Err((
                format!("The SSH gateway {gateway_name} asks a question: answer it in Tunnels."),
                true,
            ));
        }
        if matches!(snapshot.phase.as_str(), "error" | "disconnected") {
            let again = if host.retry.is_some() {
                " LinXTerm tries again shortly."
            } else {
                ""
            };
            return Err((
                format!(
                    "The SSH gateway {gateway_name} did not connect: {}{again}",
                    snapshot.message
                ),
                false,
            ));
        }
        Err((
            format!("Signing in to the SSH gateway {gateway_name}…"),
            false,
        ))
    }

    /// Ends an RDP tab's way through its gateway, and the gateway's connection when nothing else
    /// uses it.
    pub(super) fn rdp_gateway_stop(mut self: Pin<&mut Self>, tab: &str) {
        let Some((gateway, name)) = self.rdp_gateway_name(tab) else {
            self.as_mut().rust_mut().rdp_gateways.remove(tab);
            return;
        };
        self.as_mut().rust_mut().rdp_gateways.remove(tab);
        let tunnels = &mut self.as_mut().rust_mut().tunnels;
        let Some(host) = tunnels.hosts.get_mut(&gateway) else {
            return;
        };
        host.gateway.remove(&name);
        host.wanted.retain(|n| n != &name);
        host.errors.remove(&name);
        if let Some(retry) = &mut host.retry {
            retry.names.retain(|n| n != &name);
            if retry.names.is_empty() {
                host.retry = None;
            }
        }
        if let Some(forward) = host.running.remove(&name) {
            let _ = host.connection.remove_forward(forward);
        }
        if host.running.is_empty() && host.wanted.is_empty() && host.retry.is_none() {
            end_in_background(tunnels.hosts.remove(&gateway));
        }
    }

    pub(super) fn tunnels(
        mut self: Pin<&mut Self>,
        action: &str,
        a: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| a[key].as_str().unwrap_or("").to_string();
        match action {
            "tunnels_list" => {
                self.as_mut().pump_tunnels();
                let mut sessions = Vec::new();
                for session in self.rust().store.sessions.iter().filter(|s| {
                    matches!(s.settings, Settings::Ssh { .. })
                        && (!s.tunnels.is_empty() || self.rust().tunnels.hosts.contains_key(&s.id))
                }) {
                    let host = self.rust().tunnels.hosts.get(&session.id);
                    let snapshot = host.map(|h| h.connection.snapshot());
                    let mut tunnels: Vec<Value> = session
                        .tunnels
                        .iter()
                        .map(|tunnel| {
                            let forward = host
                                .and_then(|h| h.running.get(&tunnel.name))
                                .and_then(|id| snapshot.as_ref()?.forwards.iter().find(|f| f.id == *id));
                            let waiting = host.is_some_and(|h| h.wanted.contains(&tunnel.name));
                            let error = host.and_then(|h| h.errors.get(&tunnel.name)).cloned().unwrap_or_default();
                            let reconnecting = host.is_some_and(|h| h.retry.as_ref().is_some_and(|r| r.names.contains(&tunnel.name)));
                            let state = match (forward, waiting) {
                                (Some(f), _) => f.state.clone(),
                                (None, _) if reconnecting => "reconnecting".to_string(),
                                (None, true) => "waiting".to_string(),
                                (None, false) if !error.is_empty() => "failed".to_string(),
                                _ => "stopped".to_string(),
                            };
                            json!({
                                "name":tunnel.name,
                                "start":tunnel.start,
                                "reconnect":tunnel.reconnect,
                                "forward":tunnel.forward,
                                "external":tunnel.forward.external(),
                                "state":state,
                                "error":forward.map(|f| f.error.clone()).filter(|e| !e.is_empty()).unwrap_or(error),
                                "port":forward.map(|f| f.port),
                                "connections":forward.map_or(0, |f| f.connections),
                                "active_connections":forward.map_or(0, |f| f.active_connections),
                                "bytes_sent":forward.map_or(0, |f| f.bytes_sent),
                                "bytes_received":forward.map_or(0, |f| f.bytes_received),
                            })
                        })
                        .collect();
                    // RDP tabs that go through this host, which only their tab starts and stops.
                    for (name, spec) in host.map(|h| &h.gateway).into_iter().flatten() {
                        let forward = host.and_then(|h| h.running.get(name)).and_then(|id| {
                            snapshot.as_ref()?.forwards.iter().find(|f| f.id == *id)
                        });
                        let error = host
                            .and_then(|h| h.errors.get(name))
                            .cloned()
                            .unwrap_or_default();
                        tunnels.push(json!({
                            "name":name,
                            "gateway":true,
                            "forward":spec,
                            "external":false,
                            "state":forward.map_or(if error.is_empty() {"waiting".to_string()} else {"failed".to_string()}, |f| f.state.clone()),
                            "error":forward.map(|f| f.error.clone()).filter(|e| !e.is_empty()).unwrap_or(error),
                            "port":forward.map(|f| f.port),
                            "connections":forward.map_or(0, |f| f.connections),
                            "active_connections":forward.map_or(0, |f| f.active_connections),
                            "bytes_sent":forward.map_or(0, |f| f.bytes_sent),
                            "bytes_received":forward.map_or(0, |f| f.bytes_received),
                        }));
                    }
                    sessions.push(json!({
                        "id":session.id,
                        "name":session.name,
                        "host":session.host,
                        "connected":host.is_some(),
                        "phase":snapshot.as_ref().map_or("disconnected".to_string(), |s| s.phase.clone()),
                        "message":snapshot.as_ref().map(|s| s.message.clone()).unwrap_or_default(),
                        "challenge":snapshot.as_ref().and_then(|s| serde_json::to_value(&s.challenge).ok()),
                        "tunnels":tunnels,
                    }));
                }
                // Every SSH session can be given a tunnel here, including those with none yet.
                let choices: Vec<Value> = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .filter(|s| matches!(s.settings, Settings::Ssh { .. }))
                    .map(|s| json!({"id":s.id,"name":s.name,"host":s.host}))
                    .collect();
                Ok(json!({"sessions":sessions,"ssh_sessions":choices}))
            }
            "tunnels_start" => {
                let id = text("session");
                let name = text("name");
                let session = self.tunnel_session(&id)?;
                let spec = saved(&session, &name)?;
                // A tunnel other machines can use is started only once that has been agreed to.
                if spec.external() && !a["confirmed"].as_bool().unwrap_or(false) {
                    return Ok(json!({"confirm":true}));
                }
                self.as_mut().start_tunnel(&id, &name)?;
                Ok(json!({"started":true}))
            }
            "tunnels_autostart" => {
                let due: Vec<(String, String)> = self
                    .rust()
                    .store
                    .sessions
                    .iter()
                    .filter(|s| matches!(s.settings, Settings::Ssh { .. }))
                    .flat_map(|s| {
                        s.tunnels
                            .iter()
                            .filter(|t| t.start == TunnelStart::Launch)
                            .map(|t| (s.id.clone(), t.name.clone()))
                    })
                    .collect();
                let mut errors = Vec::new();
                for (id, name) in &due {
                    if let Err(error) = self.as_mut().start_tunnel(id, name) {
                        errors.push(format!("{name}: {error}"));
                    }
                }
                if !errors.is_empty() {
                    self.as_mut().set_notice(QString::from(&format!(
                        "A tunnel set to start with LinXTerm did not start. {}",
                        errors.join(" ")
                    )));
                }
                Ok(json!({"started":due.len() - errors.len(),"errors":errors}))
            }
            "tunnels_stop" => {
                let id = text("session");
                let name = text("name");
                let tunnels = &mut self.as_mut().rust_mut().tunnels;
                let host = tunnels
                    .hosts
                    .get_mut(&id)
                    .ok_or("That host has no tunnels running.")?;
                host.wanted.retain(|n| n != &name);
                host.errors.remove(&name);
                if let Some(retry) = &mut host.retry {
                    retry.names.retain(|n| n != &name);
                    if retry.names.is_empty() {
                        host.retry = None;
                    }
                }
                if let Some(forward) = host.running.remove(&name) {
                    // One whose connection has ended has nothing left to stop.
                    let stopped = host.connection.remove_forward(forward);
                    if !host.ended() {
                        stopped?;
                    }
                }
                // With nothing left to carry, the connection ends.
                if host.running.is_empty() && host.wanted.is_empty() && host.retry.is_none() {
                    end_in_background(tunnels.hosts.remove(&id));
                }
                self.as_mut().rust_mut().live.note_workspace_event(
                    json!({"event":"tunnel","session":id,"name":name,"state":"stopped"}),
                );
                Ok(json!({"stopped":true}))
            }
            "tunnels_respond" => {
                let id = text("session");
                let host = self
                    .rust()
                    .tunnels
                    .hosts
                    .get(&id)
                    .ok_or("That host is not connecting.")?;
                host.connection.respond(
                    a["request_id"]
                        .as_u64()
                        .ok_or("Choose the question being answered.")?,
                    text("response"),
                )?;
                Ok(json!({"answered":true}))
            }
            "tunnels_disconnect" => {
                let host = self
                    .as_mut()
                    .rust_mut()
                    .tunnels
                    .hosts
                    .remove(&text("session"));
                end_in_background(host);
                Ok(json!({"disconnected":true}))
            }
            "tunnels_save" | "tunnels_remove" => {
                let id = text("session");
                let name = text("name");
                // A running tunnel keeps what it was started with, so it is stopped before it changes.
                let busy = |n: &str| {
                    self.rust().tunnels.hosts.get(&id).is_some_and(|h| {
                        h.running.contains_key(n)
                            || h.wanted.iter().any(|w| w == n)
                            || h.retry
                                .as_ref()
                                .is_some_and(|r| r.names.iter().any(|w| w == n))
                    })
                };
                let original = if action == "tunnels_save" {
                    text("original")
                } else {
                    name.clone()
                };
                if !original.is_empty() && busy(&original) {
                    return Err("Stop this tunnel before changing it.".into());
                }
                self.tunnel_session(&id)?;
                let mut candidate = self.rust().store.clone();
                let session = candidate
                    .sessions
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("Choose a saved SSH session.")?;
                if action == "tunnels_remove" {
                    let before = session.tunnels.len();
                    session.tunnels.retain(|t| t.name != name);
                    if session.tunnels.len() == before {
                        return Err("That tunnel is not saved in this session.".into());
                    }
                } else {
                    let forward: ForwardSpec = serde_json::from_value(a["forward"].clone())
                        .map_err(|e| format!("Check the tunnel settings: {e}"))?;
                    let start: TunnelStart = match a.get("start") {
                        Some(value) => serde_json::from_value(value.clone())
                            .map_err(|_| "Choose when this tunnel starts.")?,
                        None => TunnelStart::Manual,
                    };
                    // Connecting by itself at every start is agreed to here, not inherited.
                    let already = session
                        .tunnels
                        .iter()
                        .any(|t| t.name == original && t.start == TunnelStart::Launch);
                    if start == TunnelStart::Launch
                        && !already
                        && a["confirm_launch"] != json!(true)
                    {
                        return Err(
                            "Confirm that this tunnel may connect each time LinXTerm starts."
                                .into(),
                        );
                    }
                    let tunnel = linxterm_core::SavedTunnel {
                        name: name.trim().to_string(),
                        forward,
                        start,
                        reconnect: a["reconnect"].as_bool().unwrap_or(false),
                    };
                    if original.is_empty() {
                        session.tunnels.push(tunnel);
                    } else {
                        let place = session
                            .tunnels
                            .iter()
                            .position(|t| t.name == original)
                            .ok_or("That tunnel is not saved in this session.")?;
                        session.tunnels[place] = tunnel;
                    }
                }
                session.validate()?;
                if !self.as_mut().persist(candidate) {
                    return Err(self.rust().notice.to_string());
                }
                if let Some(host) = self.as_mut().rust_mut().tunnels.hosts.get_mut(&id) {
                    host.errors.remove(&original);
                }
                Ok(json!({"saved":true}))
            }
            _ => Err("Unknown tunnel action.".into()),
        }
    }
}
