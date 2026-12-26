//! Changes one entry in a JSON settings file by touching only that entry's own characters.
//!
//! Many apps let their settings hold comments and trailing commas. Those are blanked out, at the same
//! length, for reading only: every change is made in the original text, so comments, order, spacing
//! and line ends stay exactly as they were.
use serde_json::{Map, Value};
use std::ops::Range;

const DAMAGED: &str =
    "It is not JSON this understands: it may be damaged, or use a freer way of writing.";

/// The text without its comments, and the comments themselves. Lengths stay the same.
fn without_comments(text: &str) -> (Vec<u8>, Vec<Range<usize>>) {
    let mut bytes = text.as_bytes().to_vec();
    let mut comments = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'/' if matches!(bytes.get(at + 1), Some(b'/' | b'*')) => {
                let line = bytes[at + 1] == b'/';
                let start = at;
                at += 2;
                loop {
                    if at >= bytes.len() {
                        break;
                    }
                    if line && matches!(bytes[at], b'\n' | b'\r') {
                        break;
                    }
                    if !line && bytes[at] == b'*' && bytes.get(at + 1) == Some(&b'/') {
                        at += 2;
                        break;
                    }
                    at += 1;
                }
                for byte in &mut bytes[start..at] {
                    if !matches!(byte, b'\n' | b'\r') {
                        *byte = b' ';
                    }
                }
                comments.push(start..at);
            }
            _ => at += 1,
        }
    }
    (bytes, comments)
}

