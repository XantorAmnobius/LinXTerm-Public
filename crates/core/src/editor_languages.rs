//! The editor's languages: which file is which language, what is coloured in it and
//! how its lines are indented. LinXTerm's own are in `editor_languages.json`, and a person's file of
//! the same form, `editor-languages.json` beside the sessions, changes them or adds others.
//!
//! An entry of the person's with the id of one of LinXTerm's changes only the fields it names. Any
//! entry can start as another with `like`. The colouring itself is the window's
//! (`syntax_highlight.h`), whose regular expressions are Perl's; `first_line` is matched here.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BUILT_IN: &str = include_str!("editor_languages.json");
pub const FILE: &str = "editor-languages.json";
const FORMAT: &str = "linxterm-editor-languages";
const MOST_LANGUAGES: usize = 200;
const MOST_WORDS: usize = 5000;
const MOST_RULES: usize = 100;
const LONGEST_PATTERN: usize = 2000;
const LARGEST_FILE: u64 = 2 * 1024 * 1024;

/// What a new file of the person's holds.
pub const STARTING: &str = r#"{
  "format": "linxterm-editor-languages",
  "version": 1,
  "auto_indent": true,
  "colours": {},
  "languages": []
}
"#;

/// Something else to colour: what a regular expression matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(rename = "match")]
    pub pattern: String,
    /// One of the colours, or `#rrggbb`.
    pub colour: String,
    /// Within strings and comments too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over_strings: bool,
}

/// How lines are indented: by how much, and after and before which lines it changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Indent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<bool>,
    /// A line this matches is followed by one a step further in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_after: Option<String>,
    /// A line this matches is followed by one a step back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub less_after: Option<String>,
}

/// One language, as it is written. A field left out is as in the entry it changes or is like.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Language {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    /// File names, with `*` for any part; capitals make no difference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    /// For a file whose name says nothing: a regular expression for its first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_case: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<Vec<String>>,
    /// Keywords besides those it already has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_keywords: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<bool>,
    /// What a string on one line begins and ends with, and one over several lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strings: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_strings: Option<Vec<String>>,
    /// Before a character that does not end the string; empty for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape: Option<String>,
    /// What a comment to the end of its line begins with, and those with an end of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<Vec<String>>,
    /// The comment only counts at the start of a line or after a space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_after_space: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_comments: Option<Vec<(String, String)>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<Rule>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent: Option<Indent>,
}

