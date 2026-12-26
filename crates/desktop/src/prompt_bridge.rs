//! The small approval window: LinXTerm started with `--approval-prompt` by an
//! agent's adapter that is not attached to the LinXTerm window. Requests arrive on standard input,
//! one line of JSON each; a person's clicks send answers on standard output. Nothing else answers.
use super::qobject;
use cxx_qt_lib::QString;
use linxterm_core::agent_prompt::{Answer, Request, MOST_LINE_BYTES};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Read, Write},
    sync::{Mutex, OnceLock},
    time::Instant,
};

struct Pending {
    request: Request,
    arrived: Instant,
}

#[derive(Default)]
struct PromptState {
    pending: Vec<Pending>,
    /// The adapter closed its end: the agent has stopped, so this window ends.
    ended: bool,
    /// The person chose Approve all; the window shows it, and can stop it, until the agent ends.
    approving_all: bool,
    /// The agent's name, from its requests.
    agent: String,
}

fn state() -> &'static Mutex<PromptState> {
    static STATE: OnceLock<Mutex<PromptState>> = OnceLock::new();
    STATE.get_or_init(|| {
        std::thread::spawn(|| {
            let stdin = std::io::stdin();
            let mut input = stdin.lock();
            loop {
                let mut line = String::new();
                let read = (&mut input)
                    .take(MOST_LINE_BYTES as u64 + 1)
                    .read_line(&mut line);
                let Ok(mut held) = state().lock() else {
                    return;
                };
                match read {
                    Ok(0) | Err(_) => {
                        held.ended = true;
                        return;
                    }
                    Ok(_) => {
                        if let Ok(request) = Request::read(&line) {
                            held.agent = request.agent.clone();
                            if !held.pending.iter().any(|p| p.request.id == request.id) {
                                held.pending.push(Pending {
                                    request,
                                    arrived: Instant::now(),
                                });
                            }
                        }
                    }
                }
            }
        });
        Mutex::new(PromptState::default())
    })
}

pub fn prompt_mode() -> bool {
    std::env::args().any(|a| a == "--approval-prompt")
}

fn send(answer: &Answer) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    out.write_all(answer.line().as_bytes())
        .and_then(|_| out.flush())
        .map_err(|error| format!("The answer could not be sent: {error}"))
}

/// A screen reader is running: Windows says so with a system flag; on Linux, Orca is running.
/// Qt's link to the accessibility bus is no sign: ordinary desktops turn it on without one.
fn screen_reader() -> bool {
    linxterm_core::agent_prompt::screen_reader_running()
}

impl qobject::SessionManager {
    pub fn prompt_action(&self, command: &QString, payload: &QString) -> QString {
        let outcome = (|| -> Result<Value, String> {
            if !prompt_mode() {
                return Err("This is not the approval window.".into());
            }
            let a: Value = serde_json::from_str(&payload.to_string()).unwrap_or(json!({}));
            match command.to_string().as_str() {
                "state" => {
                    let mut held = state().lock().map_err(|_| "The approval window failed.")?;
                    // A request no one answered in time is refused by the adapter; it leaves here too.
                    held.pending.retain(|p| {
                        p.arrived.elapsed().as_millis() < u128::from(p.request.wait_ms)
                    });
                    let pending: Vec<Value> = held
                        .pending
                        .iter()
                        .map(|p| {
                            let left = u128::from(p.request.wait_ms)
                                .saturating_sub(p.arrived.elapsed().as_millis());
                            let mut v = serde_json::to_value(&p.request).unwrap_or(Value::Null);
                            v["seconds_left"] = json!((left / 1000) as u64);
                            v
                        })
                        .collect();
                    Ok(
                        json!({"pending":pending,"ended":held.ended,"approving_all":held.approving_all,"agent":held.agent,"screen_reader":screen_reader()}),
                    )
                }
                "answer" => {
                    let id = a["id"].as_u64().ok_or("Choose a request.")?;
                    let allow = a["allow"].as_bool().ok_or("Choose allow or deny.")?;
                    let mut held = state().lock().map_err(|_| "The approval window failed.")?;
                    let Some(at) = held.pending.iter().position(|p| p.request.id == id) else {
                        return Err("That request is no longer waiting.".into());
                    };
                    let near_block = held.pending[at].request.near_block;
                    let approve_all =
                        allow && a["approve_all"].as_bool() == Some(true) && !near_block;
                    send(&Answer {
                        id,
                        allow,
                        approve_all,
                        ..Answer::default()
                    })?;
                    held.pending.remove(at);
                    if approve_all {
                        held.approving_all = true;
                    }
                    Ok(json!({"answered":id}))
                }
                // The window was closed: everything waiting in it is refused, and Approve all ends.
                "deny_all" => {
                    let mut held = state().lock().map_err(|_| "The approval window failed.")?;
                    for pending in held.pending.drain(..) {
                        send(&Answer {
                            id: pending.request.id,
                            ..Answer::default()
                        })?;
                    }
                    if std::mem::take(&mut held.approving_all) {
                        send(&Answer {
                            stop_all: true,
                            ..Answer::default()
                        })?;
                    }
                    Ok(json!({}))
                }
                "stop_all" => {
                    let mut held = state().lock().map_err(|_| "The approval window failed.")?;
                    send(&Answer {
                        stop_all: true,
                        ..Answer::default()
                    })?;
                    held.approving_all = false;
                    Ok(json!({}))
                }
                _ => Err("Unknown approval window action.".into()),
            }
        })();
        QString::from(
            &match outcome {
                Ok(value) => json!({"ok":true,"value":value}),
                Err(error) => json!({"ok":false,"error":error}),
            }
            .to_string(),
        )
    }
}
