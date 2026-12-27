//! Puts LinXTerm's entry into the settings of AI apps, when a person asks for it.
//!
//! Only that one entry is ever changed. A copy of the file is kept beside it first, the change is
//! written whole or not at all, and the result is read back to prove that everything else in the file
//! still means what it did. A file this cannot safely understand is left alone, and the person gets
//! the text and the steps to do it themselves. Other apps' settings can hold secrets, so nothing but
//! this entry is ever shown or returned.
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

mod apps;
mod custom;
mod jsonc;
mod toml;
mod yaml;

pub use apps::clients;
pub use custom::{add as add_custom, forget as forget_custom, load as custom_apps, CustomApp};

pub const ENTRY_NAME: &str = "linxterm";
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// Where this person's settings live. Passed in, so tests can use a folder of their own.
#[derive(Debug, Clone)]
pub struct Homes {
    pub home: PathBuf,
    /// `%APPDATA%` on Windows, and `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
    pub config: PathBuf,
    pub local_data: Option<PathBuf>,
    /// `%APPDATA%` on Windows, and `$XDG_DATA_HOME` or `~/.local/share` elsewhere.
    pub data: PathBuf,
    /// Where apps that let a variable move their folder have been told to keep it.
    pub moved: BTreeMap<String, PathBuf>,
}

/// The variables with which apps move their settings folder, as each documents it.
const MOVING: [&str; 5] = [
    "CODEX_HOME",
    "COPILOT_HOME",
    "HERMES_HOME",
    "KIMI_CODE_HOME",
    "PI_CODING_AGENT_DIR",
];

impl Homes {
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let moved = MOVING
            .iter()
            .filter_map(|name| Some((name.to_string(), var(name)?)))
            .filter(|(_, path)| path.is_absolute())
            .collect();
        if cfg!(windows) {
            let home = var("USERPROFILE").ok_or("The home folder is not known.")?;
            let config = var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
            let local_data =
                var("LOCALAPPDATA").or_else(|| Some(home.join("AppData").join("Local")));
            Ok(Self {
                home,
                data: config.clone(),
                config,
                local_data,
                moved,
            })
        } else {
            let home = var("HOME").ok_or("The home folder is not known.")?;
            let config = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            let data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
            Ok(Self {
                home,
                config,
                local_data: None,
                data,
                moved,
            })
        }
    }
}

/// How an app writes one server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// `command` and `args`.
    Plain,
    /// The same, with a `type` of `stdio`.
    Typed,
    /// The same, with a `transport` of `stdio`.
    Transport,
    /// A `type` of `local`, with the tools that may be used.
    Copilot,
    /// The command and its arguments in one list.
    List,
    /// Values the app expands as its shell would.
    Crush,
    Jan,
    Goose,
}

/// How an app's settings file holds its servers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Format {
    /// JSON, with or without comments, with the servers under these keys.
    Json {
        keys: Vec<String>,
        shape: Shape,
    },
    /// JSON whose place for servers depends on the version that wrote it.
    OpenCode,
    /// TOML with `[mcp_servers.linxterm]`.
    Toml,
    /// TOML with a `[[mcp_servers]]` for each server.
    TomlList,
    Yaml {
        key: String,
        shape: Shape,
    },
    /// Set up inside the app, with these steps.
    Guided(&'static str),
    /// Reaches only servers on the network.
    Remote,
}

impl Format {
    /// Whether there is a settings file this may change.
    fn in_file(&self) -> bool {
        !matches!(self, Self::Guided(_) | Self::Remote)
    }
}

/// An AI app this knows how to set up.
#[derive(Debug, Clone)]
pub struct Client {
    pub id: String,
    pub name: String,
    format: Format,
    pub path: PathBuf,
    /// Whether the app appears to be here.
    pub found: bool,
    /// Something to know about this app.
    pub note: String,
    /// Added by the person, and not one this knows.
    pub custom: bool,
}

/// The apps this knows, and those the person added, which are kept in `directory`. When that list
/// cannot be read, `custom_apps` says so, and the others are still here.
pub fn all(homes: &Homes, directory: &Path) -> Vec<Client> {
    let mut all = clients(homes);
    all.extend(
        custom_apps(directory)
            .unwrap_or_default()
            .iter()
            .map(CustomApp::client),
    );
    all
}

