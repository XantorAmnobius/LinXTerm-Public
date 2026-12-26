//! Asking a person without the LinXTerm window: this adapter starts the LinXTerm
//! program as a small approval window and talks to it over that program's standard input and output.
//! Those two pipes belong to this process and that window alone, so an agent has nothing it could
//! answer through.
use linxterm_core::agent_prompt::{self, Answer, Request};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// What the window has said, gathered by the thread that reads it.
#[derive(Default)]
struct Heard {
    answers: BTreeMap<u64, Answer>,
    /// The person ended Approve all in the window.
    stop_all: bool,
    /// The window ended or its line could not be read: what it had not answered is refused.
    ended: bool,
}

struct Window {
    child: Child,
    input: ChildStdin,
    heard: Arc<Mutex<Heard>>,
}

impl Drop for Window {
    fn drop(&mut self) {
        // Closing its input ends the window; it is not left behind if it does not.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Waiting {
    deadline: Instant,
    near_block: bool,
    /// The window that was asked; a request outlives a window only as refused.
    window: u64,
}

/// The answer to a request, as `check_approval` reports it.
pub(super) enum State {
    Waiting,
    Approved,
    Denied(String),
}

#[derive(Default)]
pub(super) struct Prompt {
    window: Option<Window>,
    windows_started: u64,
    waiting: BTreeMap<u64, Waiting>,
    /// From the window's Approve All button, until this adapter ends.
    approve_all: bool,
    pub(super) agent: String,
}

/// The LinXTerm program beside this adapter: `LinXTerm` in a package, `linxterm` in a build.
fn program() -> Result<PathBuf, String> {
    let adapter = std::env::current_exe()
        .map_err(|_| "Cannot locate the adapter, so the approval window cannot be started.")?;
    let folder = adapter
        .parent()
        .ok_or("Cannot locate the adapter's folder.")?;
    ["LinXTerm", "linxterm"]
        .iter()
        .map(|name| folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .find(|path| path.is_file())
        .ok_or_else(|| "The LinXTerm program is not beside this adapter, so the approval window cannot be started.".into())
}

fn wait_ms() -> u64 {
    agent_prompt::WAIT_MS
}

impl Prompt {
    fn start_window(&mut self) -> Result<(), String> {
        if let Some(window) = &mut self.window {
            let gone = window.heard.lock().map_or(true, |h| h.ended)
                || window.child.try_wait().ok().flatten().is_some();
            if !gone {
                return Ok(());
            }
            self.window = None;
        }
        let mut command = Command::new(program()?);
        command.arg("--approval-prompt");
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command
            .spawn()
            .map_err(|error| format!("The approval window could not be started: {error}"))?;
        let input = child
            .stdin
            .take()
            .ok_or("The approval window has no input.")?;
        let output = child
            .stdout
            .take()
            .ok_or("The approval window has no output.")?;
        let heard = Arc::new(Mutex::new(Heard::default()));
        let gathered = heard.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(output);
            loop {
                let mut line = String::new();
                let read = (&mut reader)
                    .take(agent_prompt::MOST_LINE_BYTES as u64)
                    .read_line(&mut line);
                let ended = matches!(read, Ok(0) | Err(_));
                let Ok(mut heard) = gathered.lock() else {
                    return;
                };
                if ended {
                    heard.ended = true;
                    return;
                }
                // Anything else the program writes is not an answer, and is passed over.
                match Answer::read(&line) {
                    Ok(answer) if answer.stop_all => heard.stop_all = true,
                    Ok(answer) => {
                        heard.answers.entry(answer.id).or_insert(answer);
                    }
                    Err(_) => {}
                }
            }
        });
        self.windows_started += 1;
        self.window = Some(Window {
            child,
            input,
            heard,
        });
        Ok(())
    }

    /// Whether Approve All from the window covers this. It ends when the person stops it in the
    /// window, or when the window is gone.
    pub(super) fn approves_all(&mut self, near_block: bool) -> bool {
        if self.approve_all {
            let still = self.window.as_ref().is_some_and(|window| {
                window.heard.lock().is_ok_and(|mut heard| {
                    let stopped = std::mem::take(&mut heard.stop_all);
                    !stopped && !heard.ended
                })
            });
            if !still {
                self.approve_all = false;
            }
        }
        self.approve_all && !near_block
    }

    /// Shows a request in the window, starting it if needed. The request number is chosen here.
    pub(super) fn ask(
        &mut self,
        id: u64,
        tab: &str,
        host: &str,
        action: &str,
        reason: &str,
        near_block: bool,
    ) -> Result<(), String> {
        if !agent_prompt::desktop_available() {
            return Err(format!("This needs approval, and no LinXTerm window or desktop is available to ask on. {reason}"));
        }
        self.start_window()?;
        let wait = wait_ms();
        let line =
            Request::new(id, &self.agent, tab, host, action, reason, near_block, wait).line();
        let window = self
            .window
            .as_mut()
            .ok_or("The approval window is not open.")?;
        if let Err(error) = window
            .input
            .write_all(line.as_bytes())
            .and_then(|_| window.input.flush())
        {
            self.window = None;
            return Err(format!(
                "This needs approval, and the approval window could not be reached: {error}. {reason}"
            ));
        }
        self.waiting.insert(
            id,
            Waiting {
                deadline: Instant::now() + Duration::from_millis(wait),
                near_block,
                window: self.windows_started,
            },
        );
        Ok(())
    }

    pub(super) fn holds(&self, id: u64) -> bool {
        self.waiting.contains_key(&id)
    }

    /// The answer so far. A final answer is given once; the request is then forgotten.
    pub(super) fn state(&mut self, id: u64) -> Option<State> {
        let (deadline, near_block, asked) = self
            .waiting
            .get(&id)
            .map(|w| (w.deadline, w.near_block, w.window))?;
        let current = asked == self.windows_started;
        let (answer, ended) = match (&self.window, current) {
            (Some(window), true) => {
                let mut heard = window.heard.lock().ok()?;
                (heard.answers.remove(&id), heard.ended)
            }
            _ => (None, true),
        };
        let state = match answer {
            Some(answer) if answer.allow => {
                if answer.approve_all && !near_block {
                    self.approve_all = true;
                }
                State::Approved
            }
            Some(_) => State::Denied("denied by a person".into()),
            None if ended => State::Denied("the approval window was closed".into()),
            None if Instant::now() >= deadline => State::Denied("no one answered in time".into()),
            None => return Some(State::Waiting),
        };
        self.waiting.remove(&id);
        Some(state)
    }
}
