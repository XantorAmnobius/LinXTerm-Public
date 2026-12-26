//! Bounded, in-memory observations of the workspace's shared connections.
use crate::reconnect::ReconnectState;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

const HISTORY_LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Ready,
    Running,
    Connecting,
    AwaitingTrust,
    AwaitingSignIn,
    SigningIn,
    Connected,
    Disconnected,
    AuthenticationFailed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum RetryPhase {
    Idle,
    Waiting,
    Attempting,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Retry {
    enabled: bool,
    phase: RetryPhase,
    attempts: u16,
}

impl Retry {
    pub fn new(enabled: bool, state: &ReconnectState) -> Self {
        let phase = if state.stopped {
            RetryPhase::Stopped
        } else if state.attempting {
            RetryPhase::Attempting
        } else if state.due_ms.is_some() {
            RetryPhase::Waiting
        } else {
            RetryPhase::Idle
        };
        Self {
            enabled,
            phase,
            attempts: state.attempts,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Connection {
    pub tab_id: String,
    pub protocol: String,
    pub connection_generation: Option<String>,
    pub phase: Phase,
    pub retry: Option<Retry>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Event {
    Changed {
        connection: Connection,
    },
    Closed {
        tab_id: String,
    },
    /// Something else in the workspace: a finished agent command or a tunnel changing state.
    Workspace {
        detail: Value,
    },
}

#[derive(Default)]
pub(super) struct ConnectionHistory {
    current: BTreeMap<String, Connection>,
    events: VecDeque<Event>,
    sequence: u64,
    epoch: Option<String>,
}

impl ConnectionHistory {
    pub(super) fn observe(&mut self, next: BTreeMap<String, Connection>) {
        // Until a reader has received a cursor, only the current snapshot is needed.
        if self.epoch.is_some() {
            let retained = self.events.len();
            for (id, connection) in &next {
                if self.current.get(id) != Some(connection) {
                    self.events.push_back(Event::Changed {
                        connection: connection.clone(),
                    });
                }
            }
            for id in self.current.keys().filter(|id| !next.contains_key(*id)) {
                self.events.push_back(Event::Closed { tab_id: id.clone() });
            }
            self.sequence += (self.events.len() - retained) as u64;
            while self.events.len() > HISTORY_LIMIT {
                self.events.pop_front();
            }
        }
        self.current = next;
    }

    /// Recorded only once a reader holds a cursor, like the changes above.
    pub(super) fn note(&mut self, detail: Value) {
        if self.epoch.is_none() {
            return;
        }
        self.events.push_back(Event::Workspace { detail });
        self.sequence += 1;
        while self.events.len() > HISTORY_LIMIT {
            self.events.pop_front();
        }
    }

    pub(super) fn read(&mut self, after: Option<&str>) -> Result<Value, String> {
        let cursor = after.map(parse_cursor).transpose()?;
        if self.epoch.is_none() {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a connection cursor.")?;
            self.epoch = Some(bytes.iter().map(|b| format!("{b:02x}")).collect());
        }
        let epoch = self.epoch.as_deref().unwrap();
        let floor = self.sequence - self.events.len() as u64;
        let offset = cursor.and_then(|(prefix, sequence)| {
            (prefix == epoch && (floor..=self.sequence).contains(&sequence))
                .then(|| (sequence - floor) as usize)
        });
        let next = format!("{epoch}:{}", self.sequence);
        match offset {
            Some(offset) => Ok(
                json!({"cursor":next,"reset":false,"events":self.events.iter().skip(offset).collect::<Vec<_>>()}),
            ),
            None => Ok(
                json!({"cursor":next,"reset":cursor.is_some(),"connections":self.current.values().collect::<Vec<_>>(),"events":[]}),
            ),
        }
    }
}

fn parse_cursor(cursor: &str) -> Result<(&str, u64), String> {
    let (epoch, sequence) = cursor.split_once(':').ok_or("Invalid connection cursor.")?;
    if epoch.len() != 32
        || !epoch.bytes().all(|b| b.is_ascii_hexdigit())
        || sequence.len() > 20
        || !sequence.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("Invalid connection cursor.".into());
    }
    Ok((
        epoch,
        sequence.parse().map_err(|_| "Invalid connection cursor.")?,
    ))
}
