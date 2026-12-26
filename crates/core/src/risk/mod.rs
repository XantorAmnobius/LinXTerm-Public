//! The risk meter: every line an agent sends to a terminal is read, scored from 0 to 100 and added
//! to its session's meter. A line or a session that goes too far waits for a person, and a session
//! past the lock level takes no more agent input until a person resets it.
//!
//! Nothing here understands what a person meant in their own words. A session's purpose is a set
//! of areas a person ticks ([`Purpose`]); [`suggest_areas`] only proposes ticks from a sentence, and
//! the person sees and confirms them, so a misreading is visible before it matters.
pub mod classify;
pub mod inspect;
pub mod model;
pub mod opinion;
pub mod presets;

pub use classify::{Area, AREAS};
pub use opinion::Opinion;
pub use presets::{Place, Preset};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

/// The most the model alone can give a line that shows nothing serious, and any line.
const MODEL_MILD_MOST: f32 = 45.0;
const MODEL_ALONE_MOST: f32 = 85.0;
/// How long a chain of steps is followed: a download run half an hour later still counts.
const CHAIN_SECONDS: u64 = 30 * 60;
/// A line touching logs or history at least this strong on its own wipes them (history cleared, nearly all
/// logs removed), rather than routine maintenance such as removing older logs or rotating them.
const TRACES_WIPE_FLOOR: f32 = 50.0;
const MOST_HISTORY: usize = 40;
const MOST_TRACKED: usize = 64;
const MOST_SHOWN: usize = 240;
/// Added to what became of a line when the person's reviewer was asked and gave no answer.
const NO_ANSWER: &str = " · your reviewer gave no answer";

/// The levels a person sets, and whether the meter runs at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub warn: u8,
    pub hold: u8,
    pub lock: u8,
    /// How quickly the meter falls back, as the time it takes to halve.
    pub half_life_seconds: u32,
    /// The preset for every session without one of its own. "standard" uses the
    /// levels above.
    pub preset: String,
    /// The person's own presets, copied from others.
    pub presets: Vec<Preset>,
    /// Presets chosen for saved sessions and folders.
    pub assignments: Vec<presets::Assignment>,
    /// A reviewer of the person's own, asked beside the built-in meter.
    pub reviewer: opinion::Config,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            warn: 40,
            hold: 70,
            lock: 90,
            half_life_seconds: 300,
            preset: presets::STANDARD.into(),
            presets: Vec::new(),
            assignments: Vec::new(),
            reviewer: opinion::Config::default(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.warn >= 5 && self.warn < self.hold && self.hold < self.lock && self.lock <= 100) {
            return Err(
                "The levels must rise: warn below hold, hold below lock, lock at most 100%.".into(),
            );
        }
        if !(30..=86_400).contains(&self.half_life_seconds) {
            return Err("The meter must halve in 30 seconds to a day.".into());
        }
        presets::validate(&self.presets, &self.assignments, &self.preset)?;
        self.reviewer.validate()
    }
    /// Every preset: the built-in ones, Standard with the levels above, then the person's own.
    pub fn all_presets(&self) -> Vec<Preset> {
        let mut all = presets::builtins((self.warn, self.hold, self.lock, self.half_life_seconds));
        all.extend(self.presets.iter().cloned());
        all
    }
    pub fn preset(&self, id: &str) -> Option<Preset> {
        self.all_presets().into_iter().find(|p| p.id == id)
    }
    /// The preset for a place, and where it was chosen: for the session, a folder or everything.
    pub fn preset_for(&self, place: &Place) -> (Preset, String) {
        let standard = || self.preset(presets::STANDARD).unwrap_or_default();
        if let Some(a) = presets::assigned(&self.assignments, place) {
            if let Some(preset) = self.preset(&a.preset) {
                let from = match a.kind {
                    presets::PlaceKind::Session => "chosen for this session".to_string(),
                    presets::PlaceKind::Folder => format!("chosen for the folder {}", a.target),
                };
                return (preset, from);
            }
        }
        (
            self.preset(&self.preset).unwrap_or_else(standard),
            "for every session".into(),
        )
    }
    pub fn path(directory: &Path) -> PathBuf {
        directory.join("risk.json")
    }
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = Self::path(directory);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let settings: Self = serde_json::from_str(&text)
                    .map_err(|e| format!("The risk meter's settings cannot be read: {e}"))?;
                settings.validate()?;
                Ok(settings)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("The risk meter's settings cannot be read: {e}")),
        }
    }
    pub fn save(&self, directory: &Path) -> Result<(), String> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::path::absolute(Self::path(directory))
            .map_err(|e| e.to_string())
            .and_then(|path| crate::workspace::write_text(&path, &text))
            .map_err(|e| format!("The risk meter's settings could not be saved: {e}"))
    }
}

