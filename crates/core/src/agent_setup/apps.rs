//! The AI apps this knows, where each keeps its settings, and how each wants a server written.
//!
//! Every place and shape here comes from the app's own documentation or source, read in December 2026.
//! An app that keeps its servers where no other program should write is set up inside the app: this
//! says what to type there. An app that can only reach servers over the network is listed with that
//! reason, because LinXTerm's adapter is a program on this computer.
use super::{Client, Format, Homes, Shape};
use std::path::{Path, PathBuf};

fn json(keys: &[&str], shape: Shape) -> Format {
    Format::Json {
        keys: keys.iter().map(|k| k.to_string()).collect(),
        shape,
    }
}

fn plain() -> Format {
    json(&["mcpServers"], Shape::Plain)
}

fn yaml(key: &str, shape: Shape) -> Format {
    Format::Yaml {
        key: key.into(),
        shape,
    }
}

fn app(id: &str, name: &str, format: Format, path: PathBuf, found: bool) -> Client {
    Client {
        id: id.into(),
        name: name.into(),
        format,
        path,
        found,
        note: String::new(),
        custom: false,
    }
}

impl Client {
    fn note(mut self, note: &str) -> Self {
        self.note = note.into();
        self
    }
}

/// The first of these that exists, else the first whose folder does.
fn choose(candidates: Vec<PathBuf>) -> (PathBuf, bool) {
    if let Some(path) = candidates.iter().find(|p| p.is_file()) {
        return (path.clone(), true);
    }
    if let Some(path) = candidates
        .iter()
        .find(|p| p.parent().is_some_and(Path::is_dir))
    {
        return (path.clone(), true);
    }
    (candidates.first().cloned().unwrap_or_default(), false)
}

/// Folders directly inside `folder` whose name starts with `prefix`, in a stable order.
fn folders_in(folder: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .starts_with(prefix)
                        && e.path().is_dir()
                })
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn claude_desktop(homes: &Homes) -> (PathBuf, bool) {
    const FILE: &str = "claude_desktop_config.json";
    let mut places = Vec::new();
    if let Some(local) = &homes.local_data {
        for folder in folders_in(&local.join("Claude-Data"), "claude") {
            places.push(folder.join(FILE));
        }
        for folder in folders_in(&local.join("Packages"), "claude_") {
            places.push(
                folder
                    .join("LocalCache")
                    .join("Roaming")
                    .join("Claude")
                    .join(FILE),
            );
        }
    }
    places.push(homes.config.join("Claude").join(FILE));
    choose(places)
}

/// Hermes keeps each profile's settings apart, and names the one in use in a small file.
fn hermes(root: PathBuf) -> PathBuf {
    let named = std::fs::read_to_string(root.join("active_profile")).unwrap_or_default();
    let profile = named.trim().to_lowercase();
    let usable = !profile.is_empty()
        && profile != "default"
        && profile.len() <= 64
        && profile
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if usable {
        root.join("profiles").join(profile)
    } else {
        root
    }
}

/// Jan's data folder can be moved, and its settings say where to.
fn jan(homes: &Homes) -> (PathBuf, bool) {
    let folder = homes.data.join("Jan");
    let data = std::fs::read_to_string(folder.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value["data_folder"].as_str().map(PathBuf::from))
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| folder.join("data"));
    let found = data.is_dir();
    (data.join("mcp_config.json"), found)
}

