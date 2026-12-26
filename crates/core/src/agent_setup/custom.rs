//! AI apps the person added themselves: a name, a settings file, and how that file holds servers.
use super::{Client, Format, Shape};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "agent-apps.json";
const MOST: usize = 50;

/// How a person can say that a file holds its servers. The page shows these in this order.
pub const FORMATS: [&str; 8] = [
    "json", "vscode", "list", "opencode", "toml", "yaml", "goose", "paste",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomApp {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// One of `FORMATS`.
    pub format: String,
    /// The settings file. Empty for `paste`, which changes no file.
    #[serde(default)]
    pub path: String,
    /// The key that holds the servers, with a dot between levels. Empty for the usual one.
    #[serde(default)]
    pub key: String,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    format_version: u32,
    apps: Vec<CustomApp>,
}

/// What `~`, `%NAME%` and `$NAME` at the start of a typed path stand for.
fn expanded(path: &str) -> PathBuf {
    let path = path.trim().trim_matches('"');
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let home = || var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let (start, rest) = path
        .find(['/', '\\'])
        .map_or((path, ""), |at| (&path[..at], &path[at + 1..]));
    let value = if start == "~" {
        home()
    } else if let Some(name) = start.strip_prefix('%').and_then(|s| s.strip_suffix('%')) {
        var(name)
    } else {
        start
            .strip_prefix('$')
            .and_then(|s| var(s.trim_matches(['{', '}'])))
    };
    match value {
        Some(value) if rest.is_empty() => PathBuf::from(value),
        Some(value) => PathBuf::from(value).join(rest),
        None => PathBuf::from(path),
    }
}

impl CustomApp {
    fn check(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_string();
        self.key = self.key.trim().to_string();
        let shown = |text: &str| !text.chars().any(char::is_control);
        if self.name.is_empty() || self.name.chars().count() > 60 || !shown(&self.name) {
            return Err("Give the app a name of up to 60 characters.".into());
        }
        if !FORMATS.contains(&self.format.as_str()) {
            return Err("Choose how the app writes its servers.".into());
        }
        if self.format == "paste" {
            self.path.clear();
            self.key.clear();
            return Ok(());
        }
        if !matches!(self.format.as_str(), "json" | "vscode" | "list" | "yaml") {
            self.key.clear();
        }
        let usable = |key: &str| !key.is_empty() && key.len() <= 60 && shown(key);
        let one_level = self.format != "yaml" || !self.key.contains('.');
        let names_one = self.key.split('.').all(usable) && one_level;
        if !self.key.is_empty() && !names_one {
            return Err("The key that holds the servers is not one this can use.".into());
        }
        let path = expanded(&self.path);
        if self.path.trim().is_empty() || !path.is_absolute() || !shown(&self.path) {
            return Err("Give the whole path of the app's settings file.".into());
        }
        if path.is_dir() {
            return Err("That is a folder. Give the settings file inside it.".into());
        }
        if !path.parent().is_some_and(Path::is_dir) {
            return Err("The folder of that file is not there. Start the app once first, or check the path.".into());
        }
        self.path = path.to_string_lossy().to_string();
        Ok(())
    }

    pub(super) fn client(&self) -> Client {
        let path = PathBuf::from(&self.path);
        let keys = |usual: &str| -> Vec<String> {
            let key = if self.key.is_empty() {
                usual
            } else {
                &self.key
            };
            key.split('.').map(String::from).collect()
        };
        let json = |usual: &str, shape: Shape| Format::Json {
            keys: keys(usual),
            shape,
        };
        let format = match self.format.as_str() {
            "vscode" => json("servers", Shape::Typed),
            "list" => json("mcp", Shape::List),
            "opencode" => Format::OpenCode,
            "toml" => Format::Toml,
            "yaml" => Format::Yaml {
                key: keys("mcp_servers").concat(),
                shape: Shape::Plain,
            },
            "goose" => Format::Yaml {
                key: "extensions".into(),
                shape: Shape::Goose,
            },
            "paste" => Format::Guided(
                "Find where the app adds an MCP server, choose a local, command or stdio server if it asks, and give it these:",
            ),
            _ => json("mcpServers", Shape::Plain),
        };
        let found = path.parent().is_some_and(Path::is_dir) || !format.in_file();
        Client {
            id: self.id.clone(),
            name: self.name.clone(),
            format,
            path,
            found,
            note: String::new(),
            custom: true,
        }
    }
}

pub fn load(directory: &Path) -> Result<Vec<CustomApp>, String> {
    let text = match std::fs::read_to_string(directory.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("The apps you added could not be read: {error}.")),
    };
    let saved: Saved = serde_json::from_str(&text)
        .map_err(|_| format!("The apps you added could not be read: {FILE} is damaged."))?;
    if saved.format_version != 1 {
        return Err(format!("{FILE} was written by a newer LinXTerm."));
    }
    let known =
        |app: &CustomApp| app.id.starts_with("custom-") && FORMATS.contains(&app.format.as_str());
    Ok(saved.apps.into_iter().filter(known).collect())
}

fn save(directory: &Path, apps: Vec<CustomApp>) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let saved = Saved {
        format_version: 1,
        apps,
    };
    let text = serde_json::to_string_pretty(&saved).map_err(|error| error.to_string())?;
    crate::workspace::write_text(&directory.join(FILE), &text)
        .map_err(|error| format!("The apps you added could not be saved: {error}"))
}

/// Remembers an app, or changes one already there with the same id. Nothing in the app's own settings
/// changes: that is asked for on its own.
pub fn add(directory: &Path, mut app: CustomApp) -> Result<CustomApp, String> {
    app.check()?;
    let mut apps = load(directory)?;
    let same_file = |a: &&CustomApp| {
        a.id != app.id && !app.path.is_empty() && Path::new(&a.path) == Path::new(&app.path)
    };
    if let Some(other) = apps.iter().find(same_file) {
        return Err(format!("{} already uses that file.", other.name));
    }
    if let Some(old) = apps.iter_mut().find(|a| a.id == app.id) {
        *old = app.clone();
    } else {
        if apps.len() >= MOST {
            return Err(format!("There are already {MOST} apps here."));
        }
        let mut nonce = [0_u8; 6];
        getrandom::fill(&mut nonce).map_err(|error| error.to_string())?;
        app.id = format!(
            "custom-{}",
            nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        apps.push(app.clone());
    }
    save(directory, apps)?;
    Ok(app)
}

/// Takes an app off the list. Its settings are not touched.
pub fn forget(directory: &Path, id: &str) -> Result<(), String> {
    let mut apps = load(directory)?;
    let before = apps.len();
    apps.retain(|a| a.id != id);
    if apps.len() == before {
        return Err("That app is not one you added.".into());
    }
    save(directory, apps)
}
