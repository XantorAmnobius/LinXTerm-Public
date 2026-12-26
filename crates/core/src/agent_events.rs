//! Changes agents follow in the common event feed: a VPN's phase, a browser
//! download's stage, a report's run and the window's arrangement. The window reports what it has
//! now; this keeps what it had before and returns one event for each thing that changed or went.
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// One thing followed, as it stands now: its kind ("vpn", "download"…), its id, a short state
/// that decides whether it changed, and the event agents are given when it does.
pub struct Now {
    pub kind: &'static str,
    pub id: String,
    pub state: String,
    pub event: Value,
}

#[derive(Default)]
pub struct Watched {
    states: BTreeMap<(&'static str, String), String>,
}

impl Watched {
    /// The events for what changed among `kinds` since the last look. Something of one of those
    /// kinds that is no longer there ends with `{"event": kind, "id": id, "state": "gone"}`.
    pub fn changes(&mut self, kinds: &[&'static str], now: Vec<Now>) -> Vec<Value> {
        let mut events = Vec::new();
        let mut seen = BTreeMap::new();
        for item in now {
            let key = (item.kind, item.id);
            if self.states.get(&key) != Some(&item.state) {
                events.push(item.event);
            }
            seen.insert(key, item.state);
        }
        let gone: Vec<_> = self
            .states
            .keys()
            .filter(|key| kinds.contains(&key.0) && !seen.contains_key(*key))
            .cloned()
            .collect();
        for key in gone {
            self.states.remove(&key);
            events.push(json!({"event": key.0, "id": key.1, "state": "gone"}));
        }
        self.states.extend(seen);
        events
    }

    /// Forgets everything, so the next look reports what is there as new.
    pub fn clear(&mut self) {
        self.states.clear();
    }
}

/// A short summary of the window's arrangement for the event feed: the full arrangement is read
/// with read_gui_workspace. None when the arrangement is not an object with windows.
pub fn arrangement_summary(arrangement: &Value) -> Option<Value> {
    let windows = arrangement["windows"].as_array()?;
    let tabs: usize = windows
        .iter()
        .map(|w| w["tabs"].as_array().map_or(0, Vec::len))
        .sum();
    let groups: usize = windows
        .iter()
        .map(|w| w["groups"].as_array().map_or(0, Vec::len))
        .sum();
    Some(
        json!({"event":"arrangement","windows":windows.len(),"tabs":tabs,"groups":groups,
        "multi_exec":arrangement["multi_exec"]["on"] == true}),
    )
}
