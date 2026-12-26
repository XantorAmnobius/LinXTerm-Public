//! Approval-gated changes to the retries of a connection already owned by the window.
use super::*;
use linxterm_core::{
    agent_bridge::Profile,
    approvals::{self, Decision, Gate, Verdict},
    reconnect::RetryAction,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    tab_id: String,
    connection_generation: String,
    action: RetryAction,
}

pub(super) struct HeldRetry {
    request: Request,
    profile: Profile,
    expires: Instant,
}

impl qobject::SessionManager {
    pub(super) fn prune_agent_retries(mut self: Pin<&mut Self>) {
        let mut owner = self.as_mut().rust_mut();
        let owner = &mut *owner;
        owner.agent_state.retries.retain(|id, held| {
            owner.agent_state.profile.as_ref() == Some(&held.profile)
                && Instant::now() < held.expires
                && matches!(
                    owner.live.approvals.status(*id),
                    Some("waiting" | "approved")
                )
        });
    }

    fn retry_profile(&self) -> Result<Profile, String> {
        self.rust()
            .agent_state
            .profile
            .as_ref()
            .filter(|p| p.enabled && p.input && self.rust().live.desktop_permission() == Some(true))
            .cloned()
            .ok_or_else(|| "Retry control needs global agent input access in the window.".into())
    }

    fn retry_target(
        mut self: Pin<&mut Self>,
        request: &Request,
    ) -> Result<(Session, &'static str), String> {
        let id = &request.tab_id;
        let session = self
            .rust()
            .origins
            .get(id)
            .and_then(|s| s.clone())
            .ok_or("Choose an open SSH or RDP tab.")?;
        if self.rust().recording_target.to_string() == *id
            || self.rust().playing_target.to_string() == *id
        {
            return Err("Stop the macro on this tab before changing retries.".into());
        }
        let (protocol, generation, connected) = match session.settings {
            Settings::Ssh { .. } => {
                let (_, _, terminal) =
                    self.rust().terminals.get(id).ok_or("The SSH tab closed.")?;
                let auth = self
                    .rust()
                    .ssh_auth
                    .get(id)
                    .ok_or("The SSH sign-in owner is unavailable.")?
                    .status();
                if request.action == RetryAction::Resume && auth.credential_rejected {
                    return Err("Sign in again through the window before resuming retries.".into());
                }
                (
                    "ssh",
                    terminal.connection_generation.clone(),
                    !terminal.ended && auth.authenticated,
                )
            }
            Settings::Rdp { .. } => {
                if request.action == RetryAction::Resume {
                    return Err("Reconnect RDP from the window to sign in again.".into());
                }
                let status = self.native_desktop("status", id, json!({}))?;
                let generation = self.as_mut().observe_desktop(id, &status)?;
                (
                    "rdp",
                    generation,
                    status["state"]
                        == if cfg!(windows) {
                            "logged_on"
                        } else {
                            "connected"
                        },
                )
            }
            _ => return Err("Retry control is available for SSH and RDP tabs.".into()),
        };
        if generation != request.connection_generation {
            return Err(
                "This connection changed. Read its current connection events first.".into(),
            );
        }
        let retry = self
            .rust()
            .reconnects
            .get(id)
            .ok_or("This connection has no retry state.")?;
        request
            .action
            .check(&retry.state, session.reconnect.enabled, connected)?;
        if request.action == RetryAction::Resume {
            let policy = self.rust().live.approvals.policy()?;
            let decision = approvals::decide_session(&policy, protocol, &session);
            if decision.verdict == Verdict::Block {
                return Err(format!("Refused: {}", decision.reason));
            }
        }
        Ok((session, protocol))
    }

    pub(super) fn agent_retry(
        mut self: Pin<&mut Self>,
        operation: &str,
        arguments: &Value,
    ) -> Result<Value, String> {
        let profile = self.retry_profile()?;
        let request = if operation == "retry_control_finish" {
            if arguments.as_object().is_none_or(|object| object.len() != 2) {
                return Err("Pass the approval ID and its connection generation.".into());
            }
            let id = arguments["approval_id"]
                .as_u64()
                .ok_or("Choose an approval request.")?;
            let generation = arguments["connection_generation"]
                .as_str()
                .ok_or("Choose a connection generation.")?;
            let mut owner = self.as_mut().rust_mut();
            if owner.live.approvals.status(id) != Some("approved") {
                return Err("This retry request has no current approval.".into());
            }
            let held = owner
                .agent_state
                .retries
                .get(&id)
                .ok_or("This retry request expired or was already used.")?;
            if held.request.connection_generation != generation {
                return Err("This approval is for a different connection instance.".into());
            }
            if held.profile != profile || Instant::now() >= held.expires {
                return Err("The retry request expired or the GUI grants changed.".into());
            }
            owner.agent_state.retries.remove(&id).unwrap().request
        } else {
            serde_json::from_value(arguments.clone()).map_err(|_| {
                "Choose stop or resume, a tab ID and its current connection generation."
            })?
        };
        let (session, protocol) = self.as_mut().retry_target(&request)?;
        if operation == "retry_control" {
            if self
                .rust()
                .agent_state
                .retries
                .values()
                .any(|held| held.request.tab_id == request.tab_id)
            {
                return Err(
                    "This tab already has a retry request awaiting an answer or completion.".into(),
                );
            }
            let action = format!("{} automatic {protocol} retry", request.action.command());
            let decision = Decision::requested(
                false,
                "Confirm the change to this tab's retry.".into(),
                false,
            );
            let mut owner = self.as_mut().rust_mut();
            match owner.live.approvals.request(
                &session.name,
                &session.host,
                &action,
                &decision,
                false,
            ) {
                Gate::Go => {}
                Gate::Refused(reason) => return Err(format!("Refused: {reason}")),
                Gate::Waiting { id, reason } => {
                    owner.agent_state.retries.insert(
                        id,
                        HeldRetry {
                            request,
                            profile,
                            expires: Instant::now() + Duration::from_secs(180),
                        },
                    );
                    return Ok(json!({"approval":"waiting","approval_id":id,"reason":reason}));
                }
            }
        }
        self.as_mut()
            .change_retry(&request.tab_id, request.action)?;
        Ok(json!({"tab_id":request.tab_id,"action":request.action.command(),"applied":true}))
    }
}
