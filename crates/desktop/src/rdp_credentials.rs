use super::*;
use serde_json::{json, Value};
impl qobject::SessionManager {
    pub(super) fn rdp_credential_options(
        &self,
        id: &str,
        user: &str,
    ) -> Result<(String, String), String> {
        let session = &self.rust().desktops.get(id).ok_or("RDP tab closed.")?.1;
        let Settings::Rdp {
            domain,
            save_credentials,
            ..
        } = &session.settings
        else {
            return Err("Choose an RDP connection.".into());
        };
        let policy = match save_credentials {
            Some(true) => "always",
            Some(false) => "never",
            None => self.rust().workspace.preferences.password_policy.as_str(),
        };
        let key =
            linxterm_core::credentials::rdp_password_key(&session.host, session.port, user, domain);
        Ok((key, policy.into()))
    }
    pub(super) fn rdp_credential_prepare(
        mut self: Pin<&mut Self>,
        id: &str,
        user: &str,
    ) -> Result<Value, String> {
        let (key, policy) = self.rdp_credential_options(id, user)?;
        self.as_mut()
            .rust_mut()
            .reconnects
            .entry(id.into())
            .or_default()
            .rdp_vault
            .prepare(key, &policy);
        self.as_mut().rdp_credential_snapshot(id)
    }
    pub(super) fn rdp_credential_snapshot(
        mut self: Pin<&mut Self>,
        id: &str,
    ) -> Result<Value, String> {
        let mut owner = self.as_mut().rust_mut();
        let runtime = owner.reconnects.entry(id.into()).or_default();
        runtime.rdp_vault.poll();
        Ok(
            json!({"ok":true,"phase":runtime.rdp_vault.phase,"policy":runtime.rdp_vault.policy,"available":runtime.rdp_vault.saved.is_some(),"message":runtime.rdp_vault.notice}),
        )
    }
}