impl Language {
    /// This entry over another: its own fields, and the other's where it has none.
    fn over(&self, under: &Language) -> Language {
        fn pick<T: Clone>(own: &Option<T>, under: &Option<T>) -> Option<T> {
            own.clone().or_else(|| under.clone())
        }
        let mut keywords = pick(&self.keywords, &under.keywords);
        if let Some(more) = &self.add_keywords {
            keywords
                .get_or_insert_with(Vec::new)
                .extend(more.iter().cloned());
        }
        let indent = match (&self.indent, &under.indent) {
            (Some(own), Some(under)) => Some(Indent {
                size: own.size.or(under.size),
                tabs: own.tabs.or(under.tabs),
                more_after: pick(&own.more_after, &under.more_after),
                less_after: pick(&own.less_after, &under.less_after),
            }),
            (own, under) => pick(own, under),
        };
        Language {
            id: self.id.clone(),
            name: pick(&self.name, &under.name),
            like: None,
            files: pick(&self.files, &under.files),
            first_line: pick(&self.first_line, &under.first_line),
            ignore_case: self.ignore_case.or(under.ignore_case),
            keywords,
            add_keywords: None,
            types: pick(&self.types, &under.types),
            names: pick(&self.names, &under.names),
            numbers: self.numbers.or(under.numbers),
            strings: pick(&self.strings, &under.strings),
            long_strings: pick(&self.long_strings, &under.long_strings),
            escape: pick(&self.escape, &under.escape),
            comments: pick(&self.comments, &under.comments),
            comment_after_space: self.comment_after_space.or(under.comment_after_space),
            block_comments: pick(&self.block_comments, &under.block_comments),
            rules: pick(&self.rules, &under.rules),
            indent,
        }
    }
    fn check(&self, colours: &BTreeMap<String, Colour>) -> Result<(), String> {
        let id = &self.id;
        let word = |s: &str| {
            !s.is_empty()
                && s.len() <= 40
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_+#.".contains(c))
        };
        if !word(id) {
            return Err(format!(
                "The id \u{201c}{id}\u{201d} needs 1 to 40 letters, digits, - or _."
            ));
        }
        let fail = |what: &str| Err(format!("{id}: {what}"));
        if self
            .name
            .as_ref()
            .is_some_and(|n| n.trim().is_empty() || n.chars().count() > 60)
        {
            return fail("its name needs 1 to 60 characters.");
        }
        for list in [
            &self.files,
            &self.keywords,
            &self.add_keywords,
            &self.types,
            &self.names,
            &self.strings,
            &self.long_strings,
            &self.comments,
        ]
        .into_iter()
        .flatten()
        {
            if list.len() > MOST_WORDS || list.iter().any(|w| w.is_empty() || w.len() > 200) {
                return fail("a list has an empty or very long word, or too many.");
            }
        }
        if self.block_comments.iter().flatten().any(|(from, to)| {
            from.is_empty() || to.is_empty() || from.len() > 200 || to.len() > 200
        }) {
            return fail("a block comment needs both its beginning and its end.");
        }
        if self.escape.as_ref().is_some_and(|e| e.chars().count() > 1) {
            return fail("escape is one character, or empty.");
        }
        let indent = self.indent.as_ref();
        if indent
            .and_then(|i| i.size)
            .is_some_and(|n| !(1..=16).contains(&n))
        {
            return fail("indent size is 1 to 16.");
        }
        let rules = self.rules.as_deref().unwrap_or_default();
        if rules.len() > MOST_RULES {
            return fail("it has too many rules.");
        }
        let patterns = rules.iter().map(|r| &r.pattern).chain(
            self.first_line
                .iter()
                .chain(indent.iter().flat_map(|i| &i.more_after))
                .chain(indent.iter().flat_map(|i| &i.less_after)),
        );
        for pattern in patterns {
            if pattern.is_empty() || pattern.len() > LONGEST_PATTERN {
                return fail("an expression is empty or very long.");
            }
        }
        for rule in rules {
            if !hex(&rule.colour) && !colours.contains_key(&rule.colour) {
                return fail(&format!(
                    "the colour \u{201c}{}\u{201d} is neither #rrggbb nor one of {}.",
                    rule.colour,
                    colours.keys().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
        }
        if let Some(pattern) = &self.first_line {
            if let Err(e) = regex::RegexBuilder::new(pattern)
                .size_limit(1 << 20)
                .build()
            {
                return fail(&format!("first_line does not work: {e}"));
            }
        }
        Ok(())
    }
}

fn hex(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A colour on a dark and on a light background.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colour {
    pub dark: String,
    pub light: String,
}

fn yes() -> bool {
    true
}

/// A file of languages, LinXTerm's or the person's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Languages {
    pub format: String,
    pub version: u32,
    /// Enter begins a line where the one before it did, or a step further in or back.
    #[serde(default = "yes")]
    pub auto_indent: bool,
    #[serde(default)]
    pub colours: BTreeMap<String, Colour>,
    #[serde(default)]
    pub languages: Vec<Language>,
}

fn parse(text: &str) -> Result<Languages, String> {
    let read: Languages =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| {
            format!(
                "Line {}, column {}: {}",
                e.line(),
                e.column(),
                e.to_string().split(" at line ").next().unwrap_or_default()
            )
        })?;
    if read.format != FORMAT {
        return Err(format!("Its format is not {FORMAT}."));
    }
    if read.version != 1 {
        return Err("It was made by a newer LinXTerm.".into());
    }
    if read.languages.len() > MOST_LANGUAGES || read.colours.len() > 60 {
        return Err("It has too many languages or colours.".into());
    }
    Ok(read)
}

impl Languages {
    /// LinXTerm's own.
    pub fn built_in() -> Self {
        let own = parse(BUILT_IN).expect("the built-in languages are well formed");
        own.resolve(None).expect("and complete")
    }
    /// LinXTerm's with the text of a person's file over them.
    pub fn with(text: &str) -> Result<Self, String> {
        parse(text)?.resolve(Some(&Self::built_in()))
    }
    /// What the person's file in this folder makes of them, and what is wrong with it if it cannot
    /// be used: LinXTerm's own serve then.
    pub fn load(folder: &Path) -> (Self, Option<String>) {
        let path = Self::path(folder);
        match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::built_in(), None),
            _ => {}
        }
        match crate::workspace::read_text(&path, LARGEST_FILE).and_then(|text| Self::with(&text)) {
            Ok(own) => (own, None),
            Err(problem) => (Self::built_in(), Some(problem)),
        }
    }
    pub fn path(folder: &Path) -> PathBuf {
        folder.join(FILE)
    }
    /// The person's file as it is, or what a new one starts with.
    pub fn text(folder: &Path) -> Result<String, String> {
        let path = Self::path(folder);
        if path.exists() {
            crate::workspace::read_text(&path, LARGEST_FILE)
        } else {
            Ok(STARTING.into())
        }
    }
    /// Keeps the person's file, once it is known to work.
    pub fn save(folder: &Path, text: &str) -> Result<Self, String> {
        if text.len() as u64 > LARGEST_FILE {
            return Err("The file is too large.".into());
        }
        let read = Self::with(text)?;
        crate::workspace::write_text(&Self::path(folder), text)?;
        Ok(read)
    }