pub fn find(homes: &Homes, directory: &Path, id: &str) -> Result<Client, String> {
    all(homes, directory)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| "That app is not known here.".to_string())
}

/// What goes in the entry: how to start LinXTerm's adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    pub args: Vec<String>,
}

impl Entry {
    pub fn new(command: &Path, endpoint: &Path, input: bool, local: bool) -> Self {
        let mut args = vec![
            "mcp".to_string(),
            "--attach-gui".to_string(),
            endpoint.to_string_lossy().to_string(),
        ];
        if input {
            args.push("--allow-gui-input".into());
        }
        if local {
            args.push("--allow-local".into());
        }
        Self {
            command: command.to_string_lossy().to_string(),
            args,
        }
    }
    fn matches(&self, command: &str, args: &[String]) -> bool {
        let same_command = if cfg!(windows) {
            self.command.eq_ignore_ascii_case(command)
        } else {
            self.command == command
        };
        same_command && self.args == args
    }
}

/// What an app's settings file says about this entry.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Present {
    Absent,
    Same,
    Other { command: String, args: Vec<String> },
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("It could not be read: {error}.")),
    };
    if metadata.len() > MOST_BYTES {
        return Err("It is too large to be a settings file this understands.".into());
    }
    let bytes = std::fs::read(path).map_err(|error| format!("It could not be read: {error}."))?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "It is not in UTF-8.".to_string())
}

/// For apps that expand values as a shell does inside quotes: what must come out unchanged.
fn shell_escaped(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | '$' | '`') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn shell_plain(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next @ ('\\' | '$' | '`')) if c == '\\' => {
                plain.push(*next);
                chars.next();
            }
            _ => plain.push(c),
        }
    }
    plain
}

type Fields = Vec<(&'static str, Value)>;

/// What the entry must say, and what it gets only when it does not say so already.
fn fields(shape: Shape, entry: &Entry) -> (Fields, Fields) {
    let command = json!(entry.command);
    let args = json!(entry.args);
    let plain = vec![("command", command.clone()), ("args", args.clone())];
    match shape {
        Shape::Plain => (plain, vec![]),
        Shape::Typed => (
            vec![
                ("type", json!("stdio")),
                ("command", command),
                ("args", args),
            ],
            vec![],
        ),
        Shape::Transport => (
            vec![
                ("command", command),
                ("args", args),
                ("transport", json!("stdio")),
            ],
            vec![],
        ),
        Shape::Copilot => (
            vec![
                ("type", json!("local")),
                ("command", command),
                ("args", args),
            ],
            vec![("tools", json!(["*"]))],
        ),
        Shape::List => {
            let whole: Vec<&String> = std::iter::once(&entry.command).chain(&entry.args).collect();
            (
                vec![("type", json!("local")), ("command", json!(whole))],
                vec![],
            )
        }
        Shape::Crush => (
            vec![
                ("type", json!("stdio")),
                ("command", json!(shell_escaped(&entry.command))),
                (
                    "args",
                    json!(entry
                        .args
                        .iter()
                        .map(|a| shell_escaped(a))
                        .collect::<Vec<_>>()),
                ),
            ],
            vec![],
        ),
        Shape::Jan => (plain, vec![("env", json!({})), ("active", json!(true))]),
        Shape::Goose => (
            vec![("type", json!("stdio")), ("cmd", command), ("args", args)],
            vec![
                ("name", json!(ENTRY_NAME)),
                ("enabled", json!(true)),
                ("envs", json!({})),
                ("timeout", json!(300)),
            ],
        ),
    }
}

/// The command and arguments an entry of this shape holds now.
fn held(shape: Shape, value: &Value) -> (String, Vec<String>) {
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    if shape == Shape::List {
        let mut whole = strings(&value["command"]).into_iter();
        return (whole.next().unwrap_or_default(), whole.collect());
    }
    let command = value["command"].as_str().unwrap_or("").to_string();
    let args = strings(&value["args"]);
    if shape == Shape::Crush {
        return (
            shell_plain(&command),
            args.iter().map(|a| shell_plain(a)).collect(),
        );
    }
    (command, args)
}

fn is_server(value: &Value) -> bool {
    ["type", "command", "url", "enabled", "disabled"]
        .iter()
        .any(|key| value.get(key).is_some_and(|v| !v.is_object()))
}

/// Where this file keeps its servers. OpenCode's second version moved them down one level, and reads
/// the first version's place too, so a file keeps the place it already uses.
fn json_place(format: &Format, root: &Map<String, Value>) -> (Vec<String>, Shape) {
    match format {
        Format::Json { keys, shape } => (keys.clone(), *shape),
        _ => {
            let old = root
                .get("mcp")
                .and_then(Value::as_object)
                .is_some_and(|mcp| {
                    mcp.iter().any(|(name, value)| {
                        is_server(value) && (name != "servers" || value.get("command").is_some())
                    }) || mcp.contains_key(ENTRY_NAME)
                });
            let keys = if old {
                vec!["mcp"]
            } else {
                vec!["mcp", "servers"]
            };
            (keys.into_iter().map(String::from).collect(), Shape::List)
        }
    }
}

fn under<'v>(root: &'v Map<String, Value>, keys: &[String]) -> Result<Option<&'v Value>, String> {
    let mut at = root;
    for key in keys {
        let Some(value) = at.get(key) else {
            return Ok(None);
        };
        at = value
            .as_object()
            .ok_or_else(|| format!("Its \"{key}\" is not the object it should be."))?;
    }
    Ok(at.get(ENTRY_NAME))
}

