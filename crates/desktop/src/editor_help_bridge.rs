//! AI help in the editor, for the window: the person's choice of a model, its key in the
//! system vault, and what is asked of it, each apart from the window so that typing never waits.
use super::*;
use linxterm_core::editor_help::{self, Config, Kind, Place};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

#[derive(Default)]
pub struct EditorHelpState {
    asked: BTreeMap<u64, Receiver<Result<Value, String>>>,
    next: u64,
}

/// The vault's name for a service's key.
fn vault_name(config: &Config) -> String {
    config.key_name()
}

impl qobject::SessionManager {
    fn editor_help_folder(&self) -> Result<PathBuf, String> {
        let folder = self.rust().path.as_ref().and_then(|p| p.parent());
        folder
            .map(|f| f.to_path_buf())
            .ok_or_else(|| "Application data is unavailable.".into())
    }

    /// The key typed just now, or the one kept for this service.
    fn editor_help_key(
        config: &Config,
        typed: &str,
    ) -> Result<Option<zeroize::Zeroizing<String>>, String> {
        let typed = typed.trim();
        if !typed.is_empty() {
            return Ok(Some(zeroize::Zeroizing::new(typed.to_string())));
        }
        if !config.key {
            return Ok(None);
        }
        linxterm_core::credentials::saved_secret(&vault_name(config))
    }

    pub(super) fn editor_help_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let folder = self.editor_help_folder()?;
        let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
        let given = || -> Result<Config, String> {
            serde_json::from_value(payload["config"].clone())
                .map_err(|e| format!("Check the choice of a model: {e}"))
        };
        match action {
            // What the settings show: the services, the choice, and which services have a key.
            "editor_help" => {
                let (config, problem) = Config::load(&folder);
                let keys = config.kept.clone();
                Ok(
                    json!({"services":editor_help::SERVICES,"config":config,"keys":keys,"problem":problem}),
                )
            }
            // What the editor needs while a file is open, without looking in the vault.
            "editor_help_state" => {
                let (config, problem) = Config::load(&folder);
                Ok(
                    json!({"active":config.active() && config.validate().is_ok(),"label":config.label(),
                    "outside":config.outside(),"as_i_type":config.as_i_type,"problem":problem}),
                )
            }
            "editor_help_save" => {
                let mut config = given()?;
                config.validate()?;
                config.kept = Config::load(&folder).0.kept;
                let typed = text("key").trim();
                if config.active() && !typed.is_empty() {
                    linxterm_core::credentials::save_secret(&vault_name(&config), typed)?;
                    if !config.kept.contains(&config.service) {
                        config.kept.push(config.service.clone());
                    }
                }
                config.save(&folder)?;
                Ok(json!({"saved":true}))
            }
            "editor_help_forget" => {
                let config = Config {
                    service: text("service").into(),
                    ..Config::default()
                };
                linxterm_core::credentials::forget(&vault_name(&config))?;
                let (mut saved, problem) = Config::load(&folder);
                if problem.is_none() && saved.kept.contains(&config.service) {
                    saved.kept.retain(|s| *s != config.service);
                    saved.save(&folder)?;
                }
                Ok(json!({"forgotten":true}))
            }
            "editor_help_secret_file" => {
                Ok(json!(editor_help::secret_file(text("name"), text("text"))))
            }
            "editor_help_models" | "editor_help_ask" => {
                // The settings ask with the form as it stands; the editor asks with what is saved.
                let config = if payload["config"].is_object() {
                    given()?
                } else {
                    Config::load(&folder).0
                };
                if config.kind == Kind::Off {
                    return Err("AI help is off. Choose a service first.".into());
                }
                let place: Option<Place> = if action == "editor_help_ask" {
                    config.validate()?;
                    let place: Place = serde_json::from_value(payload["place"].clone())
                        .map_err(|e| format!("Check the question: {e}"))?;
                    // Held here too, so that no way of asking passes it by.
                    if config.outside() && payload["allowed"] != json!(true) {
                        let all = format!("{}{}{}", place.before, place.selected, place.after);
                        if let Some(why) = editor_help::secret_file(&place.name, &all) {
                            return Err(format!("Not sent: {why}."));
                        }
                    }
                    Some(place)
                } else {
                    None
                };
                let typed = zeroize::Zeroizing::new(text("key").to_string());
                let (sender, receiver) = channel();
                std::thread::spawn(move || {
                    // The vault can take its time, or wait for the person to open it.
                    let key = match Self::editor_help_key(&config, &typed) {
                        Ok(key) => key,
                        Err(error) => {
                            let _ = sender.send(Err(error));
                            return;
                        }
                    };
                    let key = key.as_ref().map(|k| k.as_str());
                    let answer = match &place {
                        Some(place) => editor_help::help(&config, key, place).map(|a| json!(a)),
                        None => editor_help::models(&config, key).map(|a| json!(a)),
                    };
                    let _ = sender.send(answer);
                });
                let state = &mut self.as_mut().rust_mut().editor_help;
                state.next += 1;
                let job = state.next;
                state.asked.insert(job, receiver);
                Ok(json!({"job":job}))
            }
            "editor_help_take" => {
                let job = payload["job"].as_u64().unwrap_or(0);
                let state = &mut self.as_mut().rust_mut().editor_help;
                let answer = match state.asked.get(&job).map(|r| r.try_recv()) {
                    Some(Err(TryRecvError::Empty)) => return Ok(json!({"waiting":true})),
                    Some(Ok(answer)) => answer,
                    Some(Err(TryRecvError::Disconnected)) | None => {
                        Err("The question was dropped.".into())
                    }
                };
                state.asked.remove(&job);
                Ok(json!({"answer":answer?}))
            }
            // No longer wanted: what it answers is thrown away.
            "editor_help_drop" => {
                let job = payload["job"].as_u64().unwrap_or(0);
                self.as_mut().rust_mut().editor_help.asked.remove(&job);
                Ok(json!(true))
            }
            "editor_help_words" => {
                let (languages, _) = linxterm_core::editor_languages::Languages::load(&folder);
                let own = languages
                    .languages
                    .iter()
                    .find(|l| l.id == text("language"))
                    .map(|l| {
                        [&l.keywords, &l.names, &l.types]
                            .into_iter()
                            .flatten()
                            .flatten()
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let (begun, words) = editor_help::words(text("before"), text("after"), &own);
                Ok(json!({"begun":begun,"words":words}))
            }
            _ => Err("This is not an editor action.".into()),
        }
    }
}