    /// Each entry complete by itself, over `under` where it changes one of those. A person's come
    /// first, so that their file names count before LinXTerm's.
    fn resolve(self, under: Option<&Languages>) -> Result<Self, String> {
        let mut colours = under.map(|u| u.colours.clone()).unwrap_or_default();
        for (name, colour) in &self.colours {
            if !hex(&colour.dark) || !hex(&colour.light) {
                return Err(format!(
                    "The colour \u{201c}{name}\u{201d} needs dark and light as #rrggbb."
                ));
            }
            colours.insert(name.clone(), colour.clone());
        }
        let mut done: Vec<Language> = Vec::new();
        for entry in &self.languages {
            entry.check(&colours)?;
            if done.iter().any(|d| d.id == entry.id) {
                return Err(format!("{} is there twice.", entry.id));
            }
            let known = |id: &str| {
                done.iter()
                    .find(|d| d.id == id)
                    .or_else(|| under.and_then(|u| u.languages.iter().find(|d| d.id == id)))
            };
            let base = match &entry.like {
                Some(like) => {
                    let mut base = known(like)
                        .ok_or_else(|| {
                            format!(
                                "{}: there is no {like} before it for it to be like.",
                                entry.id
                            )
                        })?
                        .clone();
                    // What a file is called is each language's own.
                    base.name = None;
                    base.files = None;
                    base.first_line = None;
                    base
                }
                None => known(&entry.id).cloned().unwrap_or_default(),
            };
            let mut whole = entry.over(&base);
            whole.name.get_or_insert_with(|| entry.id.clone());
            done.push(whole);
        }
        if let Some(under) = under {
            for language in &under.languages {
                if !done.iter().any(|d| d.id == language.id) {
                    done.push(language.clone());
                }
            }
        }
        Ok(Self {
            colours,
            languages: done,
            ..self
        })
    }

    /// The language of a file by its name, or by its first line when the name says nothing. An
    /// exact name counts before one with a `*`, and a longer pattern before a shorter one.
    pub fn detect(&self, name: &str, first_line: &str) -> Option<&Language> {
        let name = name.to_lowercase();
        let mut best: Option<(usize, &Language)> = None;
        for language in &self.languages {
            for pattern in language.files.iter().flatten() {
                let pattern = pattern.to_lowercase();
                if !fits(&pattern, &name) {
                    continue;
                }
                let worth = pattern.len() + if pattern.contains('*') { 0 } else { 1000 };
                if best.is_none_or(|(most, _)| worth > most) {
                    best = Some((worth, language));
                }
            }
        }
        if let Some((_, language)) = best {
            return Some(language);
        }
        let first: String = first_line.chars().take(200).collect();
        self.languages.iter().find(|language| {
            language
                .first_line
                .as_deref()
                .and_then(|p| regex::RegexBuilder::new(p).size_limit(1 << 20).build().ok())
                .is_some_and(|r| r.is_match(&first))
        })
    }
}

/// Whether a name fits a pattern in which `*` stands for any part of it.
fn fits(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = name.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}