fn compared(entry: &Entry, command: String, args: Vec<String>) -> Present {
    if entry.matches(&command, &args) {
        Present::Same
    } else {
        Present::Other { command, args }
    }
}

fn json_present(text: &str, format: &Format, entry: &Entry) -> Result<Present, String> {
    let document = jsonc::Document::read(text)?;
    let (keys, shape) = json_place(format, &document.root);
    Ok(match under(&document.root, &keys)? {
        None => Present::Absent,
        Some(current) => {
            let (command, args) = held(shape, current);
            compared(entry, command, args)
        }
    })
}

/// The settings without this entry, and without places for it that hold nothing.
fn json_rest(mut root: Map<String, Value>, keys: &[String]) -> Map<String, Value> {
    fn clear(at: &mut Map<String, Value>, keys: &[String]) {
        let Some((key, rest)) = keys.split_first() else {
            at.shift_remove(ENTRY_NAME);
            return;
        };
        if let Some(next) = at.get_mut(key).and_then(Value::as_object_mut) {
            clear(next, rest);
            if next.is_empty() {
                at.shift_remove(key);
            }
        }
    }
    clear(&mut root, keys);
    root
}

fn json_with(text: Option<&str>, format: &Format, entry: Option<&Entry>) -> Result<String, String> {
    let text = text.unwrap_or("");
    let before = jsonc::Document::read(text)?;
    let (keys, shape) = json_place(format, &before.root);
    let value = match entry {
        None => None,
        Some(entry) => {
            // What someone else set in this entry, such as a timeout, stays; where it pointed goes.
            let mut value = under(&before.root, &keys)?
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for old in ["url", "httpUrl", "serverUrl"] {
                value.shift_remove(old);
            }
            let (must, may) = fields(shape, entry);
            for (key, set) in must {
                value.insert(key.into(), set);
            }
            for (key, set) in may {
                value.entry(key).or_insert(set);
            }
            Some(Value::Object(value))
        }
    };
    let changed = before.with(&keys, ENTRY_NAME, value.as_ref())?;
    // Proof that nothing else changed: without this entry, both say and note the same.
    let after = jsonc::Document::read(&changed)?;
    let kept = json_rest(after.root.clone(), &keys) == json_rest(before.root.clone(), &keys)
        && after.comments_outside(&keys, ENTRY_NAME) == before.comments_outside(&keys, ENTRY_NAME);
    if !kept || under(&after.root, &keys)? != value.as_ref() {
        return Err("Writing it back would have changed something else in the file.".into());
    }
    Ok(changed)
}

/// What the entry says in YAML, where a JSON value is a value too.
fn yaml_fields(shape: Shape, entry: &Entry) -> [Vec<(String, String)>; 2] {
    let (must, may) = fields(shape, entry);
    [must, may].map(|set| {
        set.into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    })
}

