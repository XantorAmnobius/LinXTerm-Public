//! Fun mode: harmless jokes drawn over the window, off until a person turns it on.
//! Nothing here touches a connection, a terminal's input or output, or a file other than its own
//! settings and the sounds it writes to play. The wording and the sounds are LinXTerm's own: the
//! sounds are synthesised here, not recorded, and no song, film line or character is quoted.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "fun.json";
const FORMAT: &str = "linxterm-fun";

/// Each effect: its id, its name in menus, and what it does.
pub const EFFECTS: [(&str, &str, &str); 14] = [
    (
        "melt",
        "Melting terminal",
        "Melt the whole window like wax. Move the pointer to soften it, then watch it set again.",
    ),
    (
        "steel",
        "Molten steel",
        "Heat the bars and borders until they glow and melt. The metal cools and the window rebuilds.",
    ),
    (
        "rain",
        "Falling code",
        "The window dissolves into glowing streams of code. Move the pointer to scatter them.",
    ),
    (
        "collapse",
        "Character collapse",
        "The window crumbles into letters that bounce, settle and spring back into place.",
    ),
    (
        "hammer",
        "Hammer",
        "Crack the glass across the whole window. Strike the same spot to break more away.",
    ),
    (
        "virus",
        "Fake virus",
        "Pixel bugs eat the window. Move the pointer to scatter them before the vacuum arrives.",
    ),
    (
        "calm",
        "Calm computer",
        "The window fills with water. Move the pointer among the fish and watch for a snorkelling beetle.",
    ),
    (
        "leet",
        "1337 speak",
        "A masked typist turns the window into leetspeak. Move the pointer to decode a spot before Ctrl+Z undoes it all.",
    ),
    (
        "modem",
        "Dial-up modem",
        "A 56K modem starts loading the window until someone picks up the phone.",
    ),
    (
        "crt",
        "Retro CRT",
        "Hear dial-up on a green monitor until the line drops. Move the pointer to bend the picture.",
    ),
    (
        "answer",
        "42",
        "A black hole swallows the window. The stars spell out the answer until a beetle pulls the plug.",
    ),
    (
        "christmas",
        "Christmas Day (25 December)",
        "Swirl the snow as the window folds into a tree. Watch the hamster unwrap the last present.",
    ),
    (
        "newyear",
        "New Year (1 January)",
        "Count down to midnight in 1999. Help the Y2K bug celebrate by moving the mouse to launch fireworks.",
    ),
    (
        "jokes",
        "IT jokes",
        "Choose a joke or ask for a surprise. Move the mouse to scatter FUBAR printouts, speed up the ID10T wheel, aim the Layer 8 lamp, scatter ants in PICNIC, steer the PEBKAC glass or wiggle DNS cables.",
    ),
];

const PEBKAC_TITLE: &str = "PEBKAC";
const ID10T_TITLE: &str = "ID10T";
const FUBAR_TITLE: &str = "FUBAR";
const PICNIC_TITLE: &str = "PICNIC";
const LAYER8_TITLE: &str = "Layer 8";
const SHIPPING_TITLE: &str = "Works on my machine";
const DNS_TITLE: &str = "It's always DNS";
const REBOOT_TITLE: &str = "Have you tried turning it off and on again?";

/// Local calendar month and day. The window supplies its local date, including
/// after midnight or a resume from sleep. No holiday changes the saved schedule.
pub fn holiday(id: &str) -> Option<(u8, u8)> {
    match id {
        "christmas" => Some((12, 25)),
        "newyear" => Some((1, 1)),
        _ => None,
    }
}

/// Animated jokes have their own scene and sound but share the IT jokes setting.
pub fn joke_scene(title: &str) -> Option<&'static str> {
    match title {
        PEBKAC_TITLE => Some("pebkac"),
        ID10T_TITLE => Some("id10t"),
        FUBAR_TITLE => Some("fubar"),
        PICNIC_TITLE => Some("picnic"),
        LAYER8_TITLE => Some("layer8"),
        SHIPPING_TITLE => Some("shipping"),
        DNS_TITLE => Some("dns"),
        REBOOT_TITLE => Some("reboot"),
        _ => None,
    }
}

/// Titles and punchlines for the IT jokes menu. LinXTerm's own wording.
pub const JOKES: [(&str, &str); 8] = [
    (
        PEBKAC_TITLE,
        "Problem Exists Between Keyboard And Chair. Diagnosis complete; the chair is fine.",
    ),
    (
        ID10T_TITLE,
        "An ID-ten-T error: please check the user's firmware. The user is up to date.",
    ),
    (
        FUBAR_TITLE,
        "Fouled Up Beyond All Recognition. The log files agree, in great detail.",
    ),
    (
        PICNIC_TITLE,
        "Problem In Chair, Not In Computer. The computer would like that on record.",
    ),
    (
        LAYER8_TITLE,
        "The layer above the application: the person. Not covered by the warranty.",
    ),
    (
        SHIPPING_TITLE,
        "Shipping your machine to production is planned for the next release.",
    ),
    (DNS_TITLE, "Except when it isn't. Then it's DNS later."),
    (
        REBOOT_TITLE,
        "System restored. Original problem still exists. Support ticket closed successfully.",
    ),
];

/// The calm computer's sentences: LinXTerm's own.
pub const CALM: [&str; 8] = [
    "Everything is under control. Breathe in.",
    "Your sessions are safe. Breathe out.",
    "The packets are travelling politely, one after another.",
    "No servers were harmed in the making of this moment.",
    "Your backups are thinking of you.",
    "The disk is spinning gently. Or not at all: it may be solid state.",
    "There is no hurry. The terminal will wait for you.",
    "All is calm. You may press Escape whenever you like.",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    format: String,
    /// Fun mode is on; nothing happens while it is off.
    pub enabled: bool,
    /// The person ticked "Don't show again" on the notice.
    pub notice_seen: bool,
    /// Effects may play their sounds.
    pub sound: bool,
    /// Effects turned off; the rest can be chosen or come by chance.
    #[serde(default)]
    pub disabled: Vec<String>,
    /// The Konami code starts one by chance.
    pub konami: bool,
    /// Effects come by themselves now and then, never while a person types.
    pub now_and_then: bool,
    /// How many come by themselves in each period: at random moments, one in each
    /// equal part of the period.
    #[serde(default = "one")]
    pub per_period: u8,
    /// The period, in hours.
    #[serde(default = "one")]
    pub period_hours: u8,
    /// Effects that come by themselves also come while a screen reader runs.
    pub with_screen_reader: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            enabled: false,
            notice_seen: false,
            sound: false,
            disabled: Vec::new(),
            konami: true,
            now_and_then: false,
            per_period: 1,
            period_hours: 1,
            with_screen_reader: false,
        }
    }
}

fn one() -> u8 {
    1
}

/// How many effects may come by themselves in a period, and how long a period may be.
pub const PER_PERIOD: std::ops::RangeInclusive<u8> = 1..=12;
pub const PERIOD_HOURS: std::ops::RangeInclusive<u8> = 1..=24;

/// When the effect of `slot` (counted from 0, from `start` in milliseconds) comes: a random moment,
/// from `random` between 0 and 1, in its own equal part of the period, so that each period has as
/// many as asked for and none can be foreseen.
pub fn slot_moment(per_period: u8, period_hours: u8, start: f64, slot: u64, random: f64) -> f64 {
    let part = f64::from(period_hours.max(1)) * 3_600_000.0 / f64::from(per_period.max(1));
    start + part * (slot as f64 + random.clamp(0.0, 0.999))
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err("This is not LinXTerm's Fun mode file.".into());
        }
        if self.disabled.len() > EFFECTS.len()
            || self
                .disabled
                .iter()
                .any(|d| !EFFECTS.iter().any(|(id, _, _)| id == d))
        {
            return Err("Fun mode names an effect LinXTerm does not have.".into());
        }
        if !PER_PERIOD.contains(&self.per_period) || !PERIOD_HOURS.contains(&self.period_hours) {
            return Err(format!(
                "Fun mode comes by itself {} to {} times in {} to {} hours.",
                PER_PERIOD.start(),
                PER_PERIOD.end(),
                PERIOD_HOURS.start(),
                PERIOD_HOURS.end()
            ));
        }
        Ok(())
    }
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let settings: Self = serde_json::from_str(&text)
            .map_err(|e| format!("Fun mode's settings could not be read: {e}"))?;
        settings.validate()?;
        Ok(settings)
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_text(&dir.join(FILE), &text)
    }
    /// All effects checked in settings, including those reserved for a holiday.
    pub fn allowed(&self) -> Vec<&'static str> {
        EFFECTS
            .iter()
            .map(|(id, _, _)| *id)
            .filter(|id| !self.disabled.iter().any(|d| d == id))
            .collect()
    }
    /// Without a calendar date only year-round effects are eligible.
    pub fn pick(&self, seed: u64) -> Option<&'static str> {
        self.pick_on(seed, 0, 0)
    }
    pub fn pick_on(&self, seed: u64, month: u8, day: u8) -> Option<&'static str> {
        let mut allowed = self.allowed();
        allowed.retain(|id| holiday(id).is_none_or(|date| date == (month, day)));
        (!allowed.is_empty()).then(|| allowed[(seed % allowed.len() as u64) as usize])
    }
}

