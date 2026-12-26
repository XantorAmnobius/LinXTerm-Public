//! A Database session reached through a saved SSH session: the tab signs in to the SSH server
//! itself, asking its host key and password questions in the tab, and forwards a port on this
//! computer's loopback address to the database server, as the SSH server reaches it. The forward
//! lives as long as the tab's connection.
use super::{Result, Shared};
use crate::sftp::{ForwardSpec, SftpConnection};
use crate::Session;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub(crate) struct Tunnel {
    connection: Option<SftpConnection>,
    pub port: u16,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.close_in_background();
        }
    }
}

fn free_port() -> Result<u16> {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| format!("No port is free on this computer for the tunnel: {e}"))
}

pub(crate) async fn open(
    shared: &Shared,
    ssh: Session,
    known_hosts: Option<PathBuf>,
    target_host: &str,
    target_port: u16,
) -> Result<Tunnel> {
    let name = ssh.name.clone();
    shared.update(|s| {
        s.phase = "connecting".into();
        s.message = format!("Signing in to {name} for the tunnel…");
    });
    let connection = SftpConnection::connect_with_credentials(ssh.for_files(), known_hosts, None)?;
    let mut tunnel = Tunnel {
        connection: Some(connection),
        port: 0,
    };
    let started = Instant::now();
    let mut answered = 0u64;
    loop {
        if shared.cancelled() {
            return Err("Disconnected.".into());
        }
        let connection = tunnel.connection.as_ref().unwrap();
        let snapshot = connection.snapshot();
        if let Some(challenge) = snapshot.challenge.clone().filter(|c| c.id != answered) {
            // The SSH server's questions are asked in the tab, as the file panel asks them.
            let prompt = if challenge.kind == "host_key" {
                format!(
                    "The SSH server {} for the tunnel shows this host key: {}. {}",
                    challenge.host, challenge.fingerprint, challenge.prompt
                )
            } else {
                format!("{} (for the tunnel through {name})", challenge.prompt)
            };
            let kind = if challenge.kind == "host_key" {
                "host_key"
            } else {
                "password"
            };
            let answer: Zeroizing<String> = shared.ask(kind, &prompt).await?;
            answered = challenge.id;
            connection.respond(challenge.id, answer.to_string())?;
            shared.update(|s| {
                s.message = format!("Signing in to {name} for the tunnel…");
            });
            continue;
        }
        match snapshot.phase.as_str() {
            "ready" | "busy" => break,
            "error" | "disconnected" => {
                return Err(format!(
                    "The tunnel through {name} could not be made: {}",
                    snapshot.message
                ))
            }
            _ => {}
        }
        if started.elapsed() > Duration::from_secs(300) {
            return Err(format!(
                "Signing in to {name} for the tunnel took too long."
            ));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let port = free_port()?;
    let connection = tunnel.connection.as_ref().unwrap();
    let id = connection.add_forward(ForwardSpec::Local {
        bind: "127.0.0.1".into(),
        port,
        target_host: target_host.into(),
        target_port,
        allow_external: false,
    })?;
    let started = Instant::now();
    loop {
        let snapshot = connection.snapshot();
        match snapshot.forwards.iter().find(|f| f.id == id) {
            Some(f) if f.state == "active" => break,
            Some(f) if f.state == "failed" || f.state == "stopped" => {
                return Err(format!(
                    "The tunnel through {name} could not listen: {}",
                    f.error
                ))
            }
            _ => {}
        }
        if started.elapsed() > Duration::from_secs(20) {
            return Err(format!("The tunnel through {name} did not start."));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tunnel.port = port;
    Ok(tunnel)
}