fn yaml_present(text: &str, key: &str, shape: Shape, entry: &Entry) -> Result<Present, String> {
    let Some(own) = yaml::read(text, key, ENTRY_NAME)? else {
        return Ok(Present::Absent);
    };
    let named = |name: &str| {
        own.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let command = named(if shape == Shape::Goose {
        "cmd"
    } else {
        "command"
    });
    Ok(compared(
        entry,
        command.into_iter().next().unwrap_or_default(),
        named("args"),
    ))
}

fn yaml_with(
    text: Option<&str>,
    key: &str,
    shape: Shape,
    entry: Option<&Entry>,
) -> Result<String, String> {
    let text = text.unwrap_or("");
    let values = entry.map(|entry| yaml_fields(shape, entry));
    let changed = yaml::with(
        text,
        key,
        ENTRY_NAME,
        values.as_ref().map(|[must, may]| (&must[..], &may[..])),
    )?;
    if yaml::outside(&changed, key, ENTRY_NAME)? != yaml::outside(text, key, ENTRY_NAME)? {
        return Err("Writing it back would have changed something else in the file.".into());
    }
    Ok(changed)
}

const NO_FILE: &str = "This app is not set up through a file.";

fn present(client: &Client, text: Option<&str>, entry: &Entry) -> Result<Present, String> {
    let text = text.unwrap_or("");
    match &client.format {
        Format::Toml => toml::present(text, entry),
        Format::TomlList => toml::list_present(text, entry),
        Format::Yaml { key, shape } => yaml_present(text, key, *shape, entry),
        Format::Guided(_) | Format::Remote => Err(NO_FILE.into()),
        format => json_present(text, format, entry),
    }
}

fn changed_text(
    client: &Client,
    text: Option<&str>,
    entry: Option<&Entry>,
) -> Result<String, String> {
    if let (Some(text), Some(entry)) = (text, entry) {
        // An entry that is right already keeps the way it is written.
        if present(client, Some(text), entry)? == Present::Same {
            return Ok(text.to_string());
        }
    }
    match &client.format {
        Format::Toml => toml::with(text, entry),
        Format::TomlList => toml::list_with(text, entry),
        Format::Yaml { key, shape } => yaml_with(text, key, *shape, entry),
        Format::Guided(_) | Format::Remote => Err(NO_FILE.into()),
        format => json_with(text, format, entry),
    }
}

/// What this would add, on its own: nothing else from the file is ever shown.
pub fn snippet(client: &Client, entry: &Entry) -> String {
    match &client.format {
        Format::Remote => String::new(),
        Format::Guided(_) => json_with(
            None,
            &Format::Json {
                keys: vec!["mcpServers".into()],
                shape: Shape::Plain,
            },
            Some(entry),
        )
        .unwrap_or_default(),
        Format::OpenCode => {
            // Shown where this file would get it.
            let text = read_text(&client.path).ok().flatten().unwrap_or_default();
            let root = jsonc::Document::read(&text).map(|d| d.root);
            let (keys, shape) = json_place(&client.format, &root.unwrap_or_default());
            json_with(None, &Format::Json { keys, shape }, Some(entry)).unwrap_or_default()
        }
        _ => changed_text(client, None, Some(entry)).unwrap_or_default(),
    }
}

fn quoted(entry: &Entry) -> String {
    std::iter::once(&entry.command)
        .chain(entry.args.iter())
        .map(|part| {
            if part.contains(' ') {
                format!("\"{part}\"")
            } else {
                part.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name, command and arguments one by one, for apps that ask for them in a window.
fn by_field(entry: &Entry) -> String {
    let mut text = format!(
        "Name:      {ENTRY_NAME}\nCommand:   {}\nArguments, one in each row:\n",
        entry.command
    );
    for arg in &entry.args {
        text.push_str(&format!("  {arg}\n"));
    }
    text
}

/// A command of the app's own that does the same.
fn own_command(client: &Client, entry: &Entry) -> Option<String> {
    let line = quoted(entry);
    Some(match client.id.as_str() {
        "claude-code" => format!("claude mcp add --scope user {ENTRY_NAME} -- {line}"),
        "codex" => format!("codex mcp add {ENTRY_NAME} -- {line}"),
        "pi" => format!("pi mcp add {ENTRY_NAME} -- {line}"),
        "devin" => format!("devin mcp add -s user {ENTRY_NAME} -- {line}"),
        "grok" => format!("grok mcp add {ENTRY_NAME} -- {line}"),
        "cline-cli" => format!("cline mcp add {ENTRY_NAME} --yes -- {line}"),
        _ => return None,
    })
}

/// How to do this by hand.
pub fn manual_steps(client: &Client, entry: &Entry) -> String {
    let name = &client.name;
    let mut steps = String::new();
    match &client.format {
        Format::Remote => {
            return format!(
                "{name} reaches MCP servers over the internet only. LinXTerm's adapter is a program on this computer that talks to the LinXTerm window, so {name} cannot start it, and LinXTerm does not put itself on the network for this.\n\nUse one of the apps here that runs on this computer instead.\n"
            )
        }
        Format::Guided(how) => {
            return format!(
                "{name} is set up in the app itself.\n\n{how}\n\n{}\nThe same as JSON, for apps that take it that way:\n\n{}",
                by_field(entry),
                snippet(client, entry)
            )
        }
        _ => {}
    }
    if let Some(command) = own_command(client, entry) {
        steps.push_str(&format!(
            "You can run this instead of editing a file:\n  {command}\n\nOr edit by hand:\n"
        ));
    }
    steps.push_str(&format!(
        "1. Close {name}.\n2. Open {} in a text editor, or create it.\n",
        client.path.display()
    ));
    let inside = |key: &str| {
        format!("3. Add this entry inside \"{key}\", keeping what is already there. If there is already a \"{key}\", add only the \"{ENTRY_NAME}\" part")
    };
    match &client.format {
        Format::Toml => steps.push_str(
            "3. Add this at the end of the file, replacing any earlier [mcp_servers.linxterm]:\n\n",
        ),
        Format::TomlList => steps.push_str(
            "3. Add this at the end of the file, replacing any earlier [[mcp_servers]] with this name:\n\n",
        ),
        Format::Yaml { key, .. } => {
            steps.push_str(&inside(key));
            steps.push_str(", with the same spaces before it as the others there:\n\n");
        }
        format => {
            let key = match format {
                Format::Json { keys, .. } => keys.join("\", then \""),
                _ => "mcp".into(),
            };
            steps.push_str(&inside(&key));
            steps.push_str(", with a comma between entries:\n\n");
        }
    }
    steps.push_str(&snippet(client, entry));
    steps.push_str(&format!("\n4. Save the file, and start {name} again.\n"));
    if !client.note.is_empty() {
        steps.push_str(&format!("\n{}\n", client.note));
    }
    steps.push_str(&format!(
        "\nOne by one, for a window that asks for them:\n{}",
        by_field(entry)
    ));
    steps
}

/// What the page shows for one app.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub id: String,
    pub name: String,
    /// `not_found`, `ready`, `installed`, `different`, `unreadable`, `in_app` or `remote`.
    pub state: &'static str,
    pub path: String,
    pub message: String,
    pub can_install: bool,
    pub can_remove: bool,
    pub snippet: String,
    pub manual: String,
    pub current: Option<String>,
    pub note: String,
    /// Whether the app appears to be here, or was added by the person.
    pub here: bool,
    pub custom: bool,
}

pub fn status(client: &Client, entry: &Entry) -> Status {
    let mut status = Status {
        id: client.id.clone(),
        name: client.name.clone(),
        state: "ready",
        path: client.path.display().to_string(),
        message: String::new(),
        can_install: true,
        can_remove: false,
        snippet: snippet(client, entry),
        manual: manual_steps(client, entry),
        current: None,
        note: client.note.clone(),
        here: client.found || client.custom,
        custom: client.custom,
    };
    if !client.format.in_file() {
        status.can_install = false;
        let remote = client.format == Format::Remote;
        status.state = if remote { "remote" } else { "in_app" };
        status.message = if remote {
            "It reaches servers on the internet only, and LinXTerm's adapter is on this computer."
        } else {
            "Set up in the app itself, with the steps under By hand."
        }
        .into();
        return status;
    }
    let text = read_text(&client.path);
    let checked = text.and_then(|text| present(client, text.as_deref(), entry).map(|p| (text, p)));
    match checked {
        Err(reason) => {
            status.state = "unreadable";
            status.can_install = false;
            status.message = format!("Left alone. {reason} You can add this by hand.");
        }
        Ok((_, Present::Same)) => {
            status.state = "installed";
            status.can_install = false;
            status.can_remove = true;
            status.message = "Set up.".into();
        }
        Ok((_, Present::Other { command, args })) => {
            status.state = "different";
            status.can_remove = true;
            status.current = Some(quoted(&Entry { command, args }));
            status.message = "Set up with other settings.".into();
        }
        Ok((text, Present::Absent)) => {
            if client.found || text.is_some() {
                status.here = true;
                status.message = "Not set up yet.".into();
            } else {
                status.state = "not_found";
                status.can_install = false;
                status.message = if client.custom {
                    "The folder of its settings file is not there."
                } else {
                    "Not found on this computer."
                }
                .into();
            }
        }
    }
    status
}

/// What the page and the terminal list: the apps that are here first.
pub fn statuses(homes: &Homes, directory: &Path, entry: &Entry) -> Vec<Status> {
    let mut all: Vec<Status> = all(homes, directory)
        .iter()
        .map(|c| status(c, entry))
        .collect();
    all.sort_by_key(|s| !s.here);
    all
}

/// What was done.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Done {
    pub path: String,
    pub backup: Option<String>,
    pub changed: bool,
    pub message: String,
}

fn stamp(now: u64) -> String {
    let (year, month, day) = crate::approvals::date_of(now);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        now / 3600 % 24,
        now / 60 % 60,
        now % 60
    )
}

/// Opens files that only their owner reads until they are given the permissions of the file they
/// stand for: an app's settings can hold keys.
fn own_file() -> std::fs::OpenOptions {
    #[allow(unused_mut)]
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Keeps a copy beside the file. An earlier copy is never overwritten.
fn back_up(path: &Path, bytes: &[u8], now: u64) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .ok_or("The file has no name.")?
        .to_string_lossy()
        .to_string();
    for attempt in 0..100 {
        let suffix = if attempt == 0 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let backup = path.with_file_name(format!("{name}.linxterm-backup-{}{suffix}", stamp(now)));
        let mut options = own_file();
        match options.write(true).create_new(true).open(&backup) {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
                    drop(file);
                    let _ = std::fs::remove_file(&backup);
                    return Err(format!("The copy could not be written: {error}."));
                }
                #[cfg(unix)]
                if let Ok(metadata) = std::fs::metadata(path) {
                    let _ = std::fs::set_permissions(&backup, metadata.permissions());
                }
                return Ok(backup);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("The copy could not be written: {error}.")),
        }
    }
    Err("Too many copies have the same time.".into())
}