/// Text in 1337: some letters become the digits and signs that look like them.
pub fn leet(text: &str) -> String {
    text.chars()
        .map(|c| match c.to_ascii_lowercase() {
            'a' => '4',
            'e' => '3',
            'i' => '1',
            'o' => '0',
            's' => '5',
            't' => '7',
            'l' => '1',
            'g' => '9',
            'b' => '8',
            _ => c,
        })
        .collect()
}

/// The sounds effects play, by name.
pub const SOUNDS: [&str; 23] = [
    "modem",
    "thump",
    "crack",
    "shatter",
    "chime",
    "alarm",
    "drips",
    "furnace",
    "rain",
    "collapse",
    "crt",
    "answer",
    "leet",
    "shipping",
    "reboot",
    "dns",
    "pebkac",
    "picnic",
    "layer8",
    "id10t",
    "fubar",
    "christmas",
    "newyear",
];
const RATE: u32 = 16_000;

/// A small random number generator for noise, so that a sound is the same each time.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn tone(out: &mut Vec<f32>, seconds: f32, frequencies: &[f32], level: f32) {
    let start = out.len();
    let count = (seconds * RATE as f32) as usize;
    for n in 0..count {
        let t = (start + n) as f32 / RATE as f32;
        let value: f32 = frequencies
            .iter()
            .map(|f| (2.0 * std::f32::consts::PI * f * t).sin())
            .sum::<f32>()
            / frequencies.len().max(1) as f32;
        // A short fade at each end keeps the tones from clicking.
        let edge = (n.min(count - n) as f32 / (RATE as f32 * 0.005)).min(1.0);
        out.push(value * level * edge);
    }
}

fn silence(out: &mut Vec<f32>, seconds: f32) {
    out.extend(std::iter::repeat_n(0.0, (seconds * RATE as f32) as usize));
}

// The initial blow drops in pitch as it dies away. A brief burst of noise and
// separate, inharmonic clinks follow it as pieces of glass break free.
fn hammer_sound(stage: usize) -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut noise = Noise(0x0bad_cafe + stage as u32);
    let mut out = vec![0.0; RATE as usize * (5 + 2 * stage) / 10];
    for (i, sample) in out.iter_mut().take(RATE as usize / 3).enumerate() {
        let t = i as f32 / RATE as f32;
        let body = (TAU * (91.0 * t + 1.6 * (1.0 - (-64.0 * t).exp()))).sin();
        let ring = (TAU * 1240.0 * t).sin() + 0.55 * (TAU * 3280.0 * t).sin();
        *sample = 0.54 * body * (-21.0 * t).exp()
            + 0.18 * ring * (-33.0 * t).exp()
            + 0.44 * noise.next() * (-(90.0 - 26.0 * stage as f32) * t).exp();
    }
    for n in 0..(6 + stage * 8) {
        let start = ((0.014 + n as f32 * 0.026 + noise.next() * 0.012) * RATE as f32) as usize;
        let pitch = 2650.0 + noise.next() * 1340.0;
        let gain = (0.13 + 0.05 * noise.next()) / (1.0 + n as f32 * 0.09);
        let decay = 33.0 + noise.next() * 11.0;
        for (i, sample) in out[start..].iter_mut().take(RATE as usize / 4).enumerate() {
            let t = i as f32 / RATE as f32;
            let phase = TAU * pitch * t;
            *sample += gain
                * ((phase.sin() + 0.46 * (phase * 1.73).sin()) * (-decay * t).exp()
                    + noise.next() * (-340.0 * t).exp());
        }
    }
    for sample in &mut out {
        *sample = sample.tanh();
    }
    out
}

// A low furnace rumble or a quiet hiss, then drops with a rising bubble
// pitch and a brief ring as the material sets. Leave the final rebuild quiet.
fn melt_sound(steel: bool) -> Vec<f32> {
    use std::f32::consts::TAU;
    let warmup = if steel { 5.0 } else { 1.0 };
    let mut noise = Noise(0x4217_3ee5);
    let mut out = vec![0.; ((warmup + 9.) * RATE as f32) as usize];
    let mut low = 0.0;
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let intensity = (t / warmup).min(1.) * ((warmup + 8. - t) / 3.).clamp(0., 1.);
        let air = noise.next();
        low += (air - low) * 0.065;
        let flame = if steel {
            0.31 * low + 0.046 * (TAU * 64. * t + 1.4 * (2. * t).sin()).sin()
        } else {
            0.07 * low
        };
        *v = intensity * (flame + (air - low) * (0.023 + 0.007 * (4. * t).sin()));
    }
    for n in 0..14 {
        let at = warmup + 1.75 + n as f32 * 0.31 + noise.next() * 0.12;
        let start = (at * RATE as f32) as usize;
        let pitch = (if steel { 560. } else { 340. }) + noise.next() * 180.;
        for (i, sample) in out[start..].iter_mut().take(RATE as usize / 3).enumerate() {
            let t = i as f32 / RATE as f32;
            let bubble = (TAU * pitch * (t + 1.9 * t * t)).sin();
            *sample += (0.14 * bubble + 0.055 * noise.next()) * (-19. * t).exp();
        }
    }
    let start = ((warmup + 7.6) * RATE as f32) as usize;
    for (i, sample) in out[start..].iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let ring = (TAU * 660. * t).sin() + 0.6 * (TAU * 990. * t).sin();
        *sample += 0.09 * ring * (-4. * t).exp() * (t * 80.).min(1.);
    }
    out
}

// A low electronic wash under scattered, short pitched clicks. For the
// collapse, reverse the recording with the letters as they spring back.
fn code_sound(collapse: bool) -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut noise = Noise(0x12d8_2111);
    let seconds = if collapse { 7 } else { 16 };
    let mut out = vec![0.; seconds * RATE as usize];
    let mut low = 0.;
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let fade = (t * 0.7).min(1.) * ((seconds as f32 - t) * 0.65).min(1.);
        let air = noise.next();
        low += (air - low) * 0.12;
        let sweep = if collapse {
            -3. * t * t
        } else {
            (t * 0.9).sin()
        };
        let hum = (TAU * (98. * t + sweep)).sin() + 0.6 * (TAU * 147. * t).sin();
        *sample = fade * (0.026 * hum + 0.044 * low + 0.008 * (air - low));
    }
    let ticks = if collapse { 410 } else { 320 };
    for i in 0..ticks {
        let span = seconds as f32 - 1.;
        let at = 0.48 + span * (i as f32 / ticks as f32) + 0.17 * noise.next();
        let pitch = [392., 493.88, 587.33, 739.99, 880.][i % 5] * (2. + noise.next());
        let level = (0.075 + 0.04 * noise.next()) * (at * 0.65).min(1.) * (span + 0.7 - at).min(1.);
        let start = (at * RATE as f32) as usize;
        for (n, sample) in out[start..].iter_mut().take(RATE as usize / 6).enumerate() {
            let t = n as f32 / RATE as f32;
            let tone = (TAU * pitch * t * (1. - 1.7 * t)).sin();
            let click = 0.7 * noise.next() * (-420. * t).exp();
            let decay = if collapse { 85. } else { 42. };
            *sample += level * (tone * (-decay * t).exp() + click);
        }
    }
    if collapse {
        let reverse = out.iter().rev().copied().collect::<Vec<_>>();
        out.extend(reverse);
    }
    out
}

// The desk modem and green CRT share one track. The line drops at 13 seconds
// and the power switch clicks 2.15 seconds before the end.
// These are local samples only. Nothing reaches a dialler or a network.
fn monitor_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = Vec::new();
    let mut noise = Noise(0x5eed_1234);
    let length = 19;
    silence(&mut out, 0.45);
    tone(&mut out, 0.8, &[350., 440.], 0.22);
    // The fictional number shown on the tube.
    for (low, high) in [
        (770., 1336.),
        (770., 1336.),
        (770., 1336.),
        (941., 1336.),
        (697., 1209.),
        (770., 1209.),
        (697., 1336.),
    ] {
        tone(&mut out, 0.09, &[low, high], 0.24);
        silence(&mut out, 0.06);
    }
    silence(&mut out, 0.15);
    tone(&mut out, 1.1, &[440., 480.], 0.24);
    silence(&mut out, 0.25);
    tone(&mut out, 1., &[2100.], 0.15);
    for (seconds, frequencies) in [
        (0.25, vec![1650., 1850.]),
        (0.2, vec![980.]),
        (0.35, vec![1200., 2400.]),
        (0.3, vec![600., 3000.]),
    ] {
        tone(&mut out, seconds, &frequencies, 0.19);
    }
    let mut filter = 0.;
    for i in 0..RATE * 8 / 5 {
        let t = i as f32 / RATE as f32;
        filter += 0.61 * (noise.next() - filter);
        let carrier = (TAU * t * (1530. + (t * 52.).sin() * 9.)).sin();
        out.push(0.24 * filter + 0.047 * carrier);
    }
    out.resize(RATE as usize * length, 0.);
    let off = length as f32 - 2.15;
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let hum = (TAU * 50. * t).sin() + 0.46 * (TAU * 100. * t).sin();
        let envelope = (t * 3.).min(1.) * ((off - t) * 12.).clamp(0., 1.);
        *sample += envelope * (0.021 * hum + 0.009 * noise.next());
        // The line breaks up as the handset leaves its cradle, then goes quiet.
        let dt = t - 13.;
        if (0.0..0.45).contains(&dt) {
            *sample += (1. - dt / 0.45)
                * (0.24 * noise.next() + 0.12 * (TAU * dt * (1420. - 1100. * dt)).sin());
        }
        let alert = t - 13.54;
        if (0.0..0.6).contains(&alert) {
            let pitch = if alert < 0.18 { 540. } else { 320. };
            *sample += 0.13 * (TAU * alert * pitch).sin() * (1. - alert / 0.6);
        }
        let dt = t - off;
        if (0.0..1.3).contains(&dt) {
            *sample += 0.063 * (TAU * dt * (2700. - 910. * dt)).sin() * (-3.4 * dt).exp();
        }
    }
    // Keep the original click order because each draws from the same noise sequence.
    for at in [0.18, off, 3.79, 7.5, 13., 13.055] {
        let start = (at * RATE as f32) as usize;
        for (i, v) in out[start..].iter_mut().take(RATE as usize / 8).enumerate() {
            let t = i as f32 / RATE as f32;
            *v += (0.25 * noise.next() + 0.18 * (TAU * 380. * t).sin()) * (-85. * t).exp();
        }
    }
    out
}

