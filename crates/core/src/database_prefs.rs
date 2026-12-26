//! How Database tabs show things: the tree's view for each engine, the schema chosen
//! for each session in the one-schema view, the icon for each kind of object, what a double-click
//! on a table or view does, and the results' row colours and numbers. Kept in
//! `database-view.json` in the workspace's data folder, apart from the files older versions read.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "database-view.json";
const FORMAT: &str = "linxterm-database-view";

/// The tree's views: grouped by schema (as DataGrip shows it), flat with each object named
/// schema.name under its kind (as SQL Server Management Studio shows it), or by kind for one chosen
/// schema (as Toad shows it).
pub const VIEWS: [&str; 3] = ["schemas", "flat", "schema"];
pub const KINDS: [&str; 12] = [
    "database",
    "schema",
    "folder",
    "table",
    "view",
    "column",
    "procedure",
    "function",
    "sequence",
    "index",
    "trigger",
    "package",
];
/// What a double-click on a table or view does.
pub const ACTIONS: [&str; 4] = ["editor", "run", "program", "copy"];
pub const ROW_COLOURS: [&str; 5] = ["soft", "plain", "blue", "green", "strong"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseView {
    format: String,
    /// Engine id to view; an engine not named uses its usual one.
    #[serde(default)]
    pub views: BTreeMap<String, String>,
    /// Saved session id to the schema shown in the one-schema view.
    #[serde(default)]
    pub schemas: BTreeMap<String, String>,
    /// Kind of object to icon name; a kind not named uses its usual icon.
    #[serde(default)]
    pub icons: BTreeMap<String, String>,
    #[serde(default = "default_action")]
    pub double_click: String,
    /// The program a table's script opens in, for "program"; empty opens it in the system's own.
    #[serde(default)]
    pub program: String,
    #[serde(default = "default_rows")]
    pub row_colours: String,
    #[serde(default = "yes")]
    pub row_numbers: bool,
}

fn default_action() -> String {
    "editor".into()
}
fn default_rows() -> String {
    "soft".into()
}
fn yes() -> bool {
    true
}

impl Default for DatabaseView {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            views: BTreeMap::new(),
            schemas: BTreeMap::new(),
            icons: BTreeMap::new(),
            double_click: default_action(),
            program: String::new(),
            row_colours: default_rows(),
            row_numbers: true,
        }
    }
}

impl DatabaseView {
    pub fn load(dir: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Ok(text) => {
                let value: Self = serde_json::from_str(&text)
                    .map_err(|_| "The database view settings are damaged.".to_string())?;
                if value.format != FORMAT {
                    return Err("The database view settings are not LinXTerm's.".into());
                }
                value.validate()?;
                Ok(value)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.views.len() > 16 || self.views.values().any(|v| !VIEWS.contains(&v.as_str())) {
            return Err("Choose one of the tree's views.".into());
        }
        if self.schemas.len() > 10_000
            || self.schemas.iter().any(|(k, v)| {
                k.len() > 80
                    || v.is_empty()
                    || v.chars().count() > 128
                    || v.chars().any(char::is_control)
            })
        {
            return Err("A schema name is not one LinXTerm keeps.".into());
        }
        if self.icons.iter().any(|(kind, icon)| {
            !KINDS.contains(&kind.as_str())
                || icon.is_empty()
                || icon.len() > 40
                || !icon
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }) {
            return Err("Choose an icon LinXTerm has for each kind.".into());
        }
        if !ACTIONS.contains(&self.double_click.as_str()) {
            return Err("Choose what a double-click does.".into());
        }
        if self.program.chars().count() > 1024 || self.program.chars().any(char::is_control) {
            return Err("Name the program by its full path.".into());
        }
        if !ROW_COLOURS.contains(&self.row_colours.as_str()) {
            return Err("Choose one of the row colours.".into());
        }
        Ok(())
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&dir.join(FILE), &text)
    }
}

/// A file name for a script of an object: its name, safe on every system, and ".sql".
pub fn script_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    format!(
        "{}.sql",
        if safe.is_empty() {
            "query".into()
        } else {
            safe
        }
    )
}