/// Writes the whole file or nothing, and not over something that changed since it was read.
fn replace(path: &Path, expected: Option<&str>, text: &str) -> Result<(), String> {
    use std::io::Write;
    let folder = path.parent().ok_or("The file has no folder.")?;
    let name = path
        .file_name()
        .ok_or("The file has no name.")?
        .to_string_lossy()
        .to_string();
    let staged = folder.join(format!(".{name}.linxterm-new-{}", std::process::id()));
    let result = (|| {
        let _ = std::fs::remove_file(&staged);
        let mut file = own_file()
            .write(true)
            .create_new(true)
            .open(&staged)
            .map_err(|error| error.to_string())?;
        file.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        #[cfg(unix)]
        if let Ok(metadata) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&staged, metadata.permissions());
        }
        if read_text(path)?.as_deref() != expected {
            return Err(
                "The app changed the file at the same moment. Nothing was changed: try again."
                    .to_string(),
            );
        }
        std::fs::rename(&staged, path).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

/// Follows a link, so that a linked settings file stays linked.
fn real_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn apply(client: &Client, entry: Option<&Entry>, now: u64) -> Result<Done, String> {
    if !client.format.in_file() {
        return Err(format!(
            "{} is not set up through a file, so nothing was changed.",
            client.name
        ));
    }
    let path = real_path(&client.path);
    let text = read_text(&path)
        .map_err(|reason| format!("{} was left alone. {reason}", client.path.display()))?;
    let changed = changed_text(client, text.as_deref(), entry)
        .map_err(|reason| format!("{} was left alone. {reason}", client.path.display()))?;
    let shown = client.path.display().to_string();
    if Some(changed.as_str()) == text.as_deref() {
        return Ok(Done {
            path: shown,
            backup: None,
            changed: false,
            message: "Nothing needed changing.".into(),
        });
    }
    let backup = match &text {
        Some(text) => Some(back_up(&path, text.as_bytes(), now)?.display().to_string()),
        None => None,
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("The folder could not be made: {error}."))?;
    }
    replace(&path, text.as_deref(), &changed)
        .map_err(|reason| format!("{shown} was not changed. {reason}"))?;
    if read_text(&path)?.as_deref() != Some(changed.as_str()) {
        return Err(format!(
            "{shown} did not read back as written. A copy of the file before this is at {}.",
            backup.as_deref().unwrap_or("no earlier file")
        ));
    }
    Ok(Done {
        path: shown,
        backup,
        changed: true,
        message: String::new(),
    })
}