// Mix a short, fading note with a linear pitch glide into a longer sound.
fn chirp(out: &mut [f32], at: f32, length: f32, hz: f32, end: f32, gain: f32) {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let start = (at * rate) as usize;
    for (i, v) in out[start..]
        .iter_mut()
        .take((rate * length) as usize)
        .enumerate()
    {
        let t = i as f32 / rate;
        let phase = TAU * t * (hz + (end - hz) * 0.5 * t / length);
        let envelope = (t * 180.).min(1.) * (1. - t / length).powi(2);
        *v += gain * envelope * (phase.sin() + 0.24 * (phase * 2.).sin());
    }
}

// Fake virus keeps its original sound ID. The first bite, motor, report
// and last wink follow BugScene's 21-second timeline.
fn bug_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let mut out = vec![0.; 21 * RATE as usize];
    let mut noise = Noise(0x0420_6163);
    // Pairs of dry footfalls, then a denser patter as the brood emerges.
    let mut at = 0.24;
    while at < 9.8 {
        let busy = (at / 6.0_f32).min(1.);
        let start = (at * rate) as usize;
        for offset in [0, 340] {
            for (i, v) in out[start + offset..].iter_mut().take(280).enumerate() {
                let t = i as f32 / rate;
                *v += 0.089 * noise.next() * (-235. * t).exp();
            }
        }
        at += 0.138 - busy * 0.086 + noise.next() * 0.016;
    }
    // A low jaw snap and several little crackles for the brittle pixels.
    for i in 0..99 {
        let at = if i < 37 {
            1.12 + i as f32 * 0.224
        } else {
            2.55 + (i - 37) as f32 * 0.108 + 0.043 * noise.next()
        };
        let pitch = 240. + 111. * noise.next();
        let gain = if i < 7 { 0.24 } else { 0.13 };
        let start = (at * rate) as usize;
        let mut last = 0.;
        for (j, v) in out[start..].iter_mut().take(2300).enumerate() {
            let t = j as f32 / rate;
            let jaw = (TAU * pitch * (t + 0.008 * (1. - (-90. * t).exp()))).sin();
            let grit = noise.next();
            let crack = (grit - last) * (TAU * 33. * t).cos().powi(8);
            last = grit;
            *v += gain * (jaw + 1.6 * crack) * (-26. * t).exp();
        }
    }
    // Filtered air and a spinning motor. Integrate speed for a smooth
    // change of pitch as the impeller winds up and coasts to a stop.
    let mut rotor = 0.;
    let mut air = 0.;
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f32 / rate;
        if !(9.82..14.94).contains(&t) {
            continue;
        }
        let speed = ((t - 9.82) / 0.71).min((14.94 - t) / 0.95).min(1.);
        rotor += TAU * (62. + 138. * speed + 8. * (5. * t).sin()) / rate;
        air += (noise.next() - air) * 0.28;
        *v = speed * (0.38 * air + 0.068 * rotor.sin() + 0.038 * (3. * rotor + 2. * air).sin());
    }
    // Short swoops as bugs go up the tube, then the all-clear chime,
    // a pause for the punchline and a tiny squeak from the survivor.
    let mut chirp = |at, length, hz, end, gain| chirp(&mut out, at, length, hz, end, gain);
    chirp(0.46, 0.13, 740., 1360., 0.13);
    chirp(9.46, 0.23, 520., 1630., 0.16);
    for i in 0..24 {
        let start = 10.64 + i as f32 * 0.137 + 0.04 * noise.next();
        chirp(start, 0.18, 370. + 170. * noise.next(), 1230., 0.14);
    }
    chirp(15.04, 0.35, 660., 660., 0.16);
    chirp(15.19, 0.49, 990., 990., 0.16);
    chirp(16.06, 0.24, 285., 124., 0.14);
    chirp(18.62, 0.18, 540., 1190., 0.12);
    chirp(20.01, 0.13, 1420., 1850., 0.12);
    chirp(20.54, 0.21, 720., 185., 0.11);
    for v in &mut out {
        *v = v.tanh();
    }
    out
}

// The water rises for six seconds and drains over the last six. Filtered
// noise swells with both tides, leaving space for the calls in between.
fn aquarium_sound() -> Vec<f32> {
    use std::f32::consts::{PI, TAU};
    let rate = RATE as f32;
    let mut out = vec![0.; 26 * RATE as usize];
    let mut noise = Noise(0xa9ea_0042);
    let (mut surf, mut low) = (0., 0.);
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / rate;
        let tide = (1. - t.min(26. - t) / 6.5).max(0.);
        surf += (noise.next() - surf) * (0.11 + 0.16 * tide);
        low += (surf - low) * 0.053;
        let swell = 0.83 + 0.17 * (1.63 * t + (0.65 * t).sin()).sin();
        *sample = swell * (0.43 * low + (0.027 + 0.09 * tide) * surf);
    }
    // Distant, overlapping calls. Vary pitch continuously through each
    // glide and mix in a quieter harmonic and a delayed reflection.
    for (start, seconds, base, rise) in [
        (3.1, 4.5, 144., 108.),
        (7.4, 3.9, 254., -92.),
        (12.1, 5.1, 122., 139.),
        (17.5, 4.3, 224., -104.),
    ] {
        let count = (seconds * rate) as usize;
        let mut phase = 0.;
        for i in 0..count {
            let t = i as f32 / rate;
            let f = t / seconds;
            let pitch = base + rise * f + 24. * (TAU * f).sin() + 2.7 * (17. * t).sin();
            phase += TAU * pitch / rate;
            let envelope = (PI * f).sin().powi(2);
            let call = envelope * (0.091 * phase.sin() + 0.034 * (2. * phase + f).sin());
            let at = (start * rate) as usize + i;
            out[at] += call;
            out[at + (0.39 * rate) as usize] += 0.32 * call;
        }
    }
    // Air bubbles with a short upward pitch bend. The last few travel
    // with the snorkel and break the surface as the beetle comes up.
    for i in 0..98 {
        let at = if i < 88 {
            0.53 + i as f32 * 0.28 + noise.next() * 0.13
        } else {
            18.65 + (i - 88) as f32 * 0.21
        };
        let hz = 570. + 360. * noise.next();
        let gain = 0.089 + 0.048 * noise.next();
        let start = (at * rate) as usize;
        for (n, sample) in out[start..].iter_mut().take(3200).enumerate() {
            let t = n as f32 / rate;
            let bubble = (TAU * hz * (t + 2.85 * t * t)).sin();
            *sample += gain * bubble * (-30. * t).exp() * (t * 230.).min(1.);
        }
    }
    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / rate;
        let fade = ((t.min(26. - t) - 0.15) / 1.15).clamp(0., 1.);
        *sample = sample.tanh() * fade;
    }
    out
}

