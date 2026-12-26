//! The window's side of the agent guide: reading and saving `agent-guide.json`,
//! starting templates, importing and exporting it, and previewing what an agent receives, for
//! everything or one saved session. Only a person edits it here; no agent tool writes it.
use super::*;
use linxterm_core::agent_guide::{self, Guide, Place};
use serde_json::{json, Value};

impl qobject::SessionManager {
    fn guide_dir(&self) -> Result<std::path::PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "Application data is unavailable.".to_string())
    }

    /// The guide the page works on: its own fields, plus "Using LinXTerm" as a text, which
    /// becomes LinXTerm's own again when it matches.
    fn guide_from(payload: &Value) -> Result<Guide, String> {
        let mut value = payload.get("guide").cloned().ok_or("No guide was given.")?;
        let builtin = value
            .as_object_mut()
            .and_then(|o| o.remove("builtin_text"))
            .and_then(|v| v.as_str().map(String::from));
        if let Some(o) = value.as_object_mut() {
            o.remove("builtin");
        }
        let mut guide = Guide::from_json(&value.to_string())?;
        guide.builtin = None;
        if let Some(text) = builtin {
            let previous = payload
                .get("based_on")
                .and_then(Value::as_u64)
                .unwrap_or(agent_guide::BUILTIN_VERSION as u64) as u32;
            guide.set_builtin(&text);
            // A text kept from an older LinXTerm stays marked as such until the person chooses.
            if let Some(own) = guide.builtin.as_mut() {
                own.based_on = previous.clamp(1, agent_guide::BUILTIN_VERSION);
            }
        }
        guide.validate()?;
        Ok(guide)
    }

    fn guide_view(&self, guide: &Guide) -> Value {
        let mut value = serde_json::to_value(guide).unwrap_or_else(|_| json!({}));
        if let Some(o) = value.as_object_mut() {
            o.remove("builtin");
            o.insert("builtin_text".into(), json!(guide.builtin_text()));
        }
        let store = &self.rust().store;
        let mut folders: Vec<String> = store
            .sessions
            .iter()
            .filter(|s| !s.folder.is_empty())
            .map(|s| s.folder.clone())
            .collect();
        folders.sort();
        folders.dedup();
        let sessions: Vec<Value> = store
            .sessions
            .iter()
            .map(|s| json!({"id":s.id,"name":s.name,"folder":s.folder,"protocol":s.settings.protocol_name()}))
            .collect();
        json!({"guide":value,"builtin_default":agent_guide::BUILTIN,"builtin_custom":guide.builtin.is_some(),
            "builtin_update":guide.builtin_update(),"based_on":guide.builtin.as_ref().map_or(agent_guide::BUILTIN_VERSION,|b|b.based_on),
            "templates":agent_guide::TEMPLATES,"builtin_version":agent_guide::BUILTIN_VERSION,"kinds":agent_guide::KINDS,"version":guide.fingerprint(),
            "folders":folders,"sessions":sessions,
            "path":self.guide_dir().map(|d|Guide::path(&d).to_string_lossy().into_owned()).unwrap_or_default()})
    }

    pub(super) fn agent_guide_action(
        self: Pin<&mut Self>,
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
        let dir = self.guide_dir()?;
        match action {
            "agent_guide_get" => {
                let guide = Guide::load(&dir)?;
                Ok(self.guide_view(&guide))
            }
            "agent_guide_save" => {
                let guide = Self::guide_from(payload)?;
                guide.save(&dir)?;
                Ok(self.guide_view(&guide))
            }
            "agent_guide_template" => {
                let mut guide = Self::guide_from(payload)?;
                let added = guide.add_template(&text("name"))?;
                let mut view = self.guide_view(&guide);
                view["added"] = json!(added);
                Ok(view)
            }
            "agent_guide_preview" => {
                let guide = Self::guide_from(payload)?;
                let session = text("session");
                let place = (!session.is_empty())
                    .then(|| {
                        self.rust()
                            .store
                            .sessions
                            .iter()
                            .find(|s| s.id == session)
                            .map(|s| Place {
                                session: s.id.clone(),
                                folder: s.folder.clone(),
                                protocol: s.settings.protocol_name().to_ascii_lowercase(),
                            })
                    })
                    .flatten();
                if !session.is_empty() && place.is_none() {
                    return Err("There is no such saved session.".into());
                }
                Ok(
                    json!({"full":guide.full_text(place.as_ref()) + if guide.require_reading && place.is_none() {"\n## Access code\n[Each agent gets its own code here, to hand back with accept_guide.]\n"} else {""},"summary":guide.summary(),"rules":place.as_ref().map(|p|guide.rules_brief(p)),"version":guide.fingerprint()}),
                )
            }
            "agent_guide_import" => {
                let path = text("path");
                let bytes =
                    std::fs::read(&path).map_err(|e| format!("{path} could not be read: {e}"))?;
                if bytes.len() > 4 * 1024 * 1024 {
                    return Err("That file is larger than a guide can be.".into());
                }
                let guide = Guide::from_json(
                    std::str::from_utf8(&bytes)
                        .map_err(|_| "That file is not text.".to_string())?,
                )?;
                Ok(self.guide_view(&guide))
            }
            "agent_guide_export" => {
                let guide = Self::guide_from(payload)?;
                let path = std::path::PathBuf::from(text("path"));
                if !path.is_absolute() {
                    return Err("Choose where to save the guide.".into());
                }
                linxterm_core::workspace::write_text(&path, &guide.to_json()?)?;
                Ok(json!({"path":path.to_string_lossy()}))
            }
            _ => Err("This is not an agent guide action.".into()),
        }
    }
}