/// Sets this entry up. Only a person's request reaches this: agents have no way to.
pub fn install(client: &Client, entry: &Entry, now: u64) -> Result<Done, String> {
    if client.format.in_file() && !client.found && !client.path.is_file() {
        return Err(format!(
            "{} was not found on this computer, so nothing was changed.",
            client.name
        ));
    }
    let mut done = apply(client, Some(entry), now)?;
    if read_text(&real_path(&client.path))
        .ok()
        .flatten()
        .is_none_or(|text| present(client, Some(&text), entry) != Ok(Present::Same))
    {
        return Err(format!(
            "{} does not hold the entry as it should after writing.",
            client.path.display()
        ));
    }
    if done.changed {
        done.message = format!("Set up. Start {} again to use it.", client.name);
    }
    Ok(done)
}

pub fn remove(client: &Client, now: u64) -> Result<Done, String> {
    let mut done = apply(client, None, now)?;
    if done.changed {
        done.message = format!(
            "Removed. Start {} again for this to take effect.",
            client.name
        );
    }
    Ok(done)
}

/// Starts the adapter just as an app would and asks it for its tools. It connects to nothing.
pub fn try_entry(entry: &Entry) -> Result<usize, String> {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    let mut command = Command::new(&entry.command);
    command
        .args(&entry.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|error| {
        format!(
            "LinXTerm's adapter could not be started from {}: {error}.",
            entry.command
        )
    })?;
    let mut input = child.stdin.take().ok_or("The adapter has no input.")?;
    let output = child.stdout.take().ok_or("The adapter has no output.")?;
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"LinXTerm setup check","version":"1"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n"
    );
    let _ = input.write_all(requests.as_bytes());
    let _ = input.flush();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if value["id"] == 2 {
                    let _ = sender.send(value["result"]["tools"].as_array().map_or(0, Vec::len));
                    return;
                }
            }
        }
    });
    let answer = receiver.recv_timeout(Duration::from_secs(15));
    drop(input);
    for _ in 0..50 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    match answer {
        Ok(count) if count > 0 => Ok(count),
        Ok(_) => Err("LinXTerm's adapter started but offered no tools.".into()),
        Err(_) => Err("LinXTerm's adapter started but did not answer.".into()),
    }
}

/// Where the adapter that apps should start is, given the program running now: the stable launcher of
/// an installation, which survives upgrades, or the file beside this one.
pub fn adapter_command(current: &Path) -> Result<PathBuf, String> {
    // From the Microsoft Store, the name Windows keeps for it: the path is another after each update.
    if crate::store_app::package().is_some() {
        return crate::store_app::name_for("LinXTerm-MCP.exe").ok_or_else(|| {
            "Windows has LinXTerm's name for other programs turned off, so AI apps could not start it. Turn LinXTerm on in Windows' Settings, Apps, Advanced app settings, App execution aliases."
                .to_string()
        });
    }
    let parent = current
        .parent()
        .ok_or("The program's folder is not known.")?;
    let root = parent
        .parent()
        .filter(|p| p.file_name().is_some_and(|n| n == "versions"))
        .and_then(Path::parent)
        .unwrap_or(parent);
    Ok(root.join(if cfg!(windows) {
        "LinXTerm-MCP.exe"
    } else {
        "LinXTerm-MCP"
    }))
}