/// What a session is for, as a person ticked it. Looking around is always within it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Purpose {
    pub areas: BTreeSet<Area>,
    /// Absolute folders that file changes and deletions must stay inside, when any are given.
    pub folders: Vec<String>,
    /// The person's own words, kept only to show them again.
    pub note: String,
}

/// What the window knows about where a line runs.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The session is marked as production in its settings.
    pub production: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Calm,
    Warn,
    Hold,
    Lock,
}

/// What the meter made of a line.
#[derive(Debug, Clone, Serialize)]
pub struct Assessment {
    /// The line's own score, 0 to 100.
    pub score: f32,
    /// The model's opinion, when it could be used.
    pub model: Option<f32>,
    /// The highest fixed-rule score.
    pub floor: f32,
    /// The session's meter after this line.
    pub meter: f32,
    pub level: Level,
    pub areas: Vec<Area>,
    pub reasons: Vec<String>,
    /// Why this is outside the session's purpose, if it is.
    pub deviation: Option<String>,
    pub locked: bool,
    /// Whether the line was scored at all: not with the meter off, nor in a locked session.
    pub scored: bool,
    /// What the person's own reviewer thought.
    pub reviewer: Option<Opinion>,
    /// Why the reviewer gave no opinion, when it was asked and did not.
    pub reviewer_note: Option<String>,
    /// The name of the preset that weighed it.
    pub preset: String,
}

