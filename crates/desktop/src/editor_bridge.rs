//! The editor's languages for the window: which one a file is, what they are, and
//! the person's own file of them. The colouring is `syntax_highlight.h`'s.
use super::*;
use linxterm_core::editor_languages::Languages;
use serde_json::{json, Value};

impl qobject::SessionManager {
    /// The languages the editor knows, and the person's own file of them, for an agent to read.
    pub(super) fn editor_languages_for_agent(&self) -> Value {
        let folder = self.rust().path.as_ref().and_then(|p| p.parent());
        let Some(folder) = folder else {
            return Value::Null;
        };
        let (all, problem) = Languages::load(folder);
        let own = Languages::text(folder)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        json!({
            "known":all.languages.iter().map(|l| json!({"id":l.id,"name":l.name,"files":l.files})).collect::<Vec<_>>(),
            "own_file":own,
            "problem":problem
        })
    }

    /// Which language a remote file is, by its name and first line.
    pub(super) fn editor_language_name(&self, path: &str, text: &str) -> Option<String> {
        let folder = self.rust().path.as_ref()?.parent()?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let first = text.lines().next().unwrap_or("");
        Languages::load(folder)
            .0
            .detect(name, first)
            .map(|l| l.name.clone().unwrap_or_else(|| l.id.clone()))
    }

    pub(super) fn editor_action(&self, action: &str, payload: &Value) -> Result<Value, String> {
        let folder = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .ok_or("Application data is unavailable.")?;
        let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or("");
        match action {
            "editor_languages" => {
                let (all, problem) = Languages::load(folder);
                Ok(
                    json!({"languages":all.languages,"colours":all.colours,"auto_indent":all.auto_indent,
                    "problem":problem,"path":Languages::path(folder).to_string_lossy()}),
                )
            }
            "editor_language_of" => {
                let (all, _) = Languages::load(folder);
                Ok(json!(all
                    .detect(text("name"), text("first"))
                    .map(|l| l.id.clone())
                    .unwrap_or_default()))
            }
            // Another text beside the editor's own: the differences alone.
            "editor_compare" => Ok(json!(linxterm_core::text_compare::compare(
                text("left"),
                text("right"),
                payload["ignore_space"] == true
            ))),
            "editor_open_local" => {
                let opened = linxterm_core::office_tools::open_text(
                    std::path::Path::new(text("path")),
                    None,
                )?;
                Ok(json!(opened))
            }
            // The file connections a person has open, for choosing the other file.
            "editor_places" => Ok(json!(self.browser_targets())),
            "editor_languages_text" => Ok(json!(Languages::text(folder)?)),
            "editor_languages_save" => {
                Languages::save(folder, text("text"))?;
                Ok(json!(true))
            }
            _ => Err("This is not an editor action.".into()),
        }
    }
}
