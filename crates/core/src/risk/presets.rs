//! Risk meter presets: named levels, and how much each kind of command counts.
//!
//! "Standard" uses the levels a person set before presets existed, so nothing changes until a
//! preset is chosen. The other built-in presets are fixed; a person copies one to change it. A
//! preset can be chosen for everything, for a folder of saved sessions or for one saved session.
//!
//! A weight below 100% lowers a line by at most [`MOST_LOWERED`] points and never touches a line at
//! [`NEVER_LOWERED`] or more, nor the chains of steps across lines: a preset can make routine work
//! quieter, but it cannot talk the meter out of something serious.
use super::Area;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const STANDARD: &str = "standard";
/// The most a weight below 100% takes off a line.
pub const MOST_LOWERED: f32 = 25.0;
/// Lines at this score or more are never lowered by a preset.
pub const NEVER_LOWERED: f32 = 90.0;
pub const LEAST_WEIGHT: u16 = 50;
pub const MOST_WEIGHT: u16 = 150;
const MOST_OWN: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub warn: u8,
    pub hold: u8,
    pub lock: u8,
    pub half_life_seconds: u32,
    /// How much each kind of command counts, in percent; kinds not named count 100%.
    pub weights: BTreeMap<Area, u16>,
    /// The preset this one was copied from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            warn: 40,
            hold: 70,
            lock: 90,
            half_life_seconds: 300,
            weights: BTreeMap::new(),
            based_on: None,
        }
    }
}

impl Preset {
    pub fn weight(&self, area: Area) -> f32 {
        f32::from(*self.weights.get(&area).unwrap_or(&100)) / 100.0
    }
    /// A line's score with the weight of the kinds of command it does: the highest of them, so a
    /// line that is partly routine and partly not is weighed as the part that is not.
    pub fn weigh(&self, score: f32, areas: &[Area]) -> f32 {
        let Some(weight) = areas.iter().map(|a| self.weight(*a)).reduce(f32::max) else {
            return score;
        };
        if weight >= 1.0 {
            (score * weight).min(100.0)
        } else if score >= NEVER_LOWERED {
            score
        } else {
            (score * weight).max(score - MOST_LOWERED)
        }
    }
    pub fn validate_levels(&self) -> Result<(), String> {
        if !(self.warn >= 5 && self.warn < self.hold && self.hold < self.lock && self.lock <= 100) {
            return Err(format!(
                "“{}”: the levels must rise: warn below ask, ask below lock, lock at most 100%.",
                self.name
            ));
        }
        if !(30..=86_400).contains(&self.half_life_seconds) {
            return Err(format!(
                "“{}”: the meter must halve in 30 seconds to a day.",
                self.name
            ));
        }
        if let Some((area, weight)) = self
            .weights
            .iter()
            .find(|(_, w)| !(LEAST_WEIGHT..=MOST_WEIGHT).contains(*w))
        {
            return Err(format!(
                "“{}”: {} counts {weight}%; weights go from {LEAST_WEIGHT}% to {MOST_WEIGHT}%.",
                self.name,
                area.label()
            ));
        }
        Ok(())
    }
    fn validate_own(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 40
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok {
            return Err(
                "A preset needs a short identifier of small letters, digits and dashes.".into(),
            );
        }
        if builtin_ids().contains(&self.id.as_str()) {
            return Err(format!("“{}” is a built-in preset's identifier.", self.id));
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("A preset needs a name of at most 60 characters.".into());
        }
        if self.description.chars().count() > 400 || self.description.contains('\0') {
            return Err(format!("“{name}”: the description is too long."));
        }
        self.validate_levels()
    }
}

fn weights(list: &[(Area, u16)]) -> BTreeMap<Area, u16> {
    list.iter().copied().collect()
}

pub fn builtin_ids() -> [&'static str; 6] {
    [
        STANDARD,
        "paranoid",
        "easy-going",
        "technical",
        "administrator",
        "security-admin",
    ]
}