// 42. Build up from the calculation to the flyby, cut to silence, then
// let the stars ring out. Keep the plug release in sync with SpaceScene.
fn space_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let mut out = vec![0.; 26 * RATE as usize];
    let mut noise = Noise(0x0042_f1a7);
    let (mut low, mut air, mut motor) = (0., 0., 0.);
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f32 / rate;
        air += (noise.next() - air) * 0.24;
        low += (air - low) * 0.047;
        if t < 12.51 {
            let pull = (t / 6.0).min(1.);
            let drive = ((t - 8.2) / 4.31).max(0.).powi(2);
            let orbit = (TAU * (t + 0.32 * t * t)).sin();
            motor += TAU * (48. + 37. * pull + 248. * drive + 4. * orbit) / rate;
            let hum = motor.sin() + 0.45 * (2. * motor + orbit).sin();
            let wind = 0.72 * low + (0.08 + 0.41 * drive) * air;
            let volume = (0.37 + 0.37 * pull + 0.22 * drive)
                * (t * 4.).min(1.)
                * ((12.51 - t) * 25.).min(1.);
            *v = volume * (wind + 0.13 * hum + 0.052 * orbit * (0.5 * motor).sin());
        } else if (17.2..22.1).contains(&t) {
            let jet = ((t - 21.34) * 4.).clamp(0., 1.);
            *v = (0.17 + 0.51 * jet) * (low + 0.27 * air) * ((t - 17.2) * 2.).min(1.);
        } else if (22.1..22.41).contains(&t) {
            let u = t - 22.1;
            *v = (0.64 * noise.next() + 0.32 * (TAU * 116. * u).sin()) * (-25. * u).exp();
        } else if (23.65..25.75).contains(&t) {
            let u = t - 23.65;
            *v = (0.36 * low + 0.13 * air) * (TAU * u / 4.2).sin();
        }
    }
    let mut note = |at, length, hz, end, gain| chirp(&mut out, at, length, hz, end, gain);
    for i in 0..15 {
        let hz = 553. + (i * 127 % 880) as f32;
        note(0.09 + i as f32 * 0.082, 0.064, hz, hz, 0.115);
    }
    note(7.72, 0.86, 420., 63., 0.21);
    for (i, hz) in [659., 880., 988., 1318., 1760., 1976., 2636.]
        .iter()
        .enumerate()
    {
        note(13.32 + i as f32 * 0.39, 1.45, *hz, *hz, 0.102);
    }
    note(16.06, 1.64, 440., 440., 0.13);
    note(16.92, 0.35, 312., 125., 0.14);
    note(21.46, 0.64, 167., 624., 0.116);
    note(22.10, 0.27, 712., 91., 0.24);
    note(22.29, 0.79, 383., 38., 0.17);
    note(23.68, 1.82, 987., 987., 0.132);
    for v in &mut out {
        *v = v.tanh();
    }
    out
}

// A switch bottoming out, the plate ringing and the lighter return click.
fn key_click(out: &mut [f32], noise: &mut Noise, at: f32, pitch: f32, gain: f32) {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    for (delay, volume, hz) in [(0., gain, pitch), (0.048, gain * 0.47, pitch * 1.58)] {
        let start = ((at + delay) * rate) as usize;
        for (i, v) in out[start..].iter_mut().take(RATE as usize / 16).enumerate() {
            let t = i as f32 / rate;
            let phase = TAU * t * hz;
            let snap = noise.next() * (-355. * t).exp();
            let ring = (phase.sin() + 0.42 * (phase * 3.32).sin()) * (-103. * t).exp();
            *v += volume * (snap + 0.68 * ring);
        }
    }
}

fn leet_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = vec![0.; 22 * RATE as usize];
    let mut noise = Noise(1337);
    // Rising green scan and falling amber undo sweep.
    for (at, duration, reverse) in [(0.26, 5.09, false), (15.65, 2.67, true)] {
        let mut phase = 0.;
        let rate = RATE as f32;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((duration * rate) as usize)
            .enumerate()
        {
            let t = i as f32 / rate;
            let f = if reverse {
                1. - t / duration
            } else {
                t / duration
            };
            phase += TAU * (62. + 143. * f) / rate;
            // At f = 1, sin of the rounded f32 value of pi is just below zero.
            let env = (f * TAU * 0.5).sin().max(0.).sqrt();
            *v += env
                * (0.09 * phase.sin()
                    + 0.033 * (phase * 4.).sin()
                    + 0.047 * noise.next() * (1. + (t * TAU * 9.).sin()));
        }
    }
    chirp(&mut out, 0.26, 0.24, 145., 836., 0.22);
    for i in 0..41 {
        let pitch = [523., 784., 1046., 659.][i % 4];
        chirp(
            &mut out,
            0.47 + i as f32 * 0.122,
            0.072,
            pitch,
            pitch + 92.,
            0.067,
        );
    }
    chirp(&mut out, 5.3, 0.43, 988., 990., 0.16);
    chirp(&mut out, 5.42, 0.6, 1318., 1321., 0.11);
    chirp(&mut out, 7.74, 1.24, 64., 373., 0.17);
    // Uneven typing bursts, then one deliberate click per character.
    let mut at = 8.91;
    while at < 12.22 {
        let pitch = 410. + 126. * noise.next();
        key_click(&mut out, &mut noise, at, pitch, 0.24);
        at += 0.072 + 0.021 * noise.next();
    }
    for i in 0..7 {
        key_click(&mut out, &mut noise, 12.36 + i as f32 * 0.125, 420., 0.29);
    }
    for (i, hz) in [659., 830., 988.].into_iter().enumerate() {
        chirp(&mut out, 13.18 + i as f32 * 0.087, 0.41, hz, hz, 0.13);
    }
    chirp(&mut out, 14.31, 0.45, 720., 95., 0.17);
    key_click(&mut out, &mut noise, 14.85, 225., 0.44);
    key_click(&mut out, &mut noise, 15.25, 311., 0.45);
    chirp(&mut out, 15.3, 0.47, 257., 61., 0.27);
    chirp(&mut out, 15.31, 0.43, 274., 66., 0.15);
    // Awkward pause, lid snap, exit.
    key_click(&mut out, &mut noise, 19.94, 147., 0.47);
    chirp(&mut out, 19.95, 0.24, 118., 45., 0.24);
    chirp(&mut out, 20.47, 1.18, 398., 61., 0.12);
    out
}

// A stretched spring oscillates in pitch as it settles. The toolbar pops
// left, right, left, then slips out once more on the moving belt.
fn toolbar_spring(out: &mut [f32], at: f32, pitch: f32) {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let mut phase = 0.;
    for (i, v) in out[(at * rate) as usize..]
        .iter_mut()
        .take(RATE as usize)
        .enumerate()
    {
        let t = i as f32 / rate;
        phase += TAU * pitch * (1. - 0.7 * (TAU * 6. * t).cos() * (-5. * t).exp()) / rate;
        *v += 0.34
            * (t * 190.).min(1.)
            * (-4.8 * t).exp()
            * (phase.sin() + 0.23 * (2. * phase).sin());
    }
}

fn shipping_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = vec![0.; 24 * RATE as usize];
    let mut noise = Noise(310);
    let rate = RATE as f32;
    // Two little support desk chimes, then the rollers start up.
    chirp(&mut out, 0.15, 0.38, 784., 791., 0.18);
    chirp(&mut out, 0.32, 0.5, 1046., 1053., 0.16);
    for at in [1.76, 20.82] {
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((rate * 1.6) as usize)
            .enumerate()
        {
            let t = i as f32 / rate;
            let turn = (TAU * t * 0.3125).sin();
            *v += turn
                * (0.075 * (TAU * (77. + 18. * t) * t).sin()
                    + 0.047 * noise.next() * (1. + (TAU * t * 11.).sin()));
        }
    }
    // Fold creases, the tape roll unwinding, its sharp tear and a rubber stamp.
    for (at, length, gain, flutter) in [
        (3.16, 1.8, 0.15, 5.),
        (5.44, 0.9, 0.12, 7.),
        (14.11, 1.29, 0.22, 62.),
        (15.41, 0.16, 0.34, 16.),
        (16.42, 0.12, 0.23, 9.),
        (20.18, 0.12, 0.18, 24.),
        (21.98, 1.64, 0.09, 3.),
    ] {
        let mut filtered = 0.;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((length * rate) as usize)
            .enumerate()
        {
            let t = i as f32 / rate;
            filtered += 0.62 * (noise.next() - filtered);
            let env = (TAU * 0.5 * t / length).sin();
            *v += filtered * gain * env * (1. + 0.81 * (TAU * flutter * t).sin());
        }
    }
    for (at, pitch) in [(7.06, 326.), (9.06, 399.), (11.52, 492.), (20.19, 568.)] {
        toolbar_spring(&mut out, at, pitch);
    }
    for (at, gain) in [
        (5.36, 0.16),
        (6.47, 0.25),
        (8.62, 0.27),
        (11.06, 0.29),
        (13.61, 0.4),
        (16.42, 0.46),
    ] {
        chirp(&mut out, at, 0.32, 144., 46., gain);
        chirp(&mut out, at, 0.095, 398., 157., gain * 0.43);
    }
    chirp(&mut out, 12.31, 0.59, 275., 985., 0.14);
    chirp(&mut out, 13.02, 0.6, 992., 119., 0.18);
    for (i, hz) in [523., 659., 784., 1046.].iter().enumerate() {
        chirp(&mut out, 16.96 + i as f32 * 0.103, 0.55, *hz, *hz, 0.14);
    }
    out
}

// Original bell tones, with an inharmonic overtone and a soft tail.
fn bell(out: &mut [f32], at: f32, hz: f32, level: f32) {
    let start = (at * RATE as f32) as usize;
    for (n, v) in out[start..].iter_mut().take(RATE as usize * 2).enumerate() {
        let t = n as f32 / RATE as f32;
        let phase = std::f32::consts::TAU * t * hz;
        let chime = phase.sin() + 0.35 * (phase * 2.01).sin() + 0.19 * (phase * 3.58).sin();
        *v += level * chime * (t * 175.).min(1.) * (-3.58 * t).exp();
    }
}

