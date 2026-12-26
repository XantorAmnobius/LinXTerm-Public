//! Fun mode: its settings, what its effects say, and their sounds. The effects
//! themselves are drawn over the window by FunOverlay.qml and touch nothing else.
use super::qobject;
use cxx_qt::CxxQtType;
use linxterm_core::fun::{self, Settings};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::pin::Pin;

impl qobject::SessionManager {
    fn fun_directory(&self) -> Result<PathBuf, String> {
        self.rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "Application data is unavailable.".to_string())
    }
    pub(super) fn fun_action(
        self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let dir = self.fun_directory()?;
        match action {
            "fun_get" => {
                let settings = Settings::load(&dir).unwrap_or_default();
                let effects: Vec<Value> = fun::EFFECTS
                    .iter()
                    .map(|(id, name, about)| json!({"id":id,"name":name,"about":about,"holiday":fun::holiday(id)}))
                    .collect();
                let jokes: Vec<Value> = fun::JOKES
                    .iter()
                    .map(|(word, text)| json!({"word":word,"text":text,"scene":fun::joke_scene(word)}))
                    .collect();
                Ok(
                    json!({"settings":settings,"effects":effects,"jokes":jokes,"calm":fun::CALM,
                    "limits":{"per_period":[fun::PER_PERIOD.start(),fun::PER_PERIOD.end()],"period_hours":[fun::PERIOD_HOURS.start(),fun::PERIOD_HOURS.end()]},
                    "reduced_motion":fun::reduced_motion(),
                    "screen_reader":linxterm_core::agent_prompt::screen_reader_running()}),
                )
            }
            "fun_set" => {
                let mut value = serde_json::to_value(Settings::load(&dir).unwrap_or_default())
                    .map_err(|e| e.to_string())?;
                // Only what is given changes.
                if let (Some(into), Some(from)) = (
                    value.as_object_mut(),
                    payload.get("change").and_then(Value::as_object),
                ) {
                    for (key, item) in from {
                        if key != "format" {
                            into.insert(key.clone(), item.clone());
                        }
                    }
                }
                let settings: Settings =
                    serde_json::from_value(value).map_err(|e| e.to_string())?;
                settings.save(&dir)?;
                if !settings.sound || !settings.enabled {
                    fun::stop();
                }
                Ok(json!(settings))
            }
            // A sound plays only while Fun mode is on and sound is allowed.
            "fun_sound" => {
                let settings = Settings::load(&dir).unwrap_or_default();
                let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
                if !fun::SOUNDS.contains(&name) {
                    return Err("LinXTerm has no such sound.".into());
                }
                if !settings.enabled || !settings.sound {
                    return Ok(json!({"played":false}));
                }
                let path = fun::write_sound(&dir, name)?;
                Ok(json!({"played":fun::play(&path)?}))
            }
            "fun_stop_sound" => {
                fun::stop();
                Ok(json!({"stopped":true}))
            }
            // When the next effect that comes by itself is due: a random moment in its own part
            // of the period.
            "fun_next" => {
                let settings = Settings::load(&dir).unwrap_or_default();
                Ok(json!(fun::slot_moment(
                    settings.per_period,
                    settings.period_hours,
                    payload.get("start").and_then(Value::as_f64).unwrap_or(0.0),
                    payload.get("slot").and_then(Value::as_u64).unwrap_or(0),
                    payload.get("random").and_then(Value::as_f64).unwrap_or(0.5),
                )))
            }
            "fun_leet" => Ok(json!(fun::leet(
                payload.get("text").and_then(Value::as_str).unwrap_or("")
            ))),
            _ => Err("This is not a Fun mode action.".into()),
        }
    }
}
