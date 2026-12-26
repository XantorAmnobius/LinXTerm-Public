//! The window's side of community themes: listing, importing and removing them, resolving the
//! chosen one for Theme.qml, and the safe start that leaves a theme out. A theme is data only;
//! its pictures are handed to the window as local file addresses inside its own folder.
use super::*;
use linxterm_core::theme;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Why this start leaves the theme out, if it does: decided once, at the start.
static SAFE_START: OnceLock<Option<String>> = OnceLock::new();
/// A start with a theme writes this; the window removes it once it has been shown for a while. If it
/// is still there at the next start, that start was cut short, perhaps by the theme.
const STARTING_MARK: &str = "theme-starting";

/// Read as early as possible: Shift held as LinXTerm starts, on Windows.
pub fn note_start() {
    let _ = shift_held_now();
}

#[cfg(windows)]
fn shift_held_now() -> bool {
    static HELD: OnceLock<bool> = OnceLock::new();
    *HELD.get_or_init(|| {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(key: i32) -> i16;
        }
        const VK_SHIFT: i32 = 0x10;
        // SAFETY: a plain query of the keyboard's state, with no pointers.
        unsafe { GetAsyncKeyState(VK_SHIFT) as u16 & 0x8000 != 0 }
    })
}
#[cfg(not(windows))]
fn shift_held_now() -> bool {
    false
}

fn safe_start(directory: &Path) -> Option<String> {
    SAFE_START
        .get_or_init(|| {
            if std::env::args().any(|a| a == "--default-theme") {
                return Some("LinXTerm was started with --default-theme.".into());
            }
            if shift_held_now() {
                return Some("Shift was held as LinXTerm started.".into());
            }
            if directory.join(STARTING_MARK).exists() {
                let _ = std::fs::remove_file(directory.join(STARTING_MARK));
                return Some("LinXTerm did not finish starting last time with this theme.".into());
            }
            None
        })
        .clone()
}