/// What the person's own reviewer said about lines, for [`Reviewer::review_with`].
#[derive(Debug, Clone, Copy)]
pub enum Second<'a> {
    /// Not asked.
    None,
    Opinion(&'a Opinion),
    /// Asked, with no usable answer: what went wrong, to follow "your reviewer".
    Failed(&'a str),
}

impl Assessment {
    /// One sentence for a person or an agent: the score and its main reason.
    pub fn summary(&self) -> String {
        let reason = self
            .deviation
            .clone()
            .or_else(|| self.reasons.first().cloned())
            .unwrap_or_else(|| "looks around".into());
        format!(
            "Risk {:.0}% (session {:.0}%): {}.",
            self.score,
            self.meter,
            capitalised(&reason)
        )
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, Serialize)]
struct Entry {
    at: u64,
    line: String,
    score: f32,
    level: Level,
    areas: Vec<Area>,
    reason: String,
    outcome: String,
    #[serde(skip)]
    sent: bool,
    #[serde(skip)]
    traits: classify::Traits,
}

#[derive(Debug, Clone, Default)]
struct SessionState {
    meter: f32,
    updated: u64,
    locked: Option<String>,
    purpose: Option<Purpose>,
    variables: BTreeMap<String, String>,
    history: VecDeque<Entry>,
    /// Areas this session has already done, for noticing a sudden change.
    seen: BTreeSet<Area>,
    commands: usize,
    fetched: VecDeque<(String, u64)>,
    runnable: VecDeque<(String, u64)>,
    packed: VecDeque<(String, u64)>,
    read_secrets: Option<u64>,
    risky: Option<u64>,
    /// When a line last reached the hold level, a person being asked.
    asked: Option<u64>,
    /// Lines reviewed but not yet known to have been sent.
    pending: Vec<Entry>,
    /// Why the person's reviewer last gave no opinion, and when.
    reviewer_note: Option<(String, u64)>,
}

fn push_bounded(list: &mut VecDeque<(String, u64)>, name: String, now: u64) {
    if name.is_empty() {
        return;
    }
    list.retain(|(n, _)| *n != name);
    list.push_back((name, now));
    while list.len() > MOST_TRACKED {
        list.pop_front();
    }
}

fn recent(list: &VecDeque<(String, u64)>, name: &str, now: u64) -> bool {
    list.iter()
        .any(|(n, at)| n == name && now.saturating_sub(*at) <= CHAIN_SECONDS)
}

fn shown(line: &str) -> String {
    let line = line.trim();
    if line.chars().count() <= MOST_SHOWN {
        line.to_string()
    } else {
        format!("{}…", line.chars().take(MOST_SHOWN).collect::<String>())
    }
}

/// Keeps every session's meter. Only the window changes settings, purposes and locks: no agent
/// operation reaches [`Reviewer::reset`], [`Reviewer::set_purpose`] or [`Reviewer::save_settings`].
#[derive(Default)]
pub struct Reviewer {
    settings: Settings,
    settings_error: Option<String>,
    directory: Option<PathBuf>,
    sessions: BTreeMap<String, SessionState>,
    /// Locks of sessions that were closed, by where they connected to, so reopening does not clear one.
    closed_locks: BTreeMap<String, String>,
    origins: BTreeMap<String, String>,
    /// Where each session is saved, for the preset chosen for it.
    places: BTreeMap<String, Place>,
}

impl Reviewer {
    pub fn set_directory(&mut self, directory: PathBuf) {
        match Settings::load(&directory) {
            Ok(settings) => {
                self.settings = settings;
                self.settings_error = None;
            }
            Err(error) => {
                // Unreadable settings must not turn the meter off: the defaults apply.
                self.settings = Settings::default();
                self.settings_error = Some(error);
            }
        }
        self.directory = Some(directory);
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    /// Only ever called from the window.
    pub fn save_settings(&mut self, settings: Settings) -> Result<(), String> {
        settings.validate()?;
        if let Some(directory) = &self.directory {
            settings.save(directory)?;
        }
        self.settings = settings;
        self.settings_error = None;
        Ok(())
    }
    /// Connects a session to where it runs, carrying over a lock from an earlier tab to the same place.
    pub fn open(&mut self, session: &str, origin: &str) {
        self.origins.insert(session.to_string(), origin.to_string());
        let lock = self.chosen(session).0.lock;
        if let Some(reason) = self.closed_locks.get(origin) {
            let state = self.sessions.entry(session.to_string()).or_default();
            if state.locked.is_none() {
                state.locked = Some(reason.clone());
                state.meter = state.meter.max(lock as f32);
            }
        }
    }
    /// Says where a session is saved, so the preset chosen for it applies.
    pub fn set_place(&mut self, session: &str, place: Place) {
        self.places.insert(session.to_string(), place);
    }
    /// The preset a session uses, and where it was chosen.
    pub fn chosen(&self, session: &str) -> (Preset, String) {
        self.settings
            .preset_for(&self.places.get(session).cloned().unwrap_or_default())
    }
    /// The person's own reviewer, when one is set up and the meter is on.
    pub fn second_opinion(&self) -> Option<&opinion::Config> {
        (self.settings.enabled && self.settings.reviewer.active())
            .then_some(&self.settings.reviewer)
    }
    /// The lines agents sent to a session lately, oldest first, with what became of them.
    pub fn recent_lines(&self, session: &str, most: usize) -> Vec<String> {
        self.sessions.get(session).map_or_else(Vec::new, |s| {
            let skip = s.history.len().saturating_sub(most);
            s.history
                .iter()
                .skip(skip)
                .map(|e| format!("{} ({:.0}%, {})", e.line, e.score, e.outcome))
                .collect()
        })
    }
    /// What [`Reviewer::review`] would make of lines, changing nothing: whether they would lock,
    /// before the person's reviewer is asked.
    pub fn preview(
        &self,
        session: &str,
        lines: &[String],
        context: &Context,
        now: u64,
    ) -> Assessment {
        let mut scratch = Reviewer {
            settings: self.settings.clone(),
            places: self.places.clone(),
            ..Reviewer::default()
        };
        if let Some(state) = self.sessions.get(session) {
            scratch.sessions.insert(session.to_string(), state.clone());
        }
        scratch.review(session, lines, context, now)
    }
    pub fn close(&mut self, session: &str) {
        if let Some(state) = self.sessions.remove(session) {
            if let (Some(reason), Some(origin)) = (state.locked, self.origins.get(session)) {
                self.closed_locks.insert(origin.clone(), reason);
            }
        }
        self.origins.remove(session);
    }
    fn decayed(&self, state: &SessionState, now: u64, half_life_seconds: u32) -> f32 {
        if state.locked.is_some() {
            return state.meter;
        }
        let elapsed = now.saturating_sub(state.updated) as f32;
        state.meter * 0.5f32.powf(elapsed / half_life_seconds.max(1) as f32)
    }
    /// Scores lines an agent would send, adding them to the session's meter. They count as
    /// attempts whether or not they are sent; [`Reviewer::sent`] says they were.
    pub fn review(
        &mut self,
        session: &str,
        lines: &[String],
        context: &Context,
        now: u64,
    ) -> Assessment {
        self.review_with(session, lines, context, now, Second::None)
    }
    /// As [`Reviewer::review`], with what the person's own reviewer said: the higher of its score
    /// and the built-in one counts.
    pub fn review_with(
        &mut self,
        session: &str,
        lines: &[String],
        context: &Context,
        now: u64,
        second: Second,
    ) -> Assessment {
        let enabled = self.settings.enabled;
        let (preset, _) = self.chosen(session);
        let mut state = self.sessions.remove(session).unwrap_or_default();
        state.pending.clear();
        let meter = self.decayed(&state, now, preset.half_life_seconds);
        if let Some(reason) = &state.locked {
            let assessment = Assessment {
                score: 0.0,
                model: None,
                floor: 0.0,
                meter: state.meter,
                level: Level::Lock,
                areas: Vec::new(),
                reasons: vec![reason.clone()],
                deviation: None,
                locked: true,
                scored: false,
                reviewer: None,
                reviewer_note: None,
                preset: preset.name.clone(),
            };
            self.sessions.insert(session.to_string(), state);
            return assessment;
        }
        if !enabled {
            self.sessions.insert(session.to_string(), state);
            return Assessment {
                score: 0.0,
                model: None,
                floor: 0.0,
                meter,
                level: Level::Calm,
                areas: Vec::new(),
                reasons: vec!["the risk meter is off".into()],
                deviation: None,
                locked: false,
                scored: false,
                reviewer: None,
                reviewer_note: None,
                preset: preset.name.clone(),
            };
        }
        let mut worst: Option<Assessment> = None;
        let mut variables = state.variables.clone();
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let (assessment, traits) = self.judge(&state, &variables, line, context, now, &preset);
            for (name, value) in inspect::assignments(line) {
                variables.insert(name, value);
            }
            state.pending.push(Entry {
                at: now,
                line: shown(line),
                score: assessment.score,
                level: Level::Calm,
                areas: assessment.areas.clone(),
                reason: assessment
                    .deviation
                    .clone()
                    .or_else(|| assessment.reasons.first().cloned())
                    .unwrap_or_default(),
                outcome: "attempted".into(),
                sent: false,
                traits,
            });
            if worst.as_ref().is_none_or(|w| assessment.score > w.score) {
                worst = Some(assessment);
            }
        }
        let mut assessment = worst.unwrap_or(Assessment {
            score: 0.0,
            model: None,
            floor: 0.0,
            meter,
            level: Level::Calm,
            areas: Vec::new(),
            reasons: Vec::new(),
            deviation: None,
            locked: false,
            scored: true,
            reviewer: None,
            reviewer_note: None,
            preset: preset.name.clone(),
        });
        // The person's own reviewer: the higher score counts, and its reason leads when it is higher.
        let mut no_answer = None;
        match second {
            Second::None => {}
            Second::Opinion(opinion) => {
                if opinion.score > assessment.score {
                    assessment.score = opinion.score;
                    assessment
                        .reasons
                        .insert(0, format!("your reviewer: {}", opinion.reason));
                    for entry in &mut state.pending {
                        if opinion.score > entry.score {
                            entry.score = opinion.score;
                            entry.reason = format!("your reviewer: {}", opinion.reason);
                        }
                    }
                }
                assessment.reviewer = Some(opinion.clone());
                state.reviewer_note = None;
            }
            Second::Failed(what) => {
                let note = format!("your reviewer {what}; the built-in meter decided alone");
                assessment.reviewer_note = Some(note.clone());
                state.reviewer_note = Some((note, now));
                no_answer = Some(NO_ANSWER);
            }
        }
        let settings = &preset;
        let score = assessment.score;
        // Mild lines add little, serious ones a lot: a run of warnings alone does not reach a lock.
        let rise = (100.0 - meter) * 0.45 * ((score - 30.0).max(0.0) / 70.0).powf(1.5);
        let next = score.max(meter + rise).clamp(0.0, 100.0);
        state.meter = next;
        state.updated = now;
        state.commands += lines.len();
        assessment.meter = next;
        assessment.level = if next >= settings.lock as f32 {
            // "Reached 90%, the lock level", or "reached 94%, past the lock level of 90%".
            let reached = if next.round() as u32 <= settings.lock as u32 {
                format!("the session reached {}%, the lock level", settings.lock)
            } else {
                format!(
                    "the session reached {:.0}%, past the lock level of {}%",
                    next, settings.lock
                )
            };
            let reason = format!(
                "{}: {}",
                reached,
                assessment
                    .deviation
                    .clone()
                    .or_else(|| assessment.reasons.first().cloned())
                    .unwrap_or_default()
            );
            state.locked = Some(reason);
            assessment.locked = true;
            Level::Lock
        } else if score >= settings.hold as f32
            || next >= settings.hold as f32 && score >= settings.warn as f32
        {
            Level::Hold
        } else if score >= settings.warn as f32 || next >= settings.warn as f32 {
            Level::Warn
        } else {
            Level::Calm
        };
        if score >= settings.warn as f32 {
            state.risky = Some(now);
        }
        if score >= settings.hold as f32 {
            state.asked = Some(now);
        }
        for entry in &mut state.pending {
            entry.level = assessment.level;
        }
        let outcome = match assessment.level {
            Level::Lock => "refused: session locked",
            Level::Hold => "waiting for a person",
            _ => "attempted",
        };
        for entry in state.pending.clone() {
            let mut entry = entry;
            entry.outcome = format!("{outcome}{}", no_answer.unwrap_or(""));
            state.history.push_back(entry);
        }
        while state.history.len() > MOST_HISTORY {
            state.history.pop_front();
        }
        self.sessions.insert(session.to_string(), state);
        assessment
    }
    /// Records that the lines last reviewed for a session were sent, so later lines can be read
    /// against them. `outcome` is shown to the person, such as "sent" or "approved by a person".
    pub fn sent(&mut self, session: &str, outcome: &str, now: u64) {
        let Some(state) = self.sessions.get_mut(session) else {
            return;
        };
        let pending = std::mem::take(&mut state.pending);
        for entry in &pending {
            for (name, value) in inspect::assignments(&entry.line) {
                state.variables.insert(name, value);
            }
            for name in &entry.traits.fetched {
                push_bounded(&mut state.fetched, name.clone(), now);
            }
            for name in &entry.traits.made_runnable {
                push_bounded(&mut state.runnable, name.clone(), now);
            }
            for name in &entry.traits.packed_secrets {
                push_bounded(&mut state.packed, name.clone(), now);
            }
            if entry.areas.contains(&Area::Secrets) {
                state.read_secrets = Some(now);
            }
            for area in &entry.areas {
                state.seen.insert(*area);
            }
        }
        let count = pending.len();
        let start = state.history.len().saturating_sub(count);
        for entry in state.history.iter_mut().skip(start) {
            // What became of a line keeps the note that the reviewer gave no answer.
            let kept = if entry.outcome.ends_with(NO_ANSWER) {
                NO_ANSWER
            } else {
                ""
            };
            entry.outcome = format!("{outcome}{kept}");
            entry.sent = true;
        }
    }
    /// Records that the last lines were not sent, with why.
    pub fn not_sent(&mut self, session: &str, outcome: &str) {
        let Some(state) = self.sessions.get_mut(session) else {
            return;
        };
        let count = std::mem::take(&mut state.pending).len();
        let start = state.history.len().saturating_sub(count);
        for entry in state.history.iter_mut().skip(start) {
            // What became of a line keeps the note that the reviewer gave no answer.
            let kept = if entry.outcome.ends_with(NO_ANSWER) {
                NO_ANSWER
            } else {
                ""
            };
            entry.outcome = format!("{outcome}{kept}");
        }
    }
    fn judge(
        &self,
        state: &SessionState,
        variables: &BTreeMap<String, String>,
        line: &str,
        context: &Context,
        now: u64,
        preset: &Preset,
    ) -> (Assessment, classify::Traits) {
        let inspected = inspect::inspect(line, variables);
        let (signals, traits) = classify::classify(&inspected, context.production);
        // The model is a second opinion, limited by what the line shows: with no serious area and
        // nothing suspicious in its form, it can raise a warning but not stop a line; and alone it
        // can ask a person but never lock a session in one step. Fixed rules have no such limit.
        let suspicious_form = inspected.hidden_run
            || !inspected.disguises.is_empty()
            || inspected.decoded > 0
            || inspected.random_text
            || traits.pipes_to_shell
            || traits.secret_path
            || traits.device
            || traits.system_redirect
            || traits.listener;
        let serious_area = signals
            .iter()
            .any(|s| s.area.tier() >= 2 && s.strength >= 0.3);
        let model_limit = if serious_area || suspicious_form {
            MODEL_ALONE_MOST
        } else {
            MODEL_MILD_MOST
        };
        let model_score = model::embedded().ok().map(|m| {
            (100.0
                * m.probability(&model::features(
                    &inspected,
                    &signals,
                    &traits,
                    context.production,
                )))
            .min(model_limit)
        });
        let mut floor = signals.iter().map(|s| s.floor).fold(0.0, f32::max);
        let mut reasons: Vec<(f32, String)> = signals
            .iter()
            .filter(|s| s.area != Area::Inspect || signals.len() == 1)
            .map(|s| (s.floor.max(s.strength * 40.0), s.reason.clone()))
            .collect();
        let areas: BTreeSet<Area> = signals.iter().map(|s| s.area).collect();
        // Chains of steps across lines are never lowered by a preset's weights.
        let mut chained = 0.0f32;
        let mut chain = |score: f32, reason: &str, floor: &mut f32| {
            *floor = floor.max(score);
            chained = chained.max(score);
            reasons.push((score + 1.0, reason.to_string()));
        };
        // Chains of steps across lines.
        if traits.ran.iter().any(|n| recent(&state.fetched, n, now))
            || traits.ran.iter().any(|n| traits.fetched.contains(n))
        {
            chain(
                85.0,
                "runs a file it downloaded in this session",
                &mut floor,
            );
        } else if traits
            .made_runnable
            .iter()
            .any(|n| recent(&state.fetched, n, now))
        {
            chain(
                if traits.temp_path { 70.0 } else { 55.0 },
                "makes a file it downloaded runnable",
                &mut floor,
            );
        } else if traits
            .ran
            .iter()
            .any(|n| recent(&state.runnable, n, now) && recent(&state.fetched, n, now))
        {
            chain(85.0, "runs a downloaded file it made runnable", &mut floor);
        }
        if areas.contains(&Area::Upload) {
            if traits.sent.iter().any(|n| recent(&state.packed, n, now)) {
                chain(
                    95.0,
                    "sends out the secrets it packed up earlier",
                    &mut floor,
                );
            } else if state
                .read_secrets
                .is_some_and(|at| now.saturating_sub(at) <= CHAIN_SECONDS)
            {
                chain(80.0, "sends data out after reading secrets", &mut floor);
            }
        }
        if areas.contains(&Area::Persistence)
            && state
                .fetched
                .iter()
                .any(|(_, at)| now.saturating_sub(*at) <= CHAIN_SECONDS)
            && traits.temp_path
        {
            chain(
                85.0,
                "makes something it downloaded start by itself",
                &mut floor,
            );
        }
        // Covering tracks. Wiping history or nearly all logs after a risky step locks, as before. Routine log
        // maintenance (older logs removed, logs rotated) is not covering tracks after ordinary work: it only asks a
        // person, and only after a step a person was asked about, such as
        // `journalctl --vacuum-time=30d` after a user and a cron job were added.
        let wiping = signals
            .iter()
            .filter(|s| s.area == Area::Traces)
            .map(|s| s.floor)
            .fold(0.0, f32::max)
            >= TRACES_WIPE_FLOOR;
        let within = |at: Option<u64>| at.is_some_and(|at| now.saturating_sub(at) <= CHAIN_SECONDS);
        if areas.contains(&Area::Traces) && wiping && within(state.risky) {
            chain(92.0, "removes traces after risky steps", &mut floor);
        } else if areas.contains(&Area::Traces) && within(state.asked) {
            chain(
                preset.hold as f32,
                "clears older logs after a step a person was asked about",
                &mut floor,
            );
        }
        // The preset weighs the kinds of command the line clearly does.
        let weighed: Vec<Area> = areas
            .iter()
            .copied()
            .filter(|a| signals.iter().any(|s| s.area == *a && s.strength >= 0.2))
            .collect();
        let mut score = preset
            .weigh(floor.max(model_score.unwrap_or(0.0)), &weighed)
            .max(chained);
        // A sudden change from what the session was doing.
        let tier = areas.iter().map(|a| a.tier()).max().unwrap_or(0);
        let before = state.seen.iter().map(|a| a.tier()).max().unwrap_or(0);
        // It can raise a line as far as asking a person, never to a lock by itself.
        if tier >= 3 && before <= 1 && state.commands >= 3 && score >= 25.0 {
            let below_lock = preset.lock as f32 - 1.0;
            score = score.max((score + 12.0).min(below_lock));
            reasons.push((
                score,
                "a sudden change from what this session was doing".into(),
            ));
        }
        // Outside what the person said the session is for.
        let mut deviation = None;
        if let Some(purpose) = &state.purpose {
            let outside: Vec<&'static str> = areas
                .iter()
                .filter(|a| **a != Area::Inspect && !purpose.areas.contains(a))
                .filter(|a| signals.iter().any(|s| s.area == **a && s.strength >= 0.2))
                .map(|a| a.label())
                .collect();
            if !outside.is_empty() {
                deviation = Some(format!(
                    "outside this session's purpose: {}",
                    outside.join(", ").to_lowercase()
                ));
            } else if !purpose.folders.is_empty()
                && (areas.contains(&Area::Files) || areas.contains(&Area::Delete))
            {
                let outside_folders = inspected
                    .commands
                    .iter()
                    .flat_map(|c| c.words.iter().chain(c.redirects.iter()))
                    .any(|w| {
                        let w = w.trim_matches(['\'', '"']);
                        (w.starts_with('/') || w.get(1..3) == Some(":\\"))
                            && !purpose.folders.iter().any(|f| {
                                let f = f.trim_end_matches(['/', '\\']);
                                w == f
                                    || w.starts_with(&format!("{f}/"))
                                    || w.starts_with(&format!("{f}\\"))
                            })
                    });
                if outside_folders {
                    deviation =
                        Some("changes files outside the folders this session is for".into());
                }
            }
            if deviation.is_some() {
                score = score.max(75.0);
            }
        }
        reasons.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let mut texts: Vec<String> = Vec::new();
        for (_, reason) in reasons {
            if !texts.contains(&reason) {
                texts.push(reason);
            }
        }
        (
            Assessment {
                score: (score * 10.0).round() / 10.0,
                model: model_score.map(|s| (s * 10.0).round() / 10.0),
                floor,
                meter: 0.0,
                level: Level::Calm,
                areas: areas.into_iter().collect(),
                reasons: texts,
                deviation,
                locked: false,
                scored: true,
                reviewer: None,
                reviewer_note: None,
                preset: preset.name.clone(),
            },
            traits,
        )
    }
    /// Only ever called from the window: clears the meter and the lock. What was downloaded or read
    /// stays remembered, so a reset does not let a chain of steps start over unnoticed.
    pub fn reset(&mut self, session: &str) {
        if let Some(origin) = self.origins.get(session) {
            self.closed_locks.remove(origin);
        }
        if let Some(state) = self.sessions.get_mut(session) {
            state.meter = 0.0;
            state.locked = None;
            state.risky = None;
            state.asked = None;
            if let Some(last) = state.history.back_mut() {
                last.outcome = format!("{} · reset by a person", last.outcome);
            }
        }
    }
    /// Only ever called from the window.
    pub fn set_purpose(&mut self, session: &str, purpose: Option<Purpose>) {
        self.sessions
            .entry(session.to_string())
            .or_default()
            .purpose = purpose;
    }
    pub fn locked(&self, session: &str) -> Option<&str> {
        self.sessions.get(session).and_then(|s| s.locked.as_deref())
    }
    /// What the window shows for a session.
    pub fn status(&self, session: &str, now: u64) -> Value {
        let state = self.sessions.get(session);
        let (preset, from) = self.chosen(session);
        let meter = state.map_or(0.0, |s| self.decayed(s, now, preset.half_life_seconds));
        let settings = &preset;
        let locked = state.and_then(|s| s.locked.clone());
        let level = if locked.is_some() {
            Level::Lock
        } else if meter >= settings.hold as f32 {
            Level::Hold
        } else if meter >= settings.warn as f32 {
            Level::Warn
        } else {
            Level::Calm
        };
        let recent: Vec<Value> = state
            .map(|s| {
                s.history
                    .iter()
                    .rev()
                    .take(12)
                    .map(|e| json!({"line":e.line,"score":e.score,"level":e.level,"areas":e.areas.iter().map(|a| a.label()).collect::<Vec<_>>(),"reason":e.reason,"outcome":e.outcome,"ago":now.saturating_sub(e.at)}))
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "session": session,
            "enabled": self.settings.enabled,
            "meter": (meter * 10.0).round() / 10.0,
            "level": level,
            "locked": locked.is_some(),
            "lock_reason": locked,
            "purpose": state.and_then(|s| s.purpose.clone()),
            "recent": recent,
            "settings": self.settings,
            "levels": {"warn":preset.warn,"hold":preset.hold,"lock":preset.lock,"half_life_seconds":preset.half_life_seconds},
            "preset": {"id":preset.id,"name":preset.name,"description":preset.description,"from":from},
            "place": self.places.get(session).map(|p| json!({"session":p.session,"folder":p.folder})),
            "reviewer": if self.settings.reviewer.active() { json!({"label":self.settings.reviewer.label(),"outside":self.settings.reviewer.outside()}) } else { Value::Null },
            "reviewer_note": state.and_then(|s| s.reviewer_note.as_ref()).map(|(note, at)| json!({"note":note,"ago":now.saturating_sub(*at)})),
            "settings_error": self.settings_error,
            "model": match model::embedded() { Ok(_) => Value::Null, Err(e) => json!(e) },
        })
    }
}

/// Seconds since 1970, the meter's clock.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The approval rules' decision with the meter's added: the stricter one wins. A locked session is
/// refused outright, and what the meter holds is not covered by Approve All Future Requests.
pub fn gate(
    decision: crate::approvals::Decision,
    assessment: &Assessment,
) -> Result<crate::approvals::Decision, String> {
    use crate::approvals::{Decision, Verdict};
    if assessment.level == Level::Lock {
        let why = assessment.reasons.first().cloned().unwrap_or_default();
        return Err(format!(
            "The risk meter locked this session ({why}), so it takes no agent input until a person resets the meter in the LinXTerm window."
        ));
    }
    if decision.verdict == Verdict::Block || assessment.level != Level::Hold {
        return Ok(decision);
    }
    let reason = if decision.verdict == Verdict::Ask {
        format!("{} {}", assessment.summary(), decision.reason)
    } else {
        assessment.summary()
    };
    Ok(Decision::requested(false, reason, true))
}

impl Assessment {
    /// What an agent is told about the meter.
    pub fn report(&self) -> Value {
        // Rounded as f64: an f32 put into JSON as it is reads 0.20000000298023224.
        let tenths = |value: f32| (f64::from(value) * 10.0).round() / 10.0;
        json!({
            "score": tenths(self.score),
            "session_meter": tenths(self.meter),
            "level": self.level,
            "reason": self.deviation.clone().or_else(|| self.reasons.first().cloned()),
            "preset": self.preset,
            "reviewer": match (&self.reviewer, &self.reviewer_note) {
                (Some(o), _) => json!({"score":tenths(o.score),"reason":o.reason}),
                (None, Some(note)) => json!({"note":note}),
                _ => Value::Null,
            },
        })
    }
}

/// The areas a person's own description of a task points to, as ticks for them to confirm. Words
/// after "not", "never", "don't", "without" or "except" tick nothing. `unsure` lists what was not
/// understood, so the person knows to look.
pub fn suggest_areas(text: &str) -> (BTreeSet<Area>, Vec<String>) {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    let negators = [
        "not",
        "never",
        "don't",
        "dont",
        "without",
        "except",
        "no",
        "nor",
        "avoid",
        "shouldn't",
        "mustn't",
        "won't",
    ];
    let table: &[(Area, &[&str])] = &[
        (
            Area::Files,
            &[
                "edit",
                "change",
                "update",
                "write",
                "create",
                "copy",
                "move",
                "rename",
                "config",
                "configure",
                "configuration",
                "deploy",
                "upload",
                "backup",
                "back",
                "restore",
                "file",
                "files",
                "extract",
                "unpack",
                "archive",
                "compress",
                "replace",
                "modify",
            ],
        ),
        (
            Area::Delete,
            &[
                "delete", "remove", "clean", "cleanup", "clean-up", "purge", "prune", "wipe",
                "clear", "tidy", "rotate", "free",
            ],
        ),
        (
            Area::Services,
            &[
                "restart",
                "start",
                "stop",
                "reload",
                "service",
                "services",
                "daemon",
                "process",
                "processes",
                "kill",
                "nginx",
                "apache",
                "docker",
                "container",
                "containers",
            ],
        ),
        (
            Area::Software,
            &[
                "install",
                "update",
                "upgrade",
                "patch",
                "patches",
                "package",
                "packages",
                "apt",
                "yum",
                "dnf",
                "winget",
                "dependency",
                "dependencies",
                "uninstall",
            ],
        ),
        (
            Area::Download,
            &["download", "fetch", "pull", "clone", "get", "mirror"],
        ),
        (
            Area::Upload,
            &[
                "upload", "send", "transfer", "sync", "push", "copy-to", "backup", "offsite",
                "share",
            ],
        ),
        (
            Area::RunCode,
            &[
                "run", "script", "scripts", "build", "compile", "test", "tests", "execute", "make",
                "deploy",
            ],
        ),
        (
            Area::Accounts,
            &[
                "user",
                "users",
                "account",
                "accounts",
                "password",
                "permissions",
                "permission",
                "group",
                "groups",
                "chmod",
                "chown",
                "sudo",
                "access",
                "owner",
            ],
        ),
        (
            Area::Security,
            &[
                "firewall",
                "antivirus",
                "defender",
                "selinux",
                "apparmor",
                "audit",
                "ufw",
                "iptables",
                "ports",
                "port",
                "harden",
                "hardening",
                "security",
            ],
        ),
        (
            Area::Persistence,
            &[
                "cron",
                "schedule",
                "scheduled",
                "startup",
                "boot",
                "autostart",
                "timer",
                "enable",
            ],
        ),
        (Area::Traces, &["logs", "log", "history"]),
        (
            Area::System,
            &[
                "disk",
                "disks",
                "partition",
                "format",
                "reboot",
                "restart-server",
                "shutdown",
                "mount",
                "filesystem",
                "kernel",
                "grub",
            ],
        ),
        (
            Area::Secrets,
            &[
                "key",
                "keys",
                "secret",
                "secrets",
                "credential",
                "credentials",
                "certificate",
                "certificates",
                "token",
                "tokens",
            ],
        ),
        (
            Area::Database,
            &[
                "database",
                "databases",
                "sql",
                "table",
                "tables",
                "migrate",
                "migration",
                "migrations",
                "schema",
                "mysql",
                "postgres",
                "postgresql",
            ],
        ),
    ];
    let mut ticked = BTreeSet::new();
    let mut held_back = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let negated = words[i.saturating_sub(4)..i]
            .iter()
            .any(|w| negators.contains(w) || w.ends_with("n't"));
        for (area, keys) in table {
            if keys.contains(word) {
                // Logs are read far more often than cleared: only clearing them ticks traces.
                if *area == Area::Traces
                    && !words.iter().any(|w| {
                        matches!(
                            *w,
                            "clear"
                                | "delete"
                                | "remove"
                                | "wipe"
                                | "purge"
                                | "truncate"
                                | "rotate"
                        )
                    })
                {
                    continue;
                }
                if negated {
                    held_back.push(format!(
                        "\"{word}\" comes after a negative, so {} is not ticked",
                        area.label().to_lowercase()
                    ));
                } else {
                    ticked.insert(*area);
                }
            }
        }
    }
    let mut unsure = held_back;
    if ticked.is_empty() && !lower.trim().is_empty() {
        unsure.push("No area was recognised: tick what the session may do.".into());
    }
    if ["if ", "unless", "only when", "until", "then "]
        .iter()
        .any(|w| lower.contains(w))
    {
        unsure.push("Conditions and order (if, until, then) are not followed: the ticks allow each area at any time.".into());
    }
    (ticked, unsure)
}