fn holiday_noise(out: &mut [f32], noise: &mut Noise, at: f32, seconds: f32, level: f32) {
    let mut low = 0.;
    let frames = (seconds * RATE as f32) as usize;
    for (n, v) in out[(at * RATE as f32) as usize..]
        .iter_mut()
        .take(frames)
        .enumerate()
    {
        low = low * 0.75 + noise.next() * 0.25;
        *v += level * low * (std::f32::consts::PI * n as f32 / frames as f32).sin();
    }
}

fn christmas_sound() -> Vec<f32> {
    let mut out = vec![0.; 36 * RATE as usize];
    let mut noise = Noise(1225);
    holiday_noise(&mut out, &mut noise, 0.18, 4.73, 0.097);
    for (n, hz) in [294., 440., 587., 740., 880., 1109.]
        .into_iter()
        .enumerate()
    {
        bell(&mut out, 1.06 + n as f32 * 0.563, hz, 0.093);
    }
    // Ant team and sleigh runners, then the star landing on the tree.
    for i in 0..22 {
        let at = 5.04 + i as f32 * 0.223;
        let hz = if i % 2 == 0 { 1397. } else { 1760. };
        bell(&mut out, at, hz, 0.047);
        key_click(&mut out, &mut noise, at + 0.087, 381., 0.065);
    }
    holiday_noise(&mut out, &mut noise, 9.32, 1.19, 0.186);
    chirp(&mut out, 10.77, 0.27, 218., 701., 0.114);
    for i in 0..3 {
        bell(
            &mut out,
            11.88 + i as f32 * 0.19,
            784. + 196. * i as f32,
            0.074,
        );
    }
    chirp(&mut out, 14.72, 1.36, 305., 1291., 0.086);
    key_click(&mut out, &mut noise, 16.14, 654., 0.176);
    chirp(&mut out, 16.28, 0.5, 392., 63., 0.128);
    holiday_noise(&mut out, &mut noise, 17.6, 1.29, 0.186);
    chirp(&mut out, 18.67, 0.48, 172., 744., 0.119);
    key_click(&mut out, &mut noise, 19.48, 178., 0.21);
    // The familiar button finally switches on the lights.
    key_click(&mut out, &mut noise, 22.61, 172., 0.32);
    chirp(&mut out, 22.623, 0.24, 238., 51., 0.174);
    for (n, hz) in [294., 370., 440., 587., 740., 880.].into_iter().enumerate() {
        bell(&mut out, 22.69 + n as f32 * 0.196, hz, 0.105);
    }
    for (n, hz) in [
        1175., 988., 740., 880., 1175., 1480., 1319., 1175., 880., 988., 587.,
    ]
    .into_iter()
    .enumerate()
    {
        let at = 24.02 + n as f32 * 0.468;
        bell(&mut out, at, hz, 0.105);
        bell(&mut out, at + 0.046, hz * 0.5, 0.069);
    }
    key_click(&mut out, &mut noise, 31.21, 172., 0.231);
    holiday_noise(&mut out, &mut noise, 31.28, 0.83, 0.33);
    chirp(&mut out, 31.73, 0.21, 147., 46., 0.168);
    bell(&mut out, 32.78, 1175., 0.089);
    holiday_noise(&mut out, &mut noise, 33.68, 1.71, 0.105);
    out
}

fn new_year_sound() -> Vec<f32> {
    let mut out = vec![0.; 35 * RATE as usize];
    let mut noise = Noise(2000);
    holiday_noise(&mut out, &mut noise, 0.29, 2.28, 0.127);
    for n in 0..5 {
        let at = 4.75 + n as f32;
        key_click(&mut out, &mut noise, at, 228., 0.241);
        chirp(&mut out, at, 0.144, 659., 659., 0.138);
    }
    // The last digit rolls over and the party horn runs out of air.
    key_click(&mut out, &mut noise, 9.75, 144., 0.276);
    chirp(&mut out, 9.76, 1.061, 936., 58., 0.144);
    chirp(&mut out, 9.76, 1.023, 921., 62., 0.109);
    for i in 0..23 {
        key_click(&mut out, &mut noise, 10.68 + i as f32 * 0.244, 313., 0.076);
    }
    chirp(&mut out, 12.06, 0.24, 333., 102., 0.139);
    chirp(&mut out, 13.31, 0.24, 410., 819., 0.108);
    for at in [15.41, 16.3, 17.22] {
        key_click(&mut out, &mut noise, at, 165., 0.234);
        chirp(&mut out, at + 0.08, 0.42, 243., 609., 0.098);
    }
    bell(&mut out, 18.24, 831., 0.125);
    for i in 0..39 {
        key_click(
            &mut out,
            &mut noise,
            18.63 + i as f32 * 0.086,
            213. + i as f32 * 7.,
            0.093,
        );
    }
    for (n, hz) in [523., 784., 988., 1047., 1319.].into_iter().enumerate() {
        bell(&mut out, 22.06 + n as f32 * 0.164, hz, 0.116);
    }
    for i in 0..9 {
        let at = 22.81 + i as f32 * 0.97;
        chirp(&mut out, at, 0.57, 463., 1558., 0.052);
        holiday_noise(&mut out, &mut noise, at + 0.55, 0.59, 0.179);
        chirp(&mut out, at + 0.59, 0.39, 125., 43., 0.187);
    }
    holiday_noise(&mut out, &mut noise, 28.78, 0.51, 0.288);
    key_click(&mut out, &mut noise, 29.35, 122., 0.312);
    bell(&mut out, 31.64, 1047., 0.12);
    bell(&mut out, 31.75, 1568., 0.076);
    holiday_noise(&mut out, &mut noise, 32.98, 1.49, 0.127);
    out
}

// A dot-matrix carriage makes increasingly frantic passes across the paper.
// The last short pass is the all-clear after the broom and the soft clunk.
fn print_pass(out: &mut [f32], noise: &mut Noise, at: f32, speed: f32) {
    for pin in 0..16 {
        let start = at + pin as f32 * 0.019 / speed;
        let hz = 388. + (pin % 3) as f32 * 120.;
        key_click(out, noise, start, hz * speed, 0.064);
    }
    chirp(out, at, 0.32 / speed, 694. * speed, 770. * speed, 0.054);
    chirp(out, at + 0.32 / speed, 0.118, 320., 124., 0.077);
}

fn fubar_sound() -> Vec<f32> {
    let mut out = vec![0.; 46 * RATE as usize];
    let mut noise = Noise(31415);
    // The spare button, a long pause and a screw bouncing on the status bar.
    chirp(&mut out, 0.37, 0.63, 189., 518., 0.09);
    key_click(&mut out, &mut noise, 2.18, 172., 0.31);
    chirp(&mut out, 2.193, 0.28, 238., 51., 0.228);
    for i in 0..4 {
        key_click(&mut out, &mut noise, 4.14 + i as f32 * 0.124, 815., 0.088);
    }
    chirp(&mut out, 4.68, 0.73, 1319., 202., 0.067);
    for (at, level) in [(5.43, 0.2), (5.88, 0.126), (6.1, 0.084)] {
        key_click(&mut out, &mut noise, at, 1282., level);
        chirp(&mut out, at, 0.23, 2349., 2348., level * 0.68);
    }
    chirp(&mut out, 6.32, 1.21, 253., 43., 0.163);
    for i in 0..36 {
        let at = 6.77 + i as f32 * 0.069;
        key_click(&mut out, &mut noise, at, 69. + (i % 7) as f32 * 47., 0.174);
    }
    // Broken pipe, arcing cable, two little puffs, paper and broom bristles.
    for (at, len, gain) in [
        (8.56, 7.45, 0.102),
        (9.36, 0.31, 0.191),
        (10.11, 0.51, 0.144),
        (12.14, 0.21, 0.21),
        (12.87, 0.29, 0.24),
        (13.48, 1.44, 0.29),
        (16.51, 4.68, 0.132),
        (27., 1.77, 0.162),
        (37.02, 0.97, 0.112),
        (38.24, 0.67, 0.261),
        (39.23, 0.98, 0.29),
    ] {
        let mut last = 0.;
        let frames = (len * RATE as f32) as usize;
        for (i, v) in out[(at * RATE as f32) as usize..]
            .iter_mut()
            .take(frames)
            .enumerate()
        {
            last = last * 0.64 + noise.next() * 0.36;
            *v += gain * last * (std::f32::consts::PI * i as f32 / frames as f32).sin();
        }
    }
    for i in 0..6 {
        let hz = [1200., 2225., 980.][i % 3];
        chirp(&mut out, 9.42 + i as f32 * 0.115, 0.11, hz, hz, 0.086);
    }
    chirp(&mut out, 10.11, 0.71, 1350., 79., 0.127);
    chirp(&mut out, 11.02, 0.56, 289., 118., 0.139);
    for i in 0..15 {
        let n = i as f32;
        print_pass(
            &mut out,
            &mut noise,
            14.61 + n * 0.54 - n * n * 0.007,
            0.95 + n * 0.056,
        );
    }
    key_click(&mut out, &mut noise, 21.18, 88., 0.27);
    for at in [22.34, 22.86] {
        chirp(&mut out, at, 0.218, 166., 729., 0.109);
    }
    key_click(&mut out, &mut noise, 23.56, 101., 0.36);
    chirp(&mut out, 23.56, 0.41, 122., 41., 0.232);
    // Marching feet and each section of the window clicking back into place.
    for i in 0..60 {
        key_click(
            &mut out,
            &mut noise,
            26.19 + i as f32 * 0.121,
            224. + (i % 2) as f32 * 91.,
            0.073,
        );
    }
    for i in 0..32 {
        let at = 29.02 + i as f32 * 0.143;
        key_click(&mut out, &mut noise, at, 143., 0.137);
        if i % 4 == 3 {
            let hz = 392. + i as f32 * 19.;
            chirp(&mut out, at, 0.25, hz, hz, 0.073);
        }
    }
    chirp(&mut out, 34.21, 0.43, 2349., 2348., 0.121);
    for i in 0..8 {
        key_click(&mut out, &mut noise, 35.19 + i as f32 * 0.145, 229., 0.08);
    }
    chirp(&mut out, 37.01, 1.06, 189., 583., 0.069);
    for at in [38.81, 39.72, 40.12] {
        key_click(&mut out, &mut noise, at, 1012., 0.1);
    }
    key_click(&mut out, &mut noise, 41.24, 120., 0.207);
    print_pass(&mut out, &mut noise, 42.61, 0.94);
    print_pass(&mut out, &mut noise, 43.12, 1.1);
    chirp(&mut out, 43.67, 0.55, 1047., 1047., 0.121);
    chirp(&mut out, 43.77, 0.46, 1568., 1568., 0.087);
    out
}