pub fn clients(homes: &Homes) -> Vec<Client> {
    let home = &homes.home;
    // Many apps use ~/.config on every system, Windows included.
    let dot_config = if cfg!(windows) {
        home.join(".config")
    } else {
        homes.config.clone()
    };
    // An app in a folder of its own: here when that folder is.
    let kept = |id: &str, name: &str, format: Format, folder: PathBuf, file: &str| {
        let found = folder.is_dir();
        app(id, name, format, folder.join(file), found)
    };
    let moved = |name: &str, usual: PathBuf| homes.moved.get(name).cloned().unwrap_or(usual);
    let either = |id: &str, name: &str, format: Format, folder: PathBuf, files: [&str; 2]| {
        let (path, found) = choose(files.iter().map(|f| folder.join(f)).collect());
        app(id, name, format, path, found)
    };
    let vs_code = |folder: &str| homes.config.join(folder).join("User");
    let extension = |id: &str, name: &str, folder: &str, file: &str| {
        let store = vs_code("Code").join("globalStorage").join(folder);
        let found = store.is_dir();
        app(id, name, plain(), store.join("settings").join(file), found)
    };
    let guided = |id: &str, name: &str, steps: &'static str, found: bool| {
        app(id, name, Format::Guided(steps), PathBuf::new(), found)
    };
    let remote = |id: &str, name: &str| app(id, name, Format::Remote, PathBuf::new(), false);

    let (desktop_path, desktop_found) = claude_desktop(homes);
    let claude_code = home.join(".claude.json");
    let claude_code_found = claude_code.is_file() || home.join(".claude").is_dir();
    let antigravity = home.join(".gemini").join("config");
    let antigravity_found =
        antigravity.is_dir() || home.join(".gemini").join("antigravity").is_dir();
    let continue_found = home.join(".continue").is_dir();
    let hermes_root = moved(
        "HERMES_HOME",
        homes
            .local_data
            .as_ref()
            .filter(|_| cfg!(windows))
            .map_or_else(|| home.join(".hermes"), |local| local.join("hermes")),
    );
    let (jan_path, jan_found) = jan(homes);
    let unsloth_found = home.join(".unsloth").join("studio").is_dir()
        || [&homes.config, &homes.data]
            .into_iter()
            .chain(&homes.local_data)
            .any(|p| p.join("ai.unsloth.studio").is_dir());
    let goose = if cfg!(windows) {
        homes.config.join("Block").join("goose").join("config")
    } else {
        homes.config.join("goose")
    };
    let mut all = vec![
        app(
            "claude-desktop",
            "Claude Desktop",
            plain(),
            desktop_path,
            desktop_found,
        ),
        app(
            "claude-code",
            "Claude Code",
            plain(),
            claude_code,
            claude_code_found,
        ),
        kept(
            "codex",
            "Codex",
            Format::Toml,
            moved("CODEX_HOME", home.join(".codex")),
            "config.toml",
        )
        .note("The ChatGPT desktop app and the Codex editor extension use these settings too."),
        kept("cursor", "Cursor", plain(), home.join(".cursor"), "mcp.json"),
        kept(
            "vscode",
            "Visual Studio Code",
            json(&["servers"], Shape::Typed),
            vs_code("Code"),
            "mcp.json",
        )
        .note("Newer versions of Copilot in VS Code read GitHub Copilot CLI's settings instead: set that up as well."),
        kept(
            "vscode-insiders",
            "Visual Studio Code Insiders",
            json(&["servers"], Shape::Typed),
            vs_code("Code - Insiders"),
            "mcp.json",
        ),
        kept(
            "copilot-cli",
            "GitHub Copilot CLI",
            json(&["mcpServers"], Shape::Copilot),
            moved("COPILOT_HOME", home.join(".copilot")),
            "mcp-config.json",
        )
        .note("Copilot in newer versions of VS Code uses these settings too."),
        kept(
            "windsurf",
            "Windsurf",
            plain(),
            home.join(".codeium").join("windsurf"),
            "mcp_config.json",
        ),
        kept(
            "devin",
            "Devin Desktop and CLI",
            plain(),
            homes.config.join("devin"),
            "mcp_config.json",
        ),
        kept(
            "gemini",
            "Gemini CLI",
            plain(),
            home.join(".gemini"),
            "settings.json",
        ),
        app(
            "antigravity",
            "Google Antigravity",
            plain(),
            antigravity.join("mcp_config.json"),
            antigravity_found,
        ),
        kept(
            "pi",
            "Pi",
            plain(),
            moved("PI_CODING_AGENT_DIR", home.join(".pi").join("agent")),
            "mcp.json",
        )
        .note("In a session that is already open, /reload picks this up. The pi-mcp-adapter extension replaces Pi's own MCP support, and has settings of its own."),
        guided(
            "unsloth",
            "Unsloth Desktop and Studio",
            "1. In Unsloth, open the MCP servers dialog and add a server.\n2. Give it the name, put the command in \"URL or executable\", and add one row under Arguments for each argument.\n3. Press Test connection, then Add server.\n4. Turn on both the server's own switch and \"Use MCP Servers\".\n\nWhile Remote access or LAN access is on, Unsloth refuses programs on this computer: turn that off first.",
            unsloth_found,
        ),
        kept(
            "lmstudio",
            "LM Studio",
            plain(),
            home.join(".lmstudio"),
            "mcp.json",
        ),
        kept(
            "zed",
            "Zed",
            json(&["context_servers"], Shape::Plain),
            homes
                .config
                .join(if cfg!(windows) { "Zed" } else { "zed" }),
            "settings.json",
        ),
        either(
            "opencode",
            "OpenCode",
            Format::OpenCode,
            dot_config.join("opencode"),
            ["opencode.jsonc", "opencode.json"],
        ),
        either(
            "kilo",
            "Kilo Code",
            json(&["mcp"], Shape::List),
            dot_config.join("kilo"),
            ["kilo.jsonc", "kilo.json"],
        ),
        extension(
            "cline",
            "Cline in VS Code",
            "saoudrizwan.claude-dev",
            "cline_mcp_settings.json",
        ),
        app(
            "cline-cli",
            "Cline CLI",
            plain(),
            home.join(".cline")
                .join("data")
                .join("settings")
                .join("cline_mcp_settings.json"),
            home.join(".cline").is_dir(),
        ),
        extension(
            "zoo-code",
            "Zoo Code",
            "zoocodeorganization.zoo-code",
            "mcp_settings.json",
        ),
        extension(
            "roo-code",
            "Roo Code",
            "rooveterinaryinc.roo-cline",
            "mcp_settings.json",
        )
        .note("Zoo Code continues this project."),
        app(
            "continue",
            "Continue",
            plain(),
            home.join(".continue")
                .join("mcpServers")
                .join("linxterm.json"),
            continue_found,
        )
        .note("Continue reads every file in this folder, so this one is LinXTerm's own."),
        kept(
            "qwen",
            "Qwen Code",
            plain(),
            home.join(".qwen"),
            "settings.json",
        ),
        app(
            "kiro",
            "Kiro",
            plain(),
            home.join(".kiro").join("settings").join("mcp.json"),
            home.join(".kiro").is_dir(),
        )
        .note("The Kiro app and Kiro CLI, which replaces Amazon Q's, share these settings."),
        kept(
            "goose",
            "Goose",
            yaml("extensions", Shape::Goose),
            goose,
            "config.yaml",
        ),
        either(
            "amp",
            "Amp",
            json(&["amp.mcpServers"], Shape::Plain),
            dot_config.join("amp"),
            ["settings.json", "settings.jsonc"],
        ),
        kept(
            "crush",
            "Crush",
            json(&["mcp"], Shape::Crush),
            dot_config.join("crush"),
            "crush.json",
        ),
        app(
            "junie",
            "JetBrains Junie",
            plain(),
            home.join(".junie").join("mcp").join("mcp.json"),
            home.join(".junie").is_dir(),
        ),
        guided(
            "jetbrains-ai",
            "JetBrains AI Assistant",
            "1. In the IDE's settings, open Tools, AI Assistant, Model Context Protocol (MCP), and add a server.\n2. Choose STDIO, and paste the entry below as the JSON configuration.\n3. Press OK, then Apply.",
            false,
        ),
        guided(
            "copilot-jetbrains",
            "GitHub Copilot in JetBrains IDEs",
            "1. In Copilot Chat, choose Agent mode, then the tools button, then the button to add MCP tools. The IDE opens Copilot's mcp.json.\n2. Copilot keeps servers under \"servers\" there: add a server with the name, command and arguments below, keeping what is already there.\n3. Save the file.",
            false,
        ),
        kept(
            "droid",
            "Factory Droid",
            plain(),
            home.join(".factory"),
            "mcp.json",
        ),
        kept("warp", "Warp", plain(), home.join(".warp"), ".mcp.json"),
        kept(
            "kimi",
            "Kimi Code",
            plain(),
            moved("KIMI_CODE_HOME", home.join(".kimi-code")),
            "mcp.json",
        ),
        kept(
            "auggie",
            "Auggie CLI",
            plain(),
            home.join(".augment"),
            "settings.json",
        ),
        guided(
            "augment",
            "Augment Code extension",
            "1. In the Augment panel, open Settings and find the MCP section.\n2. Choose Import from JSON, paste the entry below, and save.",
            false,
        ),
        kept(
            "vibe",
            "Mistral Vibe",
            Format::TomlList,
            home.join(".vibe"),
            "config.toml",
        ),
        kept(
            "grok",
            "Grok Build",
            Format::Toml,
            home.join(".grok"),
            "config.toml",
        ),
        app(
            "hermes",
            "Hermes Agent",
            yaml("mcp_servers", Shape::Plain),
            hermes(hermes_root.clone()).join("config.yaml"),
            hermes_root.is_dir(),
        )
        .note("In a session that is already open, /reload mcp picks this up."),
        kept(
            "openclaw",
            "OpenClaw",
            json(&["mcp", "servers"], Shape::Plain),
            home.join(".openclaw"),
            "openclaw.json",
        ),
        kept(
            "rovo",
            "Atlassian Rovo Dev CLI",
            json(&["mcpServers"], Shape::Transport),
            home.join(".rovodev"),
            "mcp.json",
        ),
        kept(
            "openhands",
            "OpenHands CLI",
            plain(),
            home.join(".openhands"),
            "mcp.json",
        ),
        kept(
            "mastra",
            "Mastra Code",
            plain(),
            home.join(".mastracode"),
            "mcp.json",
        ),
        either(
            "mcporter",
            "MCPorter",
            plain(),
            home.join(".mcporter"),
            ["mcporter.json", "mcporter.jsonc"],
        ),
        kept(
            "mcphub",
            "MCP Hub for Neovim",
            plain(),
            dot_config.join("mcphub"),
            "servers.json",
        ),
        kept(
            "trae",
            "Trae",
            plain(),
            homes.config.join("Trae").join("User"),
            "mcp.json",
        ),
        kept(
            "qoder",
            "Qoder",
            plain(),
            if cfg!(windows) {
                homes.config.join("Qoder").join("SharedClientCache")
            } else {
                home.join(".qoder")
            },
            "mcp.json",
        ),
        app(
            "jan",
            "Jan",
            json(&["mcpServers"], Shape::Jan),
            jan_path,
            jan_found,
        ),
        kept(
            "anythingllm",
            "AnythingLLM Desktop",
            plain(),
            homes
                .config
                .join("anythingllm-desktop")
                .join("storage")
                .join("plugins"),
            "anythingllm_mcp_servers.json",
        )
        .note("Then press Refresh on its Agent Skills page."),
        remote("chatgpt-web", "ChatGPT on the web"),
        remote("claude-web", "Claude on the web and on phones"),
    ];
    if cfg!(windows) {
        let studio = homes
            .local_data
            .as_ref()
            .is_some_and(|local| local.join("Microsoft").join("VisualStudio").is_dir());
        let at = all.iter().position(|c| c.id == "copilot-cli").unwrap_or(0);
        all.insert(
            at,
            app(
                "visual-studio",
                "Visual Studio",
                json(&["servers"], Shape::Typed),
                home.join(".mcp.json"),
                studio,
            )
            .note("Visual Studio leaves a new server's tools off: turn them on in the Copilot Chat tools list."),
        );
    }
    all
}
