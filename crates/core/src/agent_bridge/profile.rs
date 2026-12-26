use super::private_file;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub version: u32,
    pub id: String,
    pub revision: u64,
    pub enabled: bool,
    pub input: bool,
}
pub(super) fn nonce() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate the agent profile identity.")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
impl Profile {
    pub fn read(directory: &Path) -> Result<Self, String> {
        let bytes = private_file::read(&directory.join("agent.profile"))?;
        let profile: Self = serde_json::from_slice(&bytes).map_err(|_| {
            "Invalid agent profile. Restore its private backup or explicitly reset it."
        })?;
        if profile.version != 1
            || profile.id.len() != 32
            || !profile.id.bytes().all(|b| b.is_ascii_hexdigit())
            || profile.revision == 0
        {
            return Err("Invalid agent profile identity/version.".into());
        }
        Ok(profile)
    }
    pub fn load(directory: &Path) -> Result<Self, String> {
        if !directory.is_absolute() || !directory.is_dir() {
            return Err("Agent settings need an absolute application directory.".into());
        }
        if directory.join("agent.profile").exists() {
            return Self::read(directory);
        }
        let known = directory.join("agent-profile.lock").exists();
        let _lease = private_file::lock_briefly(&directory.join("agent-profile.lock"))?;
        if directory.join("agent.profile").exists() {
            return Self::read(directory);
        }
        if known {
            return Err(
                "Agent profile is missing. Restore it or explicitly reset its identity.".into(),
            );
        }
        let profile = Self {
            version: 1,
            id: nonce()?,
            revision: 1,
            enabled: false,
            input: false,
        };
        private_file::replace(
            &directory.join("agent.profile"),
            &serde_json::to_vec(&profile).unwrap(),
        )?;
        Ok(profile)
    }
    pub fn update(
        directory: &Path,
        enabled: bool,
        input: bool,
        reset: bool,
    ) -> Result<Self, String> {
        if !reset {
            Self::load(directory)?;
        }
        let _lease = private_file::lock_briefly(&directory.join("agent-profile.lock"))?;
        let mut profile = match Self::read(directory) {
            Ok(p) => p,
            Err(_) if reset => Self {
                version: 1,
                id: nonce()?,
                revision: 1,
                enabled,
                input,
            },
            Err(error) => return Err(error),
        };
        if profile.enabled == enabled && profile.input == input && !reset {
            return Ok(profile);
        }
        if reset {
            profile.id = nonce()?;
        }
        profile.enabled = enabled;
        profile.input = input;
        profile.revision = profile
            .revision
            .checked_add(1)
            .ok_or("Agent profile revision limit reached.")?;
        private_file::replace(
            &directory.join("agent.profile"),
            &serde_json::to_vec(&profile).unwrap(),
        )?;
        Ok(profile)
    }
}