// ID10T is a cartoon. Its scanner and updater only exist on the soundtrack
// and in the painted scene. The wheel can turn faster than the backing beat.
fn id10t_sound() -> Vec<f32> {
    let mut out = vec![0.; 39 * RATE as usize];
    let mut noise = Noise(1010);
    chirp(&mut out, 0.23, 1.52, 575., 89., 0.095);
    key_click(&mut out, &mut noise, 1.85, 215., 0.19);
    for start in [2.02, 4.94] {
        chirp(&mut out, start, 1.6, 390., 1120., 0.068);
        for n in 0..8 {
            let t = start + n as f32 * 0.21;
            chirp(&mut out, t, 0.073, 973., 802., 0.081);
        }
    }
    chirp(&mut out, 3.68, 0.29, 659., 659., 0.14);
    chirp(&mut out, 3.82, 0.41, 988., 988., 0.129);
    for t in [6.74, 7.14] {
        chirp(&mut out, t, 0.32, 323., 174., 0.169);
        chirp(&mut out, t, 0.32, 317., 93., 0.084);
    }
    chirp(&mut out, 8.5, 0.45, 221., 811., 0.13);
    chirp(&mut out, 9., 0.5, 857., 143., 0.138);
    key_click(&mut out, &mut noise, 9.63, 130., 0.23);
    // Ratchet, squeaky axle and the last few tired steps at 99%.
    for (at, count, beat) in [(10., 47, 0.18), (21.94, 28, 0.078)] {
        for n in 0..count {
            let t = at + n as f32 * beat;
            key_click(&mut out, &mut noise, t, 203. + (n % 2) as f32 * 68., 0.109);
            if n % 6 == 1 {
                chirp(&mut out, t, beat, 740., 1130., 0.053);
            }
        }
    }
    chirp(&mut out, 18.24, 0.56, 489., 61., 0.164);
    for t in [18.81, 19.23, 19.79] {
        chirp(&mut out, t, 0.24, 173., 73., 0.099);
    }
    for (n, hz) in [784., 1047., 1568.].into_iter().enumerate() {
        chirp(&mut out, 20.81 + n as f32 * 0.11, 0.46, hz, hz, 0.091);
    }
    chirp(&mut out, 21.94, 2.22, 71., 391., 0.121);
    for (n, hz) in [523., 659., 784., 1047.].into_iter().enumerate() {
        chirp(&mut out, 24.21 + n as f32 * 0.139, 0.63, hz, hz, 0.152);
    }
    chirp(&mut out, 26.06, 0.53, 196., 48., 0.18);
    key_click(&mut out, &mut noise, 26.61, 164., 0.21);
    chirp(&mut out, 26.66, 0.49, 81., 301., 0.134);
    chirp(&mut out, 27.44, 0.7, 117., 380., 0.123);
    key_click(&mut out, &mut noise, 28.16, 266., 0.182);
    // The acrylic lid slams, the latch clicks, then two sticky tugs and a pop.
    chirp(&mut out, 29.12, 0.38, 493., 99., 0.137);
    key_click(&mut out, &mut noise, 29.5, 129., 0.39);
    chirp(&mut out, 29.5, 0.27, 145., 35., 0.26);
    key_click(&mut out, &mut noise, 29.81, 523., 0.27);
    for at in [31.79, 32.23] {
        chirp(&mut out, at, 0.17, 315., 518., 0.099);
    }
    for at in [33.13, 34.08] {
        chirp(&mut out, at, 0.64, 248., 636., 0.08);
        chirp(&mut out, at + 0.6, 0.21, 611., 342., 0.084);
    }
    chirp(&mut out, 35.36, 0.164, 199., 1281., 0.201);
    key_click(&mut out, &mut noise, 35.36, 323., 0.173);
    chirp(&mut out, 35.87, 0.51, 1047., 1047., 0.1);
    chirp(&mut out, 35.87, 0.47, 1568., 1568., 0.069);
    chirp(&mut out, 37.69, 1., 89., 491., 0.086);
    out
}

// The second press repeats the sound of the first button spring, after
// a few seconds of silence over the restored window.
fn layer8_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let mut out = vec![0.; 37 * RATE as usize];
    let mut noise = Noise(807);
    for i in 0..8 {
        key_click(&mut out, &mut noise, 0.27 + i as f32 * 0.212, 211., 0.119);
    }
    for i in 0..7 {
        let at = 2.81 + i as f32 * 0.179;
        chirp(&mut out, at, 0.123, 165., 64., 0.109);
        key_click(&mut out, &mut noise, at + 0.055, 514., 0.085);
    }
    key_click(&mut out, &mut noise, 4.38, 178., 0.174);
    // The lift motor and a rising sequence of seven successful inspections.
    for (i, hz) in [392., 440., 494., 523., 587., 659., 784.]
        .into_iter()
        .enumerate()
    {
        let at = 5.16 + 1.25 * i as f32;
        if i > 0 {
            chirp(&mut out, at - 0.96, 0.72, 78., 177., 0.102);
            chirp(&mut out, at - 0.33, 0.17, 165., 62., 0.117);
        }
        chirp(&mut out, at, 0.39, hz, hz, 0.126);
        chirp(&mut out, at + 0.078, 0.53, hz * 1.5, hz * 1.5, 0.092);
    }
    chirp(&mut out, 13.06, 0.43, 99., 327., 0.119);
    chirp(&mut out, 13.45, 0.44, 339., 61., 0.143);
    chirp(&mut out, 13.93, 0.79, 94., 269., 0.12);
    key_click(&mut out, &mut noise, 14.81, 129., 0.21);
    chirp(&mut out, 14.94, 0.72, 988., 983., 0.143);
    chirp(&mut out, 15.17, 0.82, 740., 731., 0.127);
    // Sliding doors, the blackout, the ink pad and a short rubber squeak.
    for (at, len, level) in [
        (16.09, 1.15, 0.12),
        (20.11, 0.79, 0.28),
        (25.55, 0.98, 0.11),
        (27.19, 0.29, 0.175),
    ] {
        let mut filtered = 0.;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((len * rate) as usize)
            .enumerate()
        {
            let f = i as f32 / (len * rate);
            filtered = 0.79 * filtered + 0.21 * noise.next();
            *v += level * (f * TAU * 0.5).sin() * filtered;
        }
    }
    key_click(&mut out, &mut noise, 17.23, 240., 0.204);
    chirp(&mut out, 18.82, 0.25, 371., 607., 0.074);
    for at in [19.96, 34.61] {
        let mut spring = Noise(81);
        key_click(&mut out, &mut spring, at, 172., 0.31);
        chirp(&mut out, at + 0.013, 0.28, 238., 51., 0.228);
        chirp(&mut out, at + 0.13, 0.57, 916., 173., 0.166);
    }
    for i in 0..7 {
        let at = 21.66 + 0.31 * i as f32;
        let hz = 784. - i as f32 * 94.;
        key_click(&mut out, &mut noise, at, 171., 0.19);
        chirp(&mut out, at, 0.3, hz, hz * 0.51, 0.132);
    }
    for i in 0..5 {
        chirp(&mut out, 23.92 + i as f32 * 0.222, 0.15, 152., 74., 0.116);
    }
    key_click(&mut out, &mut noise, 26.51, 322., 0.19);
    chirp(&mut out, 26.96, 0.47, 557., 102., 0.137);
    // Solid contact, then the stamp peels away and reveals the verdict.
    key_click(&mut out, &mut noise, 27.48, 135., 0.34);
    chirp(&mut out, 27.48, 0.42, 168., 34., 0.324);
    chirp(&mut out, 27.54, 0.36, 259., 72., 0.174);
    chirp(&mut out, 27.68, 0.48, 196., 683., 0.095);
    chirp(&mut out, 28.68, 0.69, 440., 441., 0.125);
    chirp(&mut out, 28.85, 0.87, 330., 329., 0.141);
    out
}

