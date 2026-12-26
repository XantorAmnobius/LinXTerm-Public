//! Workspaces in the window: listing, making, naming and putting aside
//! workspaces, opening one in a LinXTerm of its own, and bringing up one that is open already.
use super::qobject;
use cxx_qt::CxxQtType;
use linxterm_core::workspaces::{self, Registry};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::pin::Pin;

/// Asks the LinXTerm holding a workspace open to come to the front.
const RAISE: &str = ".raise";

/// Lets the workspace asked to come forward take the front from this window (Windows refuses that
/// to a program in the background otherwise, and only flashes its taskbar button).
fn allow_foreground() {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(process: u32) -> i32;
        }
        // SAFETY: a plain Win32 call with no pointers; ASFW_ANY is all ones.
        unsafe {
            AllowSetForegroundWindow(u32::MAX);
        }
    }
}

/// Whether the system shows animations: on Windows, "Show animations in Windows".
/// Elsewhere LinXTerm's own preference decides.
fn system_animations() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, ini: u32) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut on: i32 = 1;
        // SAFETY: the call writes one BOOL into `on`, which lives for the call.
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on, 0) };
        ok == 0 || on != 0
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Tells apart two sendings in the same second.
fn rand_tag() -> u32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    nanos ^ std::process::id().rotate_left(16)
}

fn base() -> Result<PathBuf, String> {
    std::env::var_os("LINXTERM_WORKSPACE_BASE")
        .map(PathBuf::from)
        .or_else(|| {
            linxterm_core::default_store_path()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        })
        .ok_or_else(|| "Application data is unavailable.".to_string())
}

/// Starts a workspace's own LinXTerm, told only which workspace and, when it is switched to, to
/// take over the window of the one being left: arguments, never a shell command.
fn spawn(base: &std::path::Path, id: &str, name: &str, extra: &[String]) -> Result<u32, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    // A LinXTerm of its own, holding nothing of this one's input and output.
    let child = std::process::Command::new(program)
        .arg(format!("--workspace={id}"))
        .args(extra)
        .env("LINXTERM_WORKSPACE_BASE", base)
        .env("LINXTERM_DATA_DIR", base)
        .env_remove("LINXTERM_WORKSPACE")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("{name} could not be opened: {e}"))?;
    Ok(child.id())
}

/// Asks the LinXTerm holding a workspace open to come to the front, in a window of its own.
fn raise(folder: &std::path::Path) -> Result<(), String> {
    // Windows lets only the window in front give that away, which this one is while it is used.
    allow_foreground();
    let _ = std::fs::create_dir_all(folder.join(workspaces::INCOMING));
    std::fs::write(folder.join(workspaces::INCOMING).join(RAISE), b"").map_err(|e| e.to_string())
}

pub(super) fn current() -> String {
    std::env::var("LINXTERM_WORKSPACE").unwrap_or_else(|_| workspaces::DEFAULT.into())
}

