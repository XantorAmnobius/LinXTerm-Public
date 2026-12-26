//! Highlighting in terminals: word lists and regular expressions that
//! colour what they match on the screen. Display only: what is sent, logged, copied or read by
//! agents is unchanged. Matching uses the `regex` crate, whose time grows only with the text, so no
//! pattern can freeze a terminal, and patterns are size-limited when they are built.
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub const MOST_SETS: usize = 32;
pub const MOST_RULES: usize = 64;
pub const MOST_WORDS: usize = 256;
pub const MOST_PATTERN: usize = 1024;
/// The tester's sample, and how many matches it shows.
pub const MOST_SAMPLE: usize = 65_536;
pub const MOST_MATCHES: usize = 2_000;
const SIZE_LIMIT: usize = 1 << 20;

fn yes() -> bool {
    true
}
fn is_true(value: &bool) -> bool {
    *value
}
fn is_false(value: &bool) -> bool {
    !*value
}

/// One thing to colour: a list of words, or a regular expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub case_sensitive: bool,
    /// Only where the match is not part of a longer word.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub whole_word: bool,
    /// `#rrggbb`, or empty to keep the text's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub foreground: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub background: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
}

/// Rules under one name, switched on or off together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSet {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Highlighting {
    pub sets: Vec<RuleSet>,
    /// Colour only text the program left in the terminal's own colours, so that colours a
    /// program chose, such as those of `ls`, stay as they are.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub keep_program_colors: bool,
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

fn rule(name: &str, foreground: &str, bold: bool) -> Rule {
    Rule {
        name: name.into(),
        enabled: true,
        words: Vec::new(),
        pattern: String::new(),
        case_sensitive: false,
        whole_word: true,
        foreground: foreground.into(),
        background: String::new(),
        bold,
        underline: false,
    }
}

impl Default for Highlighting {
    /// LinXTerm's own starter sets: problems and warnings on, the rest ready to switch on.
    fn default() -> Self {
        let set = |id: &str, name: &str, on: bool, rules: Vec<Rule>| RuleSet {
            id: id.into(),
            name: name.into(),
            on,
            rules,
        };
        Self {
            sets: vec![
                set(
                    "problems",
                    "Problems",
                    true,
                    vec![Rule {
                        words: words(&[
                            "error",
                            "errors",
                            "failed",
                            "failure",
                            "fatal",
                            "denied",
                            "refused",
                            "critical",
                            "panic",
                            "unreachable",
                            "not found",
                        ]),
                        ..rule("Problem words", "#ff6b6b", true)
                    }],
                ),
                set(
                    "warnings",
                    "Warnings",
                    true,
                    vec![Rule {
                        words: words(&[
                            "warning",
                            "warnings",
                            "warn",
                            "deprecated",
                            "timeout",
                            "timed out",
                            "retrying",
                        ]),
                        ..rule("Warning words", "#f0b44c", false)
                    }],
                ),
                set(
                    "success",
                    "Success",
                    false,
                    vec![Rule {
                        words: words(&["ok", "success", "successful", "succeeded", "passed"]),
                        ..rule("Success words", "#7ccf7c", false)
                    }],
                ),
                set(
                    "addresses",
                    "Addresses",
                    false,
                    vec![
                        Rule {
                            pattern:
                                r"(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\.(?:25[0-5]|2[0-4]\d|1?\d?\d)){3}"
                                    .into(),
                            ..rule("IPv4 addresses", "#6cc6e8", false)
                        },
                        Rule {
                            pattern: r"[0-9a-f]{2}(?::[0-9a-f]{2}){5}".into(),
                            ..rule("MAC addresses", "#6cc6e8", false)
                        },
                    ],
                ),
                set(
                    "dates",
                    "Dates and times",
                    false,
                    vec![Rule {
                        pattern: r"\d{4}-\d{2}-\d{2}(?:[ T]\d{2}:\d{2}(?::\d{2})?)?".into(),
                        ..rule("Dates", "#c49ae6", false)
                    }],
                ),
            ],
            keep_program_colors: true,
        }
    }
}