// The hamster keeps his own leisurely tempo while the ants march past.
fn picnic_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let rate = RATE as f32;
    let mut out = vec![0.; 33 * RATE as usize];
    let mut noise = Noise(240);
    // Blanket rustle, songbirds and six little notes as lunch lands.
    for (at, len) in [(0.18, 2.95), (4.27, 1.56), (30.53, 2.28)] {
        let mut wind = 0.;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((len * rate) as usize)
            .enumerate()
        {
            let t = i as f32 / rate;
            wind = 0.91 * wind + 0.09 * noise.next();
            *v += wind * (t * TAU * 0.5 / len).sin() * (0.16 + 0.053 * (t * 13.).sin());
        }
    }
    for at in [0.81, 2.58, 7.12, 11.43, 29.56] {
        chirp(&mut out, at, 0.19, 1534., 2362., 0.065);
        chirp(&mut out, at + 0.17, 0.24, 2136., 1354., 0.062);
    }
    for (i, hz) in [392., 494., 587., 659., 784., 988.].into_iter().enumerate() {
        let at = 3.69 + 0.44 * i as f32;
        chirp(&mut out, at, 0.41, hz, hz + 3., 0.129);
        chirp(&mut out, at, 0.13, 167., 74., 0.086);
    }
    key_click(&mut out, &mut noise, 6.4, 522., 0.222);
    chirp(&mut out, 6.61, 0.59, 1319., 1323., 0.108);
    // A crisp bite followed by two much softer chews.
    for at in [9.61, 13.35, 17.27, 21.48, 24.83, 26.52] {
        for (offset, gain) in [(0., 0.216), (0.061, 0.153), (0.409, 0.077), (0.673, 0.066)] {
            let start = ((at + offset) * rate) as usize;
            let mut previous = 0.;
            for (i, v) in out[start..].iter_mut().take(RATE as usize / 8).enumerate() {
                let t = i as f32 / rate;
                let n = noise.next();
                *v += gain
                    * (n - previous * 0.43)
                    * (-31. * t).exp()
                    * (0.82 + 0.18 * (410. * t).cos());
                previous = n;
            }
            chirp(&mut out, at + offset, 0.16, 228., 85., gain * 0.61);
        }
    }
    for i in 0..5 {
        let at = 9.69 + i as f32 * 1.03;
        chirp(&mut out, at, 0.23, 349., 638., 0.075);
        chirp(&mut out, at + 0.19, 0.16, 684., 565., 0.066);
    }
    for at in [18.48, 19.28, 20.01] {
        chirp(&mut out, at, 0.29, 163., 451., 0.114);
        if at < 20. {
            chirp(&mut out, at + 0.46, 0.22, 121., 52., 0.156);
        }
    }
    // Two rows of feet, a short marching tune and the last crumb.
    for i in 0..85 {
        let at = 14.58 + i as f32 * 0.155;
        let gain = 0.083 * ((at - 14.58) / 3.).min(1.) * ((27.78 - at) / 1.57).min(1.);
        chirp(
            &mut out,
            at,
            0.113,
            if i % 2 == 0 { 172. } else { 227. },
            84.,
            gain,
        );
        if i % 2 == 0 {
            key_click(&mut out, &mut noise, at + 0.052, 318., gain * 0.68);
        }
    }
    for (i, hz) in [
        392., 494., 587., 784., 659., 587., 494., 392., 440., 494., 587., 740., 784., 587., 494.,
        392., 523., 440., 392.,
    ]
    .into_iter()
    .enumerate()
    {
        let at = 20.67 + i as f32 * 0.31;
        chirp(&mut out, at, 0.264, hz, hz + 4., 0.088);
        chirp(&mut out, at, 0.129, hz * 2., hz * 2., 0.023);
    }
    key_click(&mut out, &mut noise, 23.28, 176., 0.264);
    for i in 0..13 {
        chirp(&mut out, 27.53 + i as f32 * 0.207, 0.118, 274., 159., 0.057);
    }
    chirp(&mut out, 30.15, 0.43, 587., 784., 0.113);
    out
}

// The case of the squeaky chair. Leave a pause for the hamster's double take
// and keep the retreat much quieter than the interrogation.
fn pebkac_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = vec![0.; 30 * RATE as usize];
    let mut noise = Noise(817);
    let rate = RATE as f32;
    // A short, plucked opening phrase and the keyboard inspection.
    for (i, hz) in [196., 294., 392., 370., 233.].into_iter().enumerate() {
        let at = 0.25 + i as f32 * 0.39;
        chirp(&mut out, at, 0.49, hz, hz - 4., 0.15);
        chirp(&mut out, at, 0.14, hz * 2., hz * 2., 0.054);
    }
    for i in 0..7 {
        chirp(&mut out, 2.46 + i as f32 * 0.218, 0.132, 180., 81., 0.08);
    }
    for at in [4.07, 4.21, 4.45] {
        key_click(&mut out, &mut noise, at, 415., 0.23);
    }
    for at in [4.76, 6.52] {
        chirp(&mut out, at, 0.28, 659., 661., 0.094);
        chirp(&mut out, at + 0.12, 0.41, 988., 989., 0.107);
    }
    for at in [7.1, 7.34, 7.56, 7.78, 8., 8.22] {
        chirp(&mut out, at, 0.142, 174., 82., 0.082);
    }
    // The chair protests as it rocks back and forth.
    for (at, hz) in [(8.89, 589.), (9.33, 456.), (9.81, 508.)] {
        let mut phase = 0.;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((rate * 0.36) as usize)
            .enumerate()
        {
            let f = i as f32 / (rate * 0.36);
            let bend = (f * TAU * 0.5).sin();
            phase += TAU * (hz + 399. * bend + 32. * (f * TAU * 7.).sin()) / rate;
            *v +=
                bend * (0.079 * phase.sin() + 0.022 * (phase * 3.03).sin() + 0.014 * noise.next());
        }
    }
    // Alternating soft footfalls and pizzicato as the prints come into view.
    for i in 0..34 {
        let at = 10.64 + i as f32 * 0.217;
        chirp(
            &mut out,
            at,
            0.127,
            if i % 2 == 0 { 186. } else { 224. },
            72.,
            0.088,
        );
        if i % 4 == 0 {
            let hz = [294., 349., 392., 466., 440., 349., 294., 330., 392.][i / 4];
            chirp(&mut out, at + 0.01, 0.265, hz, hz - 8., 0.073);
        }
    }
    chirp(&mut out, 18.68, 0.34, 466., 931., 0.111);
    chirp(&mut out, 19.06, 0.71, 1175., 1176., 0.133);
    key_click(&mut out, &mut noise, 21.91, 254., 0.106);
    chirp(&mut out, 22.56, 0.46, 226., 530., 0.084);
    chirp(&mut out, 23.31, 0.28, 141., 59., 0.128);
    key_click(&mut out, &mut noise, 24.18, 159., 0.22);
    chirp(&mut out, 24.19, 0.22, 182., 76., 0.116);
    // The casters pick up speed, then fade as the chair leaves the frame.
    for (i, v) in out[(25.57 * rate) as usize..]
        .iter_mut()
        .take((rate * 2.58) as usize)
        .enumerate()
    {
        let f = i as f32 / (rate * 2.58);
        let tick = (TAU * 14. * f * f).cos().powi(12);
        let rumble = (TAU * f * (86. + 112. * f)).sin();
        *v += (TAU * 0.5 * f).sin() * (0.017 * rumble + (0.006 + 0.019 * tick) * noise.next());
    }
    out
}