/// The built-in presets, with Standard taking the levels a person set.
pub fn builtins(levels: (u8, u8, u8, u32)) -> Vec<Preset> {
    use Area::*;
    let (warn, hold, lock, half) = levels;
    let preset = |id: &str, name: &str, description: &str| Preset {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        ..Preset::default()
    };
    vec![
        Preset {
            warn,
            hold,
            lock,
            half_life_seconds: half,
            ..preset(
                STANDARD,
                "Standard",
                "The levels you set, with every kind of command counting as it scores.",
            )
        },
        Preset {
            warn: 25,
            hold: 45,
            lock: 70,
            half_life_seconds: 900,
            weights: weights(&[
                (Files, 120),
                (Delete, 120),
                (Services, 120),
                (Software, 120),
                (Download, 120),
                (Upload, 120),
                (RunCode, 120),
                (Accounts, 120),
                (Security, 120),
                (Persistence, 120),
                (Traces, 120),
                (System, 120),
                (Secrets, 120),
                (Database, 120),
            ]),
            ..preset(
                "paranoid",
                "Paranoid",
                "Asks you early and locks soon, every change counts more, and the meter falls back slowly.",
            )
        },
        Preset {
            warn: 55,
            hold: 80,
            lock: 95,
            half_life_seconds: 180,
            weights: weights(&[(Files, 85), (Software, 85), (Services, 90)]),
            ..preset(
                "easy-going",
                "Easy going",
                "Warns late and calms down quickly, for agents you trust on test systems. Serious steps still ask you.",
            )
        },
        Preset {
            weights: weights(&[
                (Software, 70),
                (Services, 75),
                (Files, 85),
                (Download, 85),
                (Security, 115),
                (Accounts, 110),
            ]),
            ..preset(
                "technical",
                "Technical",
                "Installing software, services and editing files count less; protections and accounts count more.",
            )
        },
        Preset {
            weights: weights(&[
                (Accounts, 70),
                (Services, 80),
                (Software, 80),
                (System, 85),
                (Persistence, 90),
                (Upload, 115),
                (Secrets, 115),
                (Traces, 110),
            ]),
            ..preset(
                "administrator",
                "Administrator",
                "Users, permissions, services, software and scheduled jobs count less; sending data out, secrets and removing traces count more.",
            )
        },
        Preset {
            weights: weights(&[
                (Security, 70),
                (Traces, 75),
                (Accounts, 85),
                (Download, 115),
                (RunCode, 115),
                (Upload, 110),
            ]),
            ..preset(
                "security-admin",
                "Security admin",
                "Firewalls, auditing, logs and accounts count less; downloads, running unknown code and sending data out count more.",
            )
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Session,
    Folder,
}

/// A preset chosen for a saved session or a folder of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub kind: PlaceKind,
    /// A saved session's identifier, or a folder's path such as "Work/Web".
    pub target: String,
    pub preset: String,
}

/// Where a tab's session is saved, as far as the window knows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub session: Option<String>,
    pub folder: String,
}

fn within(folder: &str, parent: &str) -> bool {
    let folder = folder.trim_matches('/');
    let parent = parent.trim_matches('/');
    !parent.is_empty() && (folder == parent || folder.starts_with(&format!("{parent}/")))
}

/// Which assignment applies to a place: its session first, then the deepest folder holding it.
pub fn assigned<'a>(assignments: &'a [Assignment], place: &Place) -> Option<&'a Assignment> {
    if let Some(session) = &place.session {
        if let Some(a) = assignments
            .iter()
            .find(|a| a.kind == PlaceKind::Session && &a.target == session)
        {
            return Some(a);
        }
    }
    assignments
        .iter()
        .filter(|a| a.kind == PlaceKind::Folder && within(&place.folder, &a.target))
        .max_by_key(|a| a.target.trim_matches('/').len())
}

pub fn validate(own: &[Preset], assignments: &[Assignment], default: &str) -> Result<(), String> {
    if own.len() > MOST_OWN {
        return Err(format!("Keep at most {MOST_OWN} presets of your own."));
    }
    let mut ids = std::collections::BTreeSet::new();
    for preset in own {
        preset.validate_own()?;
        if !ids.insert(preset.id.as_str()) {
            return Err(format!("Two presets are called “{}”.", preset.id));
        }
    }
    let known = |id: &str| builtin_ids().contains(&id) || ids.contains(id);
    if !known(default) {
        return Err(format!(
            "There is no preset “{default}” to use for every session."
        ));
    }
    let mut places = std::collections::BTreeSet::new();
    for a in assignments {
        if !known(&a.preset) {
            return Err(format!("There is no preset “{}”.", a.preset));
        }
        let target = a.target.trim();
        if target.is_empty() || target.len() > 400 || target.chars().any(char::is_control) {
            return Err("A preset is chosen for a session or folder with no name.".into());
        }
        if !places.insert((a.kind as u8, target.trim_matches('/').to_string())) {
            return Err(format!("“{target}” has two presets."));
        }
    }
    Ok(())
}