impl qobject::SessionManager {
    pub(super) fn workspaces_action(
        mut self: Pin<&mut Self>,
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
        let base = base()?;
        let here = current();
        let mut registry = Registry::load(&base)?;
        match action {
            "workspaces_list" => {}
            "workspaces_create" => {
                let from = workspaces::folder(&base, &here);
                let made = registry.create(&base, &text("name"), &from)?;
                return Ok(json!({"workspace":made}));
            }
            "workspaces_rename" => {
                let colour = text("colour");
                registry.rename(
                    &base,
                    &text("id"),
                    &text("name"),
                    (!colour.is_empty()).then_some(colour.as_str()),
                )?;
            }
            "workspaces_shortcuts" => {
                let shortcuts = linxterm_core::shortcuts::Shortcuts {
                    lock: text("lock"),
                    next_workspace: text("next_workspace"),
                    previous_workspace: text("previous_workspace"),
                };
                registry.set_shortcuts(&base, &shortcuts)?;
            }
            "workspaces_hotkey" => registry.set_hotkey(&base, &text("id"), &text("hotkey"))?,
            "workspaces_remove" => {
                let id = text("id");
                if id == here {
                    return Err("This workspace is open here. Remove it from another one.".into());
                }
                let kept = registry.remove(&base, &id, linxterm_core::app_lock::now())?;
                return Ok(json!({"kept":kept.to_string_lossy()}));
            }
            "workspaces_open" => {
                let id = text("id");
                let workspace = registry
                    .get(&id)
                    .ok_or("There is no such workspace.")?
                    .clone();
                if id == here {
                    return Ok(json!({"message":format!("{} is this workspace.", workspace.name)}));
                }
                let folder = workspaces::folder(&base, &id);
                if workspaces::is_open(&folder) {
                    // Its LinXTerm notices this and comes to the front, in a window of its own.
                    raise(&folder)?;
                    return Ok(
                        json!({"message":format!("{} is open already; it comes to the front.", workspace.name)}),
                    );
                }
                let pid = spawn(&base, &id, &workspace.name, &[])?;
                return Ok(json!({"message":format!("Opening {}…", workspace.name),"pid":pid}));
            }
            "workspaces_switch_prepare" => {
                // Switching in this window: where the picture of this window goes.
                let id = text("id");
                let workspace = registry
                    .get(&id)
                    .ok_or("There is no such workspace.")?
                    .clone();
                if id == here {
                    return Ok(json!({"message":format!("{} is this workspace.", workspace.name)}));
                }
                let folder = workspaces::folder(&base, &id);
                if !workspaces::switchable(&base, &id) {
                    // Shown in a window of its own, it stays there and comes to the front.
                    raise(&folder)?;
                    return Ok(json!({"raised":true,"message":format!(
                        "{} is in a window of its own; it comes to the front.",
                        workspace.name
                    )}));
                }
                let inbox = folder.join(workspaces::INCOMING);
                linxterm_core::create_private_folder(&inbox).map_err(|e| e.to_string())?;
                let nonce = format!("{}-{:08x}", linxterm_core::app_lock::now(), rand_tag());
                let picture = inbox.join(workspaces::picture_name(&nonce));
                return Ok(json!({"nonce":nonce,"picture":picture.to_string_lossy()}));
            }
            "workspaces_switch" => {
                let id = text("id");
                let workspace = registry
                    .get(&id)
                    .ok_or("There is no such workspace.")?
                    .clone();
                if id == here || !workspaces::switchable(&base, &id) {
                    return Err(format!("{} cannot be switched to here.", workspace.name));
                }
                let number = |key: &str| {
                    payload
                        .get(key)
                        .and_then(Value::as_f64)
                        .map(|v| v.round() as i32)
                        .unwrap_or(0)
                };
                let nonce = text("nonce");
                let folder = workspaces::folder(&base, &id);
                let has_picture = payload
                    .get("picture")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && folder
                        .join(workspaces::INCOMING)
                        .join(workspaces::picture_name(&nonce))
                        .is_file();
                let request = workspaces::SwitchRequest {
                    from: here.clone(),
                    direction: number("direction"),
                    x: number("x"),
                    y: number("y"),
                    width: number("width"),
                    height: number("height"),
                    mode: text("mode"),
                    picture: if has_picture {
                        workspaces::picture_name(&nonce)
                    } else {
                        String::new()
                    },
                    nonce,
                };
                workspaces::send_switch(&folder, &request)?;
                let mut pid = 0;
                if workspaces::is_open(&folder) {
                    allow_foreground();
                } else {
                    let extra = ["--switch-in".to_string()];
                    pid = spawn(&base, &id, &workspace.name, &extra)?;
                }
                return Ok(
                    json!({"message":format!("Switching to {}…", workspace.name),"pid":pid,"name":workspace.name}),
                );
            }
            "workspaces_handover" => {
                // Asked to show here, the answer to this window's own request, a request to close,
                // and whether the workspace this one is hidden for has gone without saying so.
                let dir = workspaces::folder(&base, &here);
                let mut switch_in = Value::Null;
                let mut refused = String::new();
                match workspaces::take_switch(&dir) {
                    Ok(Some(request)) => {
                        let picture = (!request.picture.is_empty()).then(|| {
                            dir.join(workspaces::INCOMING)
                                .join(&request.picture)
                                .to_string_lossy()
                                .to_string()
                        });
                        let from_name = registry
                            .get(&request.from)
                            .map(|w| w.name.clone())
                            .unwrap_or_else(|| "another workspace".into());
                        switch_in = json!({"from":request.from,"from_name":from_name,"direction":request.direction,
                            "x":request.x,"y":request.y,"width":request.width,"height":request.height,
                            "mode":request.mode,"picture":picture,"nonce":request.nonce});
                    }
                    Ok(None) => {}
                    Err(e) => refused = e,
                }
                let nonce = text("nonce");
                let switched = !nonce.is_empty() && workspaces::take_switched(&dir, &nonce);
                let close = workspaces::take_close(&dir);
                let presence = workspaces::Presence::load(&dir);
                let orphaned = presence.hidden
                    && !presence.hidden_for.is_empty()
                    && !workspaces::is_open(&workspaces::folder(&base, &presence.hidden_for));
                return Ok(
                    json!({"switch_in":switch_in,"refused":refused,"switched":switched,"close":close,"orphaned":orphaned,"animate":system_animations()}),
                );
            }
            "workspaces_answer" => {
                // Shown now in the window of the workspace that asked: it can hide.
                let from = text("from");
                if !workspaces::id_ok(&from) {
                    return Err("There is no such workspace.".into());
                }
                workspaces::send_switched(&workspaces::folder(&base, &from), &text("nonce"))?;
            }
            "workspaces_picture_done" => {
                // The picture slid away from: removed once the slide is over.
                let nonce = text("nonce");
                if !nonce.is_empty()
                    && nonce.len() <= 40
                    && nonce
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    let _ = std::fs::remove_file(
                        workspaces::folder(&base, &here)
                            .join(workspaces::INCOMING)
                            .join(workspaces::picture_name(&nonce)),
                    );
                }
            }
            "workspaces_presence" => {
                // Hidden for another workspace, which those hidden for this one now follow, or shown.
                let dir = workspaces::folder(&base, &here);
                let hidden_for = text("hidden_for");
                let hidden = !hidden_for.is_empty();
                if hidden {
                    registry
                        .get(&hidden_for)
                        .ok_or("There is no such workspace.")?;
                    workspaces::hand_over(&base, &registry, &here, &hidden_for);
                }
                let tabs = payload.get("tabs").and_then(Value::as_u64).unwrap_or(0);
                workspaces::Presence {
                    hidden,
                    hidden_for,
                    tabs: tabs.min(u32::MAX as u64) as u32,
                    pid: std::process::id(),
                }
                .save(&dir)?;
            }
            "workspaces_hidden" => {
                // The workspaces hidden for this one, which close with it.
                let list: Vec<Value> = workspaces::hidden_for(&base, &registry, &here)
                    .into_iter()
                    .map(|(w, p)| json!({"id":w.id,"name":w.name,"tabs":p.tabs}))
                    .collect();
                return Ok(json!({"hidden":list}));
            }
            "workspaces_close_hidden" => {
                let dir = workspaces::folder(&base, &here);
                let mut asked = 0;
                for (w, _) in workspaces::hidden_for(&base, &registry, &here) {
                    if workspaces::send_close(&workspaces::folder(&base, &w.id)).is_ok() {
                        asked += 1;
                    }
                }
                workspaces::Presence::clear(&dir);
                return Ok(json!({"asked":asked}));
            }
            "workspaces_poll" => {
                let incoming = workspaces::folder(&base, &here).join(workspaces::INCOMING);
                // Asked to come to the front by another workspace's LinXTerm.
                let raise = incoming.join(RAISE);
                let raised = raise.exists() && std::fs::remove_file(&raise).is_ok();
                // Sessions copied or moved here from another workspace, taken in
                // as an import is, each kept file then removed; one that cannot be read is set aside.
                let mut arrived = 0u64;
                let mut from = Vec::new();
                let mut waiting: Vec<PathBuf> = std::fs::read_dir(&incoming)
                    .map(|entries| {
                        entries
                            .filter_map(|e| e.ok().map(|e| e.path()))
                            .filter(|p| p.extension().is_some_and(|x| x == "json"))
                            .collect()
                    })
                    .unwrap_or_default();
                waiting.sort();
                for path in waiting.into_iter().take(20) {
                    let source = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(|s| s.split("--").nth(1))
                        .and_then(|id| registry.get(id))
                        .map(|w| w.name.clone())
                        .unwrap_or_else(|| "another workspace".into());
                    match self
                        .as_mut()
                        .perform("import_sessions", json!({"path":path.to_string_lossy()}))
                    {
                        Ok(count) => {
                            arrived += count.as_u64().unwrap_or(0);
                            if !from.contains(&source) {
                                from.push(source);
                            }
                            let _ = std::fs::remove_file(&path);
                        }
                        Err(_) => {
                            let _ = std::fs::rename(&path, path.with_extension("failed"));
                        }
                    }
                }
                return Ok(json!({"raise":raised,"arrived":arrived,"from":from}));
            }
            "workspaces_send" => {
                // Sessions, chosen or a folder's, copied or moved to another workspace.
                let target = text("target");
                let to = registry
                    .get(&target)
                    .ok_or("There is no such workspace.")?
                    .clone();
                if target == here {
                    return Err("Choose another workspace.".into());
                }
                let moving = payload
                    .get("move")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut request = json!({});
                if let Some(ids) = payload.get("ids") {
                    request["ids"] = ids.clone();
                }
                let folder = text("folder");
                if !folder.is_empty() {
                    request["folder"] = json!(folder);
                }
                let exported = self.as_mut().perform("session_json", request)?;
                let text_out = exported
                    .as_str()
                    .ok_or("The sessions could not be written.")?
                    .to_string();
                let sent = linxterm_core::SessionStore::from_json(&text_out)?;
                let count = sent.sessions.len();
                let names: Vec<String> = sent.sessions.iter().map(|s| s.name.clone()).collect();
                let dir = workspaces::folder(&base, &target).join(workspaces::INCOMING);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let stamp = format!("{}-{:08x}", linxterm_core::app_lock::now(), rand_tag());
                // Named after where it comes from, which the other workspace says.
                linxterm_core::workspace::write_text(
                    &dir.join(format!("{stamp}--{here}.json")),
                    &text_out,
                )?;
                if moving {
                    let ids: Vec<String> = if folder.is_empty() {
                        payload["ids"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|v| v.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        linxterm_core::session_tree::sessions_under(
                            &self.rust().store.sessions,
                            &linxterm_core::session_tree::canonical(&folder),
                        )
                    };
                    self.as_mut()
                        .perform("remove_sessions", json!({"ids":ids}))?;
                }
                let open = workspaces::is_open(&workspaces::folder(&base, &target));
                return Ok(json!({"count":count,"names":names,"message":format!(
                    "{} {count} {} to {}{}.",
                    if moving { "Moved" } else { "Copied" },
                    if count == 1 { "session" } else { "sessions" },
                    to.name,
                    if open { "" } else { "; it takes them in when it next opens" }
                )}));
            }
            _ => return Err("This is not a workspace action.".into()),
        }
        let current = registry
            .get(&here)
            .cloned()
            .ok_or("This workspace is no longer listed.")?;
        let list: Vec<Value> = registry
            .workspaces
            .iter()
            .map(|w| {
                let dir = workspaces::folder(&base, &w.id);
                let open = w.id == here || workspaces::is_open(&dir);
                // Hidden: switched away from in a window, still running.
                let hidden = w.id != here && open && workspaces::Presence::load(&dir).hidden;
                json!({"id":w.id,"name":w.name,"colour":w.colour,"hotkey":w.hotkey,"current":w.id == here,"open":open,"hidden":hidden})
            })
            .collect();
        let _ = self.as_mut();
        Ok(
            json!({"current":current,"workspaces":list,"base":base.to_string_lossy(),"shortcuts":registry.shortcuts}),
        )
    }
}