fn hex(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn plain_name(value: &str, what: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > 80 || value.chars().any(char::is_control)
    {
        return Err(format!("Name the {what} in 1 to 80 characters."));
    }
    Ok(())
}

impl Rule {
    pub fn validate(&self) -> Result<(), String> {
        plain_name(&self.name, "rule")?;
        match (self.words.is_empty(), self.pattern.is_empty()) {
            (false, true) => {
                if self.words.len() > MOST_WORDS {
                    return Err(format!("A rule lists at most {MOST_WORDS} words."));
                }
                if self.words.iter().any(|w| {
                    w.trim().is_empty()
                        || w.chars().count() > 200
                        || w.chars().any(char::is_control)
                }) {
                    return Err(format!(
                        "Rule {}: each word is 1 to 200 characters.",
                        self.name
                    ));
                }
            }
            (true, false) => {
                if self.pattern.len() > MOST_PATTERN {
                    return Err(format!("A pattern is at most {MOST_PATTERN} characters."));
                }
            }
            _ => {
                return Err(format!(
                    "Rule {}: give a list of words or a pattern.",
                    self.name
                ))
            }
        }
        for color in [&self.foreground, &self.background] {
            if !color.is_empty() && !hex(color) {
                return Err(format!("Rule {}: colours are #rrggbb.", self.name));
            }
        }
        if self.foreground.is_empty() && self.background.is_empty() && !self.bold && !self.underline
        {
            return Err(format!(
                "Rule {}: choose a colour, bold or underline.",
                self.name
            ));
        }
        self.regex().map(|_| ())
    }

    /// The expression this rule matches with.
    fn source(&self) -> String {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if self.words.is_empty() {
            if self.whole_word {
                format!(r"\b(?:{})\b", self.pattern)
            } else {
                self.pattern.clone()
            }
        } else {
            // Longer words first, so that "errors" is not cut to "error".
            let mut list: Vec<&String> = self.words.iter().collect();
            list.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
            let parts: Vec<String> = list
                .iter()
                .map(|w| {
                    let w = w.trim();
                    let mut part = regex::escape(w);
                    // \b only where the word itself starts or ends with a letter or digit.
                    if self.whole_word && word(w.chars().next()) {
                        part = format!(r"\b{part}");
                    }
                    if self.whole_word && word(w.chars().last()) {
                        part = format!(r"{part}\b");
                    }
                    part
                })
                .collect();
            format!("(?:{})", parts.join("|"))
        }
    }

    fn regex(&self) -> Result<regex::Regex, String> {
        regex::RegexBuilder::new(&self.source())
            .case_insensitive(!self.case_sensitive)
            .size_limit(SIZE_LIMIT)
            .dfa_size_limit(SIZE_LIMIT)
            .build()
            .map_err(|e| match e {
                regex::Error::CompiledTooBig(_) => {
                    format!("Rule {}: the pattern is too large.", self.name)
                }
                other => format!("Rule {}: {}", self.name, first_line(&other.to_string())),
            })
    }
}

fn first_line(text: &str) -> String {
    // The regex crate's message points at the pattern on lines of its own; the last line says what.
    text.lines()
        .rev()
        .find(|l| l.trim_start().starts_with("error:"))
        .map(|l| l.trim().trim_start_matches("error:").trim().to_string())
        .unwrap_or_else(|| text.lines().next().unwrap_or("").to_string())
}

impl Highlighting {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.sets.len() > MOST_SETS {
            return Err(format!("Keep at most {MOST_SETS} highlighting sets."));
        }
        let mut ids = Vec::new();
        for set in &self.sets {
            if !set_id(&set.id) || ids.contains(&&set.id) {
                return Err("Each highlighting set needs its own id.".into());
            }
            ids.push(&set.id);
            plain_name(&set.name, "set")?;
            if set.rules.len() > MOST_RULES {
                return Err(format!("A set holds at most {MOST_RULES} rules."));
            }
            for rule in &set.rules {
                rule.validate()?;
            }
        }
        Ok(())
    }
    pub fn compile(&self) -> Result<Highlighter, String> {
        let mut rules = Vec::new();
        for set in self.sets.iter().filter(|s| s.on) {
            for rule in set.rules.iter().filter(|r| r.enabled) {
                rules.push((
                    rule.regex()?,
                    Look {
                        foreground: (!rule.foreground.is_empty())
                            .then(|| rule.foreground.to_lowercase()),
                        background: (!rule.background.is_empty())
                            .then(|| rule.background.to_lowercase()),
                        bold: rule.bold,
                        underline: rule.underline,
                    },
                ));
            }
        }
        Ok(Highlighter {
            rules,
            keep_program_colors: self.keep_program_colors,
        })
    }
}

/// How matched text is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
    pub underline: bool,
}

#[derive(Debug)]
pub struct Highlighter {
    rules: Vec<(regex::Regex, Look)>,
    pub keep_program_colors: bool,
}

impl Highlighter {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
    pub fn look(&self, rule: usize) -> &Look {
        &self.rules[rule].1
    }
    /// For each character of a line, the first rule that matched it, if any.
    pub fn marks(&self, line: &str) -> Vec<Option<usize>> {
        let starts: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
        let mut marks = vec![None; starts.len()];
        for (index, (regex, _)) in self.rules.iter().enumerate() {
            for found in regex.find_iter(line).filter(|m| !m.is_empty()) {
                let first = starts.partition_point(|&s| s < found.start());
                let end = starts.partition_point(|&s| s < found.end());
                for mark in &mut marks[first..end] {
                    mark.get_or_insert(index);
                }
            }
        }
        marks
    }
}