// The network cabinet in DnsScene is entirely imaginary.
fn dns_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = vec![0.; 27 * RATE as usize];
    let mut noise = Noise(53);
    // Cords zip out, latch and start carrying little packets.
    for (i, hz) in [392., 523., 587., 659., 784., 659., 587., 523.]
        .into_iter()
        .enumerate()
    {
        let at = 0.25 + 0.31 * i as f32;
        chirp(&mut out, at, 0.42, hz * 0.5, hz * 1.45, 0.085);
        key_click(&mut out, &mut noise, at + 1.29, hz, 0.22);
        chirp(&mut out, at + 1.36, 0.18, hz * 2., hz * 2., 0.074);
    }
    for i in 0..8 {
        let at = 3140.0 / 1000.0 + i as f32 * 0.24;
        chirp(&mut out, at, 0.36, 93., 51., 0.082);
        key_click(&mut out, &mut noise, at + 0.34, 217., 0.115);
    }
    // Tester scan, two wrong plugs, then increasingly tight loops.
    for i in 0..5 {
        let hz = 784. + i as f32 * 98.;
        chirp(&mut out, 5.9 + i as f32 * 0.415, 0.16, hz, hz, 0.11);
    }
    for at in [8.22, 10.04, 12.46] {
        key_click(&mut out, &mut noise, at, 181., 0.29);
        chirp(&mut out, at + 0.1, 0.19, 370., 349., 0.14);
        chirp(&mut out, at + 0.29, 0.37, 262., 192., 0.13);
    }
    for i in 0..8 {
        let at = 8.61 + i as f32 * 0.706;
        let hz = 118. + 32. * i as f32;
        chirp(&mut out, at, 0.43, hz, hz * 3.2, 0.13);
        chirp(&mut out, at + 0.42, 0.31, hz * 2.3, 72., 0.16);
    }
    chirp(&mut out, 14.88, 0.33, 784., 786., 0.115);
    chirp(&mut out, 15.05, 0.75, 1175., 1176., 0.13);
    // A wobbling stretch on the yellow lead, a pop and the link comes back.
    let mut phase = 0.;
    let rate = RATE as f32;
    for (i, v) in out[(16.22 * rate) as usize..(17.76 * rate) as usize]
        .iter_mut()
        .enumerate()
    {
        let t = i as f32 / rate;
        let u = t / 1.54;
        phase += TAU * (129. + 432. * u * u + 36. * (26. * t).sin()) / rate;
        let env = (t * 8.).min(1.) * ((1.54 - t) * 65.).min(1.);
        *v += env * (0.095 * phase.sin() + 0.042 * (phase * 2.03).sin() + 0.014 * noise.next());
    }
    key_click(&mut out, &mut noise, 17.76, 225., 0.34);
    chirp(&mut out, 17.76, 0.23, 395., 43., 0.28);
    for (i, hz) in [523., 659., 784., 1046.].into_iter().enumerate() {
        chirp(&mut out, 18.11 + i as f32 * 0.16, 0.82, hz, hz, 0.14);
    }
    chirp(&mut out, 20.17, 0.38, 395., 703., 0.105);
    chirp(&mut out, 20.59, 0.62, 660., 882., 0.14);
    chirp(&mut out, 21.44, 0.29, 524., 656., 0.084);
    chirp(&mut out, 24.55, 0.26, 880., 886., 0.082);
    chirp(&mut out, 25.27, 0.43, 660., 524., 0.103);
    out
}

// A mechanical switch and a descending hum, a quiet search in the dark,
// then a pitch-modulated cartoon zap. Timings follow RebootScene.
fn reboot_sound() -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut out = vec![0.; 26 * RATE as usize];
    let mut noise = Noise(509);
    let rate = RATE as f32;
    chirp(&mut out, 0.1, 0.26, 523., 525., 0.15);
    chirp(&mut out, 0.23, 0.32, 784., 786., 0.14);
    for step in 0..10 {
        let at = 0.62 + 0.19 * step as f32;
        chirp(&mut out, at, 0.14, 184., 69., 0.11);
        chirp(&mut out, at + 0.05, 0.12, 319., 435., 0.054);
    }
    chirp(&mut out, 2.81, 0.69, 265., 968., 0.16);
    chirp(&mut out, 3.49, 0.56, 916., 136., 0.14);
    key_click(&mut out, &mut noise, 4.05, 167., 0.37);
    chirp(&mut out, 4.07, 0.33, 122., 45., 0.28);
    for (at, length, up) in [(4.15, 1.28, false), (16.68, 3.44, true)] {
        let mut phase = 0.;
        for (i, v) in out[(at * rate) as usize..]
            .iter_mut()
            .take((length * rate) as usize)
            .enumerate()
        {
            let x = i as f32 / (length * rate);
            let speed = if up { x } else { 1. - x };
            phase += TAU * (39. + 227. * speed * speed) / rate;
            let gain = (x * TAU * 0.5).sin() * if up { 0.064 } else { 0.17 };
            *v += gain * (phase.sin() + 0.32 * (2.03 * phase).sin() + 0.18 * noise.next());
        }
    }
    // Blinks, flashlight switch, footsteps and the plug seating.
    for at in [6.08, 6.83] {
        chirp(&mut out, at, 0.105, 682., 998., 0.079);
    }
    key_click(&mut out, &mut noise, 7.08, 443., 0.27);
    for at in [
        7.68, 8.02, 8.38, 8.71, 9.11, 9.48, 10.94, 11.29, 11.65, 12.04, 12.46, 12.93,
    ] {
        chirp(&mut out, at, 0.125, 208., 86., 0.104);
    }
    key_click(&mut out, &mut noise, 10.02, 217., 0.19);
    key_click(&mut out, &mut noise, 13.77, 178., 0.29);
    let mut phase = 0.;
    for (i, v) in out[(13.82 * rate) as usize..]
        .iter_mut()
        .take((rate * 1.65) as usize)
        .enumerate()
    {
        let t = i as f32 / rate;
        let wobble = (TAU * 12. * t).sin();
        phase += TAU * (255. + 115. * wobble + 32. * noise.next()) / rate;
        let env = (t * 52.).min(1.) * ((1.65 - t) * 1.36).min(1.);
        *v += env
            * (0.17 * phase.sin()
                + 0.073 * (phase * 3.).sin()
                + (0.12 + 0.092 * wobble) * noise.next());
    }
    chirp(&mut out, 14.55, 0.78, 1150., 231., 0.115);
    chirp(&mut out, 15.76, 0.29, 147., 37., 0.27);
    for (i, hz) in [523., 659., 392., 233.].into_iter().enumerate() {
        chirp(&mut out, 17.34 + i as f32 * 0.62, 0.23, hz, hz, 0.134);
    }
    for (i, hz) in [392., 523., 659., 784.].into_iter().enumerate() {
        chirp(&mut out, 20.04 + i as f32 * 0.17, 0.65, hz, hz, 0.16);
    }
    chirp(&mut out, 21.43, 0.25, 535., 1244., 0.12);
    chirp(&mut out, 22.12, 0.48, 988., 989., 0.14);
    chirp(&mut out, 22.26, 0.69, 1318., 1319., 0.13);
    chirp(&mut out, 23.46, 0.14, 1422., 1757., 0.075);
    out
}

/// The samples of a sound, from -1 to 1.
fn samples(name: &str) -> Option<Vec<f32>> {
    Some(match name {
        "modem" | "crt" => monitor_sound(),
        "thump" => hammer_sound(0),
        "crack" => hammer_sound(1),
        "shatter" => hammer_sound(2),
        "drips" => melt_sound(false),
        "furnace" => melt_sound(true),
        "rain" => code_sound(false),
        "collapse" => code_sound(true),
        "chime" => aquarium_sound(),
        "answer" => space_sound(),
        "leet" => leet_sound(),
        "shipping" => shipping_sound(),
        "pebkac" => pebkac_sound(),
        "picnic" => picnic_sound(),
        "layer8" => layer8_sound(),
        "id10t" => id10t_sound(),
        "fubar" => fubar_sound(),
        "christmas" => christmas_sound(),
        "newyear" => new_year_sound(),
        "dns" => dns_sound(),
        "reboot" => reboot_sound(),
        "alarm" => bug_sound(),
        _ => return None,
    })
}

/// A sound as a WAV file: 16-bit mono PCM.
pub fn wav(name: &str) -> Option<Vec<u8>> {
    let samples = samples(name)?;
    let data = samples.len() as u32 * 2;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&((sample.clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes());
    }
    Some(bytes)
}

/// Writes a sound to the data folder's `sounds` folder and returns its path.
pub fn write_sound(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let bytes = wav(name).ok_or("LinXTerm has no such sound.")?;
    let folder = dir.join("sounds");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!("fun-{name}.wav"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(target_os = "linux")]
static PLAYER: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

/// Plays a sound file without waiting for it: Windows' own player, or on Linux the first of
/// PipeWire's, PulseAudio's or ALSA's players found, run with an argument array. Nothing plays if
/// none is there.
pub fn play(path: &Path) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: the path is a NUL-terminated wide string that lives through the call; the
        // sound is copied by Windows before playing on its own.
        let ok = unsafe {
            PlaySoundW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
        };
        Ok(ok != 0)
    }
    #[cfg(target_os = "linux")]
    {
        stop();
        for player in ["pw-play", "paplay", "aplay"] {
            let found = std::env::var_os("PATH").and_then(|paths| {
                std::env::split_paths(&paths)
                    .map(|p| p.join(player))
                    .find(|p| p.is_file())
            });
            let Some(program) = found else { continue };
            let mut command = std::process::Command::new(program);
            if player == "aplay" {
                command.arg("-q");
            }
            let child = command
                .arg(path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            *PLAYER.lock().unwrap() = Some(child);
            return Ok(true);
        }
        Ok(false)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Ok(false)
    }
}

/// Stops a sound that is playing.
pub fn stop() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::PlaySoundW;
        // SAFETY: a null sound stops whatever this program is playing.
        unsafe {
            PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(mut child) = PLAYER.lock().unwrap().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Whether the system asks for less motion: Windows' animation setting, or GNOME's or KDE's.
pub fn reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
        };
        let mut on: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer it is given.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && on == 0
    }
    #[cfg(target_os = "linux")]
    {
        let read = |program: &str, args: &[&str]| -> Option<String> {
            std::process::Command::new(program)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        if read(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "enable-animations"],
        )
        .is_some_and(|v| v == "false")
        {
            return true;
        }
        ["kreadconfig6", "kreadconfig5"].iter().any(|program| {
            read(
                program,
                &["--group", "KDE", "--key", "AnimationDurationFactor"],
            )
            .is_some_and(|v| v.parse::<f32>().is_ok_and(|f| f == 0.0))
        })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}