fn skip_space(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// Blanks commas that have nothing after them.
fn without_trailing_commas(bytes: &[u8]) -> Vec<u8> {
    let mut plain = bytes.to_vec();
    let mut at = 0;
    while at < plain.len() {
        match plain[at] {
            b'"' => at = string_end(&plain, at),
            b',' => {
                if matches!(plain.get(skip_space(&plain, at + 1)), Some(b'}' | b']')) {
                    plain[at] = b' ';
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    plain
}

fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while at < bytes.len() && bytes[at] != b'"' {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

/// A settings file as read: what it means, and where everything in it is.
pub struct Document<'a> {
    text: &'a str,
    /// Without comments, but with every comma still there.
    bytes: Vec<u8>,
    comments: Vec<Range<usize>>,
    pub root: Map<String, Value>,
    /// Where the outermost object starts; none in an empty file.
    start: Option<usize>,
}

struct Member {
    key: String,
    start: usize,
    value: Range<usize>,
}

impl<'a> Document<'a> {
    pub fn read(text: &'a str) -> Result<Self, String> {
        let (mut bytes, comments) = without_comments(text);
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            bytes[..3].fill(b' ');
        }
        let start = skip_space(&bytes, 0);
        if start == bytes.len() {
            return Ok(Self {
                text,
                bytes,
                comments,
                root: Map::new(),
                start: None,
            });
        }
        let root = match serde_json::from_slice(&without_trailing_commas(&bytes)) {
            Ok(Value::Object(root)) => root,
            Ok(_) => return Err("It does not hold the settings object it should.".into()),
            Err(_) => return Err(DAMAGED.into()),
        };
        Ok(Self {
            text,
            bytes,
            comments,
            root,
            start: Some(start),
        })
    }

    /// Where a value that starts here ends. The text was already read as valid.
    fn value_end(&self, start: usize) -> usize {
        match self.bytes[start] {
            b'"' => string_end(&self.bytes, start),
            b'{' | b'[' => {
                let mut depth = 0_usize;
                let mut at = start;
                while at < self.bytes.len() {
                    match self.bytes[at] {
                        b'"' => {
                            at = string_end(&self.bytes, at);
                            continue;
                        }
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                return at + 1;
                            }
                        }
                        _ => {}
                    }
                    at += 1;
                }
                at
            }
            _ => {
                let mut at = start;
                while at < self.bytes.len()
                    && !matches!(self.bytes[at], b',' | b'}' | b']')
                    && !self.bytes[at].is_ascii_whitespace()
                {
                    at += 1;
                }
                at
            }
        }
    }

    fn members(&self, object: usize) -> Vec<Member> {
        let mut found = Vec::new();
        let mut at = skip_space(&self.bytes, object + 1);
        while self.bytes.get(at) == Some(&b'"') {
            let end = string_end(&self.bytes, at);
            let key = serde_json::from_slice(&self.bytes[at..end]).unwrap_or_default();
            let colon = skip_space(&self.bytes, end);
            let value = skip_space(&self.bytes, colon + 1);
            let value_end = self.value_end(value);
            found.push(Member {
                key,
                start: at,
                value: value..value_end,
            });
            at = skip_space(&self.bytes, value_end);
            if self.bytes.get(at) == Some(&b',') {
                at = skip_space(&self.bytes, at + 1);
            }
        }
        found
    }

    /// The one member with this key. Two would leave it unclear which one the app reads.
    fn member(&self, object: usize, key: &str) -> Result<Option<Member>, String> {
        let mut same = self.members(object).into_iter().filter(|m| m.key == key);
        let found = same.next();
        if same.next().is_some() {
            return Err(format!("It has \"{key}\" twice."));
        }
        Ok(found)
    }

    /// How deep the line this is on is indented.
    fn indent_at(&self, at: usize) -> &'a str {
        let line = self.text[..at].rfind('\n').map_or(0, |n| n + 1);
        let rest = self.text[line..].trim_start_matches('\u{feff}');
        &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
    }

    /// One step of this file's own indentation.
    fn unit(&self) -> &'a str {
        self.text
            .lines()
            .find(|line| line.starts_with([' ', '\t']) && !line.trim().is_empty())
            .map_or("  ", |line| &line[..line.len() - line.trim_start().len()])
    }

    fn newline(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// A file written on one line stays on one line.
    fn one_line(&self) -> bool {
        self.start.is_some() && !self.text.trim_end().contains('\n')
    }

    fn render(&self, value: &Value, indent: &str) -> String {
        if self.one_line() {
            return value.to_string();
        }
        let mut bytes = Vec::new();
        let formatter = serde_json::ser::PrettyFormatter::with_indent(self.unit().as_bytes());
        let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, formatter);
        if serde::Serialize::serialize(value, &mut serializer).is_err() {
            return value.to_string();
        }
        String::from_utf8(bytes)
            .unwrap_or_default()
            .replace('\n', &format!("{}{indent}", self.newline()))
    }

    /// Puts `name` at the start of this object.
    fn insert(&self, object: usize, name: &str, value: &Value) -> String {
        let members = self.members(object);
        let close = self.value_end(object) - 1;
        let key = Value::from(name);
        let after = object + 1;
        let (head, tail) = (&self.text[..after], &self.text[after..]);
        if self.one_line() {
            let comma = if members.is_empty() { "" } else { ", " };
            return format!("{head}{key}: {}{comma}{tail}", self.render(value, ""));
        }
        let outer = self.indent_at(object);
        let inner = members
            .first()
            .filter(|m| self.text[after..m.start].contains('\n'))
            .map_or_else(
                || format!("{outer}{}", self.unit()),
                |m| self.indent_at(m.start).to_string(),
            );
        let newline = self.newline();
        let member = format!("{newline}{inner}{key}: {}", self.render(value, &inner));
        if members.is_empty() {
            let gap = &self.text[after..close];
            if gap.trim().is_empty() {
                return format!("{head}{member}{newline}{outer}{}", &self.text[close..]);
            }
            return format!("{head}{member}{tail}");
        }
        if self.text[after..members[0].start].contains('\n') {
            format!("{head}{member},{tail}")
        } else {
            format!("{head}{member},{newline}{inner}{}", tail.trim_start())
        }
    }

    /// The object that `keys` lead to, and which of the keys are not there yet.
    fn walk<'k>(&self, keys: &'k [String]) -> Result<(usize, &'k [String]), String> {
        let mut object = self.start.unwrap_or_default();
        for (depth, key) in keys.iter().enumerate() {
            let Some(member) = self.member(object, key)? else {
                return Ok((object, &keys[depth..]));
            };
            if self.bytes[member.value.start] != b'{' {
                return Err(format!("Its \"{key}\" is not the object it should be."));
            }
            object = member.value.start;
        }
        Ok((object, &[]))
    }

    /// The text with this entry set to `value`, or taken out.
    pub fn with(
        &self,
        keys: &[String],
        name: &str,
        value: Option<&Value>,
    ) -> Result<String, String> {
        let Some(value) = value else {
            return self.without(keys, name);
        };
        if self.start.is_none() {
            let mut whole = value.clone();
            for key in std::iter::once(name).chain(keys.iter().rev().map(String::as_str)) {
                whole = Value::Object(Map::from_iter([(key.to_string(), whole)]));
            }
            // A file of nothing but space or comments keeps those above the settings.
            let kept = self.text.trim_end();
            let newline = self.newline();
            let gap = if kept.trim_start_matches('\u{feff}').is_empty() {
                ""
            } else {
                newline
            };
            return Ok(format!("{kept}{gap}{}{newline}", self.render(&whole, "")));
        }
        let (object, missing) = self.walk(keys)?;
        if let Some((first, rest)) = missing.split_first() {
            let mut whole = Value::Object(Map::from_iter([(name.to_string(), value.clone())]));
            for key in rest.iter().rev() {
                whole = Value::Object(Map::from_iter([(key.clone(), whole)]));
            }
            return Ok(self.insert(object, first, &whole));
        }
        match self.member(object, name)? {
            Some(member) => Ok(format!(
                "{}{}{}",
                &self.text[..member.value.start],
                self.render(value, self.indent_at(member.start)),
                &self.text[member.value.end..]
            )),
            None => Ok(self.insert(object, name, value)),
        }
    }

    fn without(&self, keys: &[String], name: &str) -> Result<String, String> {
        if self.start.is_none() {
            return Ok(self.text.to_string());
        }
        let (object, missing) = self.walk(keys)?;
        if !missing.is_empty() {
            return Ok(self.text.to_string());
        }
        let Some(member) = self.member(object, name)? else {
            return Ok(self.text.to_string());
        };
        let (mut start, mut end) = (member.start, member.value.end);
        let next = skip_space(&self.bytes, end);
        let mut head = self.text[..start].to_string();
        if self.bytes.get(next) == Some(&b',') {
            end = next + 1;
        } else if let Some(comma) = self.bytes[..start]
            .iter()
            .rposition(|b| !b.is_ascii_whitespace())
            .filter(|at| self.bytes[*at] == b',')
        {
            // It was the last one: the comma before it goes too.
            head.remove(comma);
            start -= 1;
        }
        // The whole line goes when nothing else is on it.
        let blank_before = head[head.rfind('\n').map_or(0, |n| n + 1)..]
            .trim()
            .is_empty();
        let rest = &self.text[end..];
        let line_end = rest.find('\n').map_or(rest.len(), |n| n + 1);
        if blank_before && head[..start].contains('\n') && rest[..line_end].trim().is_empty() {
            head.truncate(head.rfind('\n').map_or(0, |n| n + 1));
            end += line_end;
        } else if self.bytes.get(end) == Some(&b' ') {
            end += 1;
        }
        Ok(format!("{head}{}", &self.text[end..]))
    }

    /// The comments outside this entry, for comparing before and after a change.
    pub fn comments_outside(&self, keys: &[String], name: &str) -> Vec<&'a str> {
        let own = self
            .start
            .and_then(|_| self.walk(keys).ok())
            .filter(|(_, missing)| missing.is_empty())
            .and_then(|(object, _)| self.member(object, name).ok().flatten())
            .map(|m| m.start..m.value.end);
        self.comments
            .iter()
            .filter(|c| !own.as_ref().is_some_and(|own| own.contains(&c.start)))
            .map(|c| &self.text[c.clone()])
            .collect()
    }
}