/// The highlighter for these settings, built once and shared by every terminal using them.
/// None when nothing is switched on, or when the settings do not build.
pub fn shared(settings: &Highlighting) -> Option<Arc<Highlighter>> {
    static BUILT: Mutex<Option<(Highlighting, Option<Arc<Highlighter>>)>> = Mutex::new(None);
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((kept, highlighter)) = built.as_ref() {
        if kept == settings {
            return highlighter.clone();
        }
    }
    let highlighter = settings
        .compile()
        .ok()
        .filter(|h| !h.is_empty())
        .map(Arc::new);
    *built = Some((settings.clone(), highlighter.clone()));
    highlighter
}

/// What a highlighting file is called in its `format`, and the largest one read.
pub const SETS_FORMAT: &str = "linxterm-highlighting";
const MOST_SETS_FILE: usize = 1 << 20;

/// Whether this is the form of a set's id.
pub fn set_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Highlighting {
    /// The settings a session uses when it chooses its own sets: exactly those are on, the others
    /// off, whatever Settings says. Ids no longer here are passed over.
    pub fn with_sets(&self, chosen: &[String]) -> Highlighting {
        let mut own = self.clone();
        for set in &mut own.sets {
            set.on = chosen.contains(&set.id);
        }
        own
    }
    /// The sets named, or every set when none is named, as a file of their own to share.
    pub fn export_sets(&self, ids: &[String]) -> Result<String, String> {
        let sets: Vec<&RuleSet> = self
            .sets
            .iter()
            .filter(|s| ids.is_empty() || ids.contains(&s.id))
            .collect();
        if sets.is_empty() {
            return Err("Choose a highlighting set to export.".into());
        }
        serde_json::to_string_pretty(
            &serde_json::json!({"format":SETS_FORMAT,"version":1,"sets":sets}),
        )
        .map_err(|e| e.to_string())
    }
    /// Adds the sets of a highlighting file, each checked as the window checks its own. A set
    /// whose id is taken gets one of its own, and its name says it was imported if that is taken
    /// too. Returns the names added; nothing is added when any set is refused.
    pub fn import_sets(&mut self, text: &str) -> Result<Vec<String>, String> {
        if text.len() > MOST_SETS_FILE {
            return Err("A highlighting file is at most 1 MiB.".into());
        }
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|_| "This is not a highlighting file.".to_string())?;
        if value["format"] != SETS_FORMAT {
            return Err("This is not a highlighting file.".into());
        }
        if value["version"].as_u64() != Some(1) {
            return Err("This highlighting file is from a newer LinXTerm.".into());
        }
        let sets: Vec<RuleSet> = serde_json::from_value(value["sets"].clone())
            .map_err(|e| format!("The highlighting file is damaged: {e}"))?;
        if sets.is_empty() {
            return Err("The highlighting file has no sets.".into());
        }
        let mut merged = self.clone();
        let mut added = Vec::new();
        for mut set in sets {
            if merged.sets.iter().any(|s| s.id == set.id) || !set_id(&set.id) {
                let stem: String = set
                    .id
                    .chars()
                    .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
                    .take(30)
                    .collect();
                let stem = if stem.is_empty() {
                    "imported".to_string()
                } else {
                    stem
                };
                set.id = (2..)
                    .map(|n| format!("{stem}-{n}"))
                    .find(|id| !merged.sets.iter().any(|s| &s.id == id))
                    .unwrap_or_default();
            }
            if merged.sets.iter().any(|s| s.name == set.name) {
                let name: String = set.name.chars().take(68).collect();
                set.name = format!("{name} (imported)");
            }
            added.push(set.name.clone());
            merged.sets.push(set);
        }
        merged.validate()?;
        *self = merged;
        Ok(added)
    }
}

/// What the tester shows: where a rule matches a sample, by character offsets, or why it cannot.
pub fn try_rule(rule: &Rule, sample: &str) -> Result<Vec<(usize, usize)>, String> {
    if sample.len() > MOST_SAMPLE {
        return Err("Test with at most 64 KiB of sample text.".into());
    }
    let mut probe = rule.clone();
    if probe.name.trim().is_empty() {
        probe.name = "Test".into();
    }
    if probe.foreground.is_empty() && probe.background.is_empty() && !probe.bold {
        probe.underline = true;
    }
    probe.validate()?;
    let regex = probe.regex()?;
    let mut found = Vec::new();
    let mut chars_before = 0;
    // Matched a line at a time, as on the screen.
    for line in sample.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        for m in regex.find_iter(body).filter(|m| !m.is_empty()) {
            let start = chars_before + body[..m.start()].chars().count();
            let end = start + body[m.start()..m.end()].chars().count();
            found.push((start, end));
            if found.len() >= MOST_MATCHES {
                return Ok(found);
            }
        }
        chars_before += line.chars().count();
    }
    Ok(found)
}