pub(super) fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let encoded: String = text
        .split('/')
        .map(|part| {
            part.bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b"-._~:".contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/");
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

/// LinXTerm's own symbols, named after the icons in assets/icons; build.rs lists them.
const SYMBOLS: &[&str] = include!(concat!(env!("OUT_DIR"), "/symbols.rs"));

/// What Theme.qml draws with: the theme's colours in full, its palette, exact colours, shape, and
/// each background's picture as a file address.
pub(super) fn resolved(found: &theme::Theme, folder: Option<&Path>) -> Value {
    resolved_from(found, folder, &std::collections::BTreeMap::new())
}

/// As `resolved`, with files the builder has chosen but not yet copied, by the names the theme
/// gives them; a chosen file wins over one in the folder.
fn resolved_from(
    found: &theme::Theme,
    folder: Option<&Path>,
    chosen: &std::collections::BTreeMap<String, PathBuf>,
) -> Value {
    let file_of = |name: &str| -> Option<PathBuf> {
        chosen
            .get(name)
            .cloned()
            .or_else(|| folder.map(|f| f.join(name)))
            .filter(|p| p.is_file())
    };
    let mut backgrounds = serde_json::Map::new();
    let b = &found.backgrounds;
    for (kind, picture) in [
        ("window", &b.window),
        ("home", &b.home),
        ("sidebar", &b.sidebar),
        ("tabs", &b.tabs),
        ("terminal", &b.terminal),
    ] {
        let Some(picture) = picture else { continue };
        if picture.fit == theme::Fit::Nothing {
            // No picture here, not even the window's.
            backgrounds.insert(kind.into(), json!({"none":true}));
        } else if let Some(gradient) = &picture.gradient {
            backgrounds.insert(kind.into(), json!({"gradient":gradient,"dim":picture.dim}));
        } else if let Some(path) = picture.image.as_deref().and_then(file_of) {
            backgrounds.insert(
                kind.into(),
                json!({"url":file_url(&path),"fit":picture.fit,"dim":picture.dim}),
            );
        }
    }
    // Icons the theme replaces, by symbol name, and its font.
    let mut icons = serde_json::Map::new();
    if let Some(entries) = folder.and_then(|f| std::fs::read_dir(f.join("icons")).ok()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(symbol) = theme::icon_name(&name) {
                // An SVG wins over a PNG of the same name.
                if !icons.contains_key(symbol) || name.ends_with(".svg") {
                    icons.insert(symbol.into(), json!(file_url(&entry.path())));
                }
            }
        }
    }
    // Icons chosen in the builder, by "icons/<symbol>.svg" or ".png", win over the folder's.
    for (name, path) in chosen {
        if let Some(symbol) = name.strip_prefix("icons/").and_then(theme::icon_name) {
            if path.is_file() && (!icons.contains_key(symbol) || name.ends_with(".svg")) {
                icons.insert(symbol.into(), json!(file_url(path)));
            }
        }
    }
    let font = found
        .font
        .as_deref()
        .and_then(file_of)
        .map(|p| file_url(&p));
    json!({
        "name": found.name,
        "author": found.author,
        "based_on": found.based_on,
        "colours": found.effective(),
        "palette": found.palette,
        "exact": found.exact.iter().map(|(k, v)| (k.to_lowercase(), v.to_lowercase())).collect::<std::collections::BTreeMap<_, _>>(),
        "shape": found.shape,
        "backgrounds": backgrounds,
        "icons": icons,
        "font": font,
        "glass": found.glass,
        "terminal": found.terminal,
    })
}

impl qobject::SessionManager {
    /// The preferences terminals draw with: a theme's terminal colours stand in for the default
    /// scheme's, unless the person chose a scheme or a palette of their own.
    pub(super) fn terminal_preferences(self: Pin<&Self>) -> linxterm_core::workspace::Preferences {
        let mut prefs = self.rust().workspace.preferences.clone();
        if let Some(colours) = &self.rust().theme_terminal {
            if prefs.color_scheme == linxterm_core::terminal_colors::DEFAULT_SCHEME
                && prefs.palette.is_empty()
            {
                if let Some(foreground) = &colours.foreground {
                    prefs.foreground = foreground.clone();
                }
                if let Some(background) = &colours.background {
                    prefs.background = background.clone();
                }
                if colours.palette.len() == 16 {
                    prefs.palette = colours.palette.clone();
                }
            }
        }
        prefs
    }

    fn themes_folder(&self) -> Result<PathBuf, String> {
        Ok(self.agent_directory()?.join("themes"))
    }

    pub(super) fn theme_action(
        self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let directory = self.agent_directory()?;
        let themes = self.themes_folder()?;
        let id = payload["id"].as_str().unwrap_or("");
        match action {
            "theme_list" => {
                let entry = |id: &str, t: &theme::Theme, built_in: bool| json!({"id":id,"name":t.name,"author":t.author,"based_on":t.based_on,"built_in":built_in,"colours":t.effective()});
                let mut all: Vec<Value> = theme::built_in()
                    .iter()
                    .map(|(i, t)| entry(i, t, true))
                    .collect();
                all.extend(theme::list(&themes).iter().map(|(i, t)| entry(i, t, false)));
                Ok(json!({"themes":all,"safe_start":safe_start(&directory)}))
            }
            "theme_resolve" => {
                // The theme to draw with now: none on a safe start, which says why.
                if id.is_empty() {
                    return Ok(json!({"theme":null}));
                }
                if let Some(reason) = safe_start(&directory) {
                    return Ok(json!({"theme":null,"safe_start":reason}));
                }
                let (found, folder) =
                    theme::find(&themes, id).ok_or("That theme is not installed any more.")?;
                Ok(json!({"theme":resolved(&found, folder.as_deref())}))
            }
            "theme_import" => {
                let path = PathBuf::from(
                    payload["path"]
                        .as_str()
                        .ok_or("Choose a theme folder or zip.")?,
                );
                let installed = theme::install(&path, &themes)?;
                Ok(json!({"id":installed}))
            }
            "theme_remove" => {
                theme::remove(&themes, id)?;
                Ok(json!({}))
            }
            "theme_terminal" => {
                // The drawn theme's terminal colours, or none; every open terminal takes them.
                let colours: Option<theme::TerminalColours> =
                    serde_json::from_value(payload["terminal"].clone())
                        .ok()
                        .flatten();
                let mut this = self;
                this.as_mut().rust_mut().theme_terminal = colours;
                let prefs = this.as_ref().terminal_preferences();
                let sessions: std::collections::BTreeMap<String, linxterm_core::TerminalOptions> =
                    this.rust()
                        .origins
                        .iter()
                        .filter_map(|(tab, origin)| {
                            Some((tab.clone(), this.session_terminal(origin.as_ref()?)))
                        })
                        .collect();
                for (tab, (_, _, term)) in this.as_mut().rust_mut().terminals.iter_mut() {
                    term.apply_session_preferences(&prefs, sessions.get(tab));
                }
                this.as_mut().refresh_terminals();
                Ok(json!({"foreground":prefs.foreground,"background":prefs.background}))
            }
            "theme_get" => {
                // A theme's settings, to make a new one from: built in or imported.
                let (found, folder) = theme::find(&themes, id).ok_or("There is no such theme.")?;
                let icons = folder
                    .as_ref()
                    .and_then(|f| std::fs::read_dir(f.join("icons")).ok())
                    .map(|entries| {
                        entries
                            .flatten()
                            .filter(|e| {
                                theme::icon_name(&e.file_name().to_string_lossy()).is_some()
                            })
                            .count()
                    })
                    .unwrap_or(0);
                let mut files: std::collections::BTreeMap<String, String> = folder
                    .as_ref()
                    .map(|f| {
                        found
                            .pictures()
                            .into_iter()
                            .chain(found.font.as_deref())
                            .map(|name| {
                                (name.to_string(), f.join(name).to_string_lossy().to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // Its icons, as the builder holds them: "icons/<file>" to the file.
                if let Some(entries) = folder
                    .as_ref()
                    .and_then(|f| std::fs::read_dir(f.join("icons")).ok())
                {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if theme::icon_name(&name).is_some() {
                            files.insert(
                                format!("icons/{name}"),
                                entry.path().to_string_lossy().to_string(),
                            );
                        }
                    }
                }
                Ok(json!({"theme":found,"files":files,"icons":icons}))
            }
            "theme_symbols" => {
                // LinXTerm's own symbols, which a theme's icons replace by name.
                Ok(json!({"symbols":SYMBOLS}))
            }
            "theme_draft" => {
                // The builder's draft, checked as an import would check it, and drawn from the files
                // chosen for it, so that the window shows it before it is saved.
                let draft: Result<theme::Theme, String> =
                    serde_json::from_value(payload["theme"].clone())
                        .map_err(|e| format!("The theme is not complete: {e}"));
                let chosen: std::collections::BTreeMap<String, PathBuf> = payload["files"]
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter_map(|(k, v)| Some((k.clone(), PathBuf::from(v.as_str()?))))
                            .collect()
                    })
                    .unwrap_or_default();
                let draft = match draft {
                    Ok(draft) => draft,
                    Err(problem) => return Ok(json!({"valid":false,"problem":problem})),
                };
                let effective = draft.effective();
                let ratio =
                    |a: &str| theme::contrast(&effective[a], &effective["surface"]).unwrap_or(0.0);
                let contrasts = json!({"text":ratio("text"),"accent":ratio("accent"),"attention":ratio("attention"),"danger":ratio("danger"),"success":ratio("success")});
                let missing: Vec<&str> = draft
                    .pictures()
                    .into_iter()
                    .chain(draft.font.as_deref())
                    .filter(|name| !chosen.get(*name).is_some_and(|p| p.is_file()))
                    .collect();
                // Icons chosen for it are checked as an import checks them.
                let icon_problem = chosen.iter().find_map(|(name, path)| {
                    let icon = name.strip_prefix("icons/")?;
                    theme::check_icon(icon, path).err()
                });
                let problem = match draft.validate() {
                    Err(problem) => Some(problem),
                    Ok(()) if !missing.is_empty() => {
                        Some(format!("Choose the file for \"{}\".", missing[0]))
                    }
                    Ok(()) => icon_problem,
                };
                Ok(
                    json!({"valid":problem.is_none(),"problem":problem,"contrasts":contrasts,"preview":resolved_from(&draft, None, &chosen)}),
                )
            }
            "theme_build" => {
                let draft: theme::Theme = serde_json::from_value(payload["theme"].clone())
                    .map_err(|e| format!("The theme is not complete: {e}"))?;
                let chosen: std::collections::BTreeMap<String, PathBuf> = payload["files"]
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter_map(|(k, v)| Some((k.clone(), PathBuf::from(v.as_str()?))))
                            .collect()
                    })
                    .unwrap_or_default();
                // Icons come along from the theme the draft was made from, when it has any.
                let icons_from = payload["icons_from"]
                    .as_str()
                    .filter(|from| theme::valid_id(from) && !from.starts_with("builtin-"))
                    .map(|from| themes.join(from));
                // A theme being edited is saved over itself, or moves to its new name.
                let built = theme::build(
                    &draft,
                    &chosen,
                    icons_from.as_deref(),
                    &themes,
                    payload["replaces"].as_str().filter(|old| !old.is_empty()),
                )?;
                Ok(json!({"id":built}))
            }
            "theme_export" => {
                let target = PathBuf::from(
                    payload["path"]
                        .as_str()
                        .ok_or("Choose where to save the theme.")?,
                );
                theme::export_zip(&themes, id, &target)?;
                Ok(json!({"path":target.to_string_lossy()}))
            }
            "theme_starting" => {
                // Written as a theme is applied at the start, removed once the window has shown it.
                let mark = directory.join(STARTING_MARK);
                if payload["done"] == true {
                    let _ = std::fs::remove_file(&mark);
                } else {
                    std::fs::write(&mark, b"").map_err(|e| e.to_string())?;
                }
                Ok(json!({}))
            }
            _ => Err("Unknown theme action.".into()),
        }
    }
}