/// A plain account of each part of a pattern, for people learning regular expressions.
pub fn explain(pattern: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut literal = String::new();
    let flush = |out: &mut Vec<(String, String)>, literal: &mut String| {
        if !literal.is_empty() {
            let text = std::mem::take(literal);
            let meaning = format!("the text \"{text}\" exactly");
            out.push((text, meaning));
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let (token, meaning): (String, String) = match c {
            '\\' if i + 1 < chars.len() => {
                let next = chars[i + 1];
                i += 1;
                let meaning = match next {
                    'd' => "a digit, 0 to 9".to_string(),
                    'D' => "any character that is not a digit".into(),
                    'w' => "a word character: a letter, a digit or _".into(),
                    'W' => "any character that is not a word character".into(),
                    's' => "a space, tab or other white space".into(),
                    'S' => "any character that is not white space".into(),
                    'b' => "a word boundary: where a word starts or ends".into(),
                    'B' => "a place that is not a word boundary".into(),
                    'n' => "a new line".into(),
                    't' => "a tab".into(),
                    other => {
                        literal.push(other);
                        i += 1;
                        continue;
                    }
                };
                (format!("\\{next}"), meaning)
            }
            '.' => (".".into(), "any one character".into()),
            '*' => (
                "*".into(),
                "the part before, any number of times, or not at all".into(),
            ),
            '+' => ("+".into(), "the part before, once or more".into()),
            '?' => (
                "?".into(),
                "the part before, or nothing: it is optional".into(),
            ),
            '^' => ("^".into(), "the start of the line".into()),
            '$' => ("$".into(), "the end of the line".into()),
            '|' => (
                "|".into(),
                "or: either the part before or the part after".into(),
            ),
            '{' => {
                let end = chars[i..].iter().position(|&c| c == '}').map(|p| i + p);
                match end {
                    Some(end) => {
                        let inside: String = chars[i + 1..end].iter().collect();
                        let meaning = match inside.split_once(',') {
                            None => format!("the part before, exactly {inside} times"),
                            Some((low, "")) => format!("the part before, {low} times or more"),
                            Some((low, high)) => {
                                format!("the part before, {low} to {high} times")
                            }
                        };
                        let token = format!("{{{inside}}}");
                        i = end;
                        (token, meaning)
                    }
                    None => ("{".into(), "a { with no closing }".into()),
                }
            }
            '[' => {
                let mut end = i + 1;
                if chars.get(end) == Some(&'^') {
                    end += 1;
                }
                if chars.get(end) == Some(&']') {
                    end += 1;
                }
                while end < chars.len() && chars[end] != ']' {
                    if chars[end] == '\\' {
                        end += 1;
                    }
                    end += 1;
                }
                let token: String = chars[i..(end + 1).min(chars.len())].iter().collect();
                let negated = token.starts_with("[^");
                let inside = token
                    .trim_start_matches('[')
                    .trim_start_matches('^')
                    .trim_end_matches(']');
                let meaning = if negated {
                    format!("one character that is not one of: {inside}")
                } else {
                    format!("one character from: {inside}")
                };
                i = end;
                (token, meaning)
            }
            '(' => {
                if chars.get(i + 1) == Some(&'?') {
                    let rest: String = chars[i..].iter().take(4).collect();
                    if rest.starts_with("(?:") {
                        i += 2;
                        ("(?:".into(), "a group, kept together".into())
                    } else if rest.starts_with("(?i") {
                        let end = chars[i..]
                            .iter()
                            .position(|&c| c == ')' || c == ':')
                            .map_or(i, |p| i + p);
                        let token: String = chars[i..=end.min(chars.len() - 1)].iter().collect();
                        i = end;
                        (token, "ignore upper and lower case from here".into())
                    } else {
                        ("(?".into(), "a group with options".into())
                    }
                } else {
                    (
                        "(".into(),
                        "the start of a group: its parts are kept together".into(),
                    )
                }
            }
            ')' => (")".into(), "the end of the group".into()),
            other => {
                literal.push(other);
                i += 1;
                continue;
            }
        };
        flush(&mut out, &mut literal);
        out.push((token, meaning));
        i += 1;
    }
    flush(&mut out, &mut literal);
    out
}
