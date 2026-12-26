//! Changes one entry in a YAML settings file, by its lines.
//!
//! This is not a YAML reader. It knows one layout, the one these apps write: a key at the start of a
//! line, with one server under each indented name. Anything else is left for the person to do.
//! Removing the entry's own lines must give the file as it was, which is checked on every change.

/// Lines, each with its line end.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn silent(line: &str) -> bool {
    let bare = line.trim();
    bare.is_empty() || bare.starts_with('#')
}

/// The key a line starts with, and what follows its colon.
fn key(line: &str) -> Option<(String, &str)> {
    let bare = line.trim();
    if bare.starts_with(['-', '#', '{', '[', '&', '*', '!', '|', '>', '?', '%', '@']) {
        return None;
    }
    if let Some(quote) = bare.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let end = bare[1..].find(quote)? + 1;
        let rest = bare[end + 1..].trim_start().strip_prefix(':')?;
        return Some((bare[1..end].to_string(), rest.trim()));
    }
    let at = bare
        .char_indices()
        .find(|(i, c)| {
            *c == ':' && matches!(bare[i + 1..].chars().next(), None | Some(' ' | '\t'))
        })?
        .0;
    Some((bare[..at].trim_end().to_string(), bare[at + 1..].trim()))
}

fn without_comment(value: &str) -> &str {
    if value.starts_with('#') {
        return "";
    }
    value.find(" #").map_or(value, |at| value[..at].trim_end())
}

/// Where things are: lines of the section, of its entry, and how far names in it are indented.
struct Place {
    section: Option<usize>,
    /// The section holds nothing yet, written on its own line, such as `extensions: {}`.
    empty: bool,
    entry: Option<std::ops::Range<usize>>,
    names: usize,
}

fn place(text: &str, section: &str, name: &str) -> Result<Place, String> {
    let lines = lines(text);
    let unclear = || Err("It writes this in a way this does not edit.".to_string());
    if lines
        .iter()
        .enumerate()
        .any(|(i, l)| l.starts_with("---") && lines[..i].iter().any(|l| !silent(l)))
        || lines.iter().any(|l| {
            let lead = &l[..l.len() - l.trim_start().len()];
            lead.contains('\t') && !l.trim().is_empty()
        })
    {
        return unclear();
    }
    let mut starts = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| indent(l) == 0 && !silent(l) && key(l).is_some_and(|(k, _)| k == section));
    let Some((start, line)) = starts.next() else {
        // Everything at the start of a line must be a key, or this is not the layout it knows.
        if lines.iter().any(|l| {
            indent(l) == 0
                && !silent(l)
                && !l.starts_with("---")
                && !l.starts_with("- ")
                && key(l.trim_start_matches('\u{feff}')).is_none()
        }) {
            return unclear();
        }
        return Ok(Place {
            section: None,
            empty: false,
            entry: None,
            names: 2,
        });
    };
    if starts.next().is_some() {
        return Err(format!("It has \"{section}\" twice."));
    }
    let value = without_comment(key(line).map_or("", |(_, v)| v));
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| !silent(l) && indent(l) == 0)
        .map_or(lines.len(), |(i, _)| i);
    // A list can stand under its key without being indented.
    if lines
        .get(end)
        .is_some_and(|l| l.starts_with('-') && !l.starts_with("---"))
    {
        return unclear();
    }
    let first = lines[start + 1..end].iter().find(|l| !silent(l));
    if matches!(value, "{}" | "null" | "~") && first.is_none() {
        return Ok(Place {
            section: Some(start),
            empty: true,
            entry: None,
            names: 2,
        });
    }
    if !value.is_empty() {
        return unclear();
    }
    let names = first.map_or(2, |l| indent(l));
    if first.is_some_and(|l| key(l).is_none()) {
        return unclear();
    }
    let mut own = (start + 1..end).filter(|i| {
        !silent(lines[*i])
            && indent(lines[*i]) == names
            && key(lines[*i]).is_some_and(|(k, _)| k == name)
    });
    let entry = own.next();
    if own.next().is_some() {
        return Err(format!("It has \"{name}\" twice."));
    }
    let entry = match entry {
        None => None,
        Some(at) => {
            if !without_comment(key(lines[at]).map_or("", |(_, v)| v)).is_empty() {
                return unclear();
            }
            // Blank lines and comments after the entry belong to what follows.
            let last = (at + 1..end)
                .take_while(|i| silent(lines[*i]) || indent(lines[*i]) > names)
                .filter(|i| !silent(lines[*i]))
                .last()
                .unwrap_or(at);
            Some(at..last + 1)
        }
    };
    Ok(Place {
        section: Some(start),
        empty: false,
        entry,
        names,
    })
}

/// One plain or quoted value.
fn scalar(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('"') {
        let mut escaped = false;
        for (at, c) in value.char_indices().skip(1) {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                return serde_json::from_str(&value[..=at])
                    .unwrap_or_else(|_| value[1..at].to_string());
            }
        }
        return value.to_string();
    }
    if let Some(rest) = value.strip_prefix('\'') {
        let rest = without_comment(rest);
        return rest.strip_suffix('\'').unwrap_or(rest).replace("''", "'");
    }
    without_comment(value).to_string()
}

/// The values of a list written on one line.
fn flow(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut item = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in value.trim().trim_start_matches('[').chars() {
        match quote {
            Some(open) => {
                item.push(c);
                if escaped {
                    escaped = false;
                } else if c == '\\' && open == '"' {
                    escaped = true;
                } else if c == open {
                    quote = None;
                }
            }
            None if matches!(c, '"' | '\'') && item.trim().is_empty() => {
                quote = Some(c);
                item = c.to_string();
            }
            None if matches!(c, ',' | ']') => {
                if !item.trim().is_empty() {
                    found.push(scalar(&item));
                }
                item.clear();
                if c == ']' {
                    break;
                }
            }
            None => item.push(c),
        }
    }
    found
}

/// A key of an entry, with its one value or its list.
type Held = (String, Vec<String>);
/// A key to write, with its value as YAML.
type Written = (String, String);

/// What the entry holds: each of its keys, with one value or a list.
pub fn read(text: &str, section: &str, name: &str) -> Result<Option<Vec<Held>>, String> {
    let place = place(text, section, name)?;
    let Some(entry) = place.entry else {
        return Ok(None);
    };
    let lines = lines(text);
    let own = &lines[entry.start + 1..entry.end];
    let Some(depth) = own.iter().find(|l| !silent(l)).map(|l| indent(l)) else {
        return Ok(Some(Vec::new()));
    };
    let mut found: Vec<Held> = Vec::new();
    for line in own.iter().filter(|l| !silent(l)) {
        let bare = line.trim();
        if indent(line) == depth && !bare.starts_with("- ") {
            let Some((key, value)) = key(line) else {
                return Err("It writes this entry in a way this does not edit.".into());
            };
            let values = if value.starts_with('[') {
                flow(value)
            } else if without_comment(value).is_empty() {
                Vec::new()
            } else {
                vec![scalar(value)]
            };
            found.push((key, values));
        } else if let Some((_, values)) = found.last_mut() {
            if let Some(item) = bare.strip_prefix("- ") {
                values.push(scalar(item));
            } else if let Some(last) = values.last_mut() {
                // A long value folded over more lines.
                *last = scalar(&format!("{last} {bare}"));
            }
        }
    }
    Ok(Some(found))
}

/// The entry's own lines. JSON strings are YAML strings too, so they need no other quoting.
pub fn entry_lines(name: &str, values: &[(String, String)], names: usize) -> Vec<String> {
    let mut made = vec![format!("{}{name}:", " ".repeat(names))];
    for (key, value) in values {
        made.push(format!("{}{key}: {value}", " ".repeat(names + 2)));
    }
    made
}

/// The text with this entry's values set, or without it. `defaults` are only written when the entry
/// does not have them; anything else someone put in the entry stays.
pub fn with(
    text: &str,
    section: &str,
    name: &str,
    values: Option<(&[Written], &[Written])>,
) -> Result<String, String> {
    let place = place(text, section, name)?;
    let lines = lines(text);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let joined = |made: Vec<String>| {
        made.iter()
            .map(|l| format!("{l}{newline}"))
            .collect::<String>()
    };
    let Some((required, defaults)) = values else {
        return Ok(match place.entry {
            None => text.to_string(),
            Some(entry) => {
                let left = |l: &&str| !silent(l) && indent(l) > 0;
                let start = place.section.unwrap_or_default();
                let end = lines
                    .iter()
                    .enumerate()
                    .skip(start + 1)
                    .find(|(_, l)| !silent(l) && indent(l) == 0)
                    .map_or(lines.len(), |(i, _)| i);
                let others = lines[start + 1..entry.start].iter().any(&left)
                    || lines[entry.end..end].iter().any(&left);
                let mut result: String = lines[..entry.start].concat();
                if !others {
                    // A key with nothing under it would mean "nothing", not "no servers".
                    let head = lines[start].trim_end();
                    result = format!("{}{head} {{}}{newline}", lines[..start].concat());
                    result.push_str(&lines[start + 1..entry.start].concat());
                }
                result.push_str(&lines[entry.end..].concat());
                result
            }
        });
    };
    let ended = |head: &str| {
        if head.is_empty() || head.ends_with('\n') {
            head.to_string()
        } else {
            format!("{head}{newline}")
        }
    };
    let all: Vec<(String, String)> = required.iter().chain(defaults).cloned().collect();
    let Some(start) = place.section else {
        return Ok(format!(
            "{}{section}:{newline}{}",
            ended(text),
            joined(entry_lines(name, &all, 2))
        ));
    };
    let Some(entry) = place.entry else {
        let head = if place.empty {
            let line = lines[start];
            let colon = line.find(':').unwrap_or(line.len() - 1);
            let rest = line[colon + 1..].trim();
            let comment = rest
                .find('#')
                .map_or(String::new(), |at| format!(" {}", &rest[at..]));
            format!(
                "{}{}:{comment}{newline}",
                lines[..start].concat(),
                &line[..colon]
            )
        } else {
            ended(&lines[..=start].concat())
        };
        return Ok(format!(
            "{head}{}{}",
            joined(entry_lines(name, &all, place.names)),
            lines[start + 1..].concat()
        ));
    };
    let own = &lines[entry.start + 1..entry.end];
    let depth = own
        .iter()
        .find(|l| !silent(l))
        .map_or(place.names + 2, |l| indent(l));
    let mut kept = String::new();
    let mut dropping = false;
    let mut had = Vec::new();
    for line in own {
        if !silent(line) && indent(line) == depth && !line.trim().starts_with("- ") {
            let name = key(line).map(|(k, _)| k).unwrap_or_default();
            dropping = required.iter().any(|(k, _)| *k == name);
            had.push(name);
        }
        if !dropping {
            kept.push_str(&ended(line));
        }
    }
    let mut result = ended(&lines[..=entry.start].concat());
    for (key, value) in required
        .iter()
        .chain(defaults.iter().filter(|(k, _)| !had.contains(k)))
    {
        result.push_str(&format!("{}{key}: {value}{newline}", " ".repeat(depth)));
    }
    result.push_str(&kept);
    result.push_str(&lines[entry.end..].concat());
    Ok(result)
}

/// Every line that is not the entry's, for comparing before and after.
pub fn outside(text: &str, section: &str, name: &str) -> Result<String, String> {
    let place = place(text, section, name)?;
    let lines = lines(text);
    let mut kept: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if place.entry.as_ref().is_some_and(|e| e.contains(&i)) {
            continue;
        }
        if place.section == Some(i) {
            // The section's own line may gain or lose its "nothing here".
            let line = line.replace("{}", "").replace("null", "").replace('~', "");
            kept.push(line.split_whitespace().collect::<Vec<_>>().join(" "));
        } else {
            kept.push(line.trim_end().to_string());
        }
    }
    // A section made for this entry and left with nothing in it means the same as none.
    if let Some(at) = kept.iter().position(|l| *l == format!("{section}:")) {
        if kept[at + 1..].iter().all(|l| l.is_empty()) {
            kept.truncate(at);
        }
    }
    Ok(kept.join("\n").trim_end().to_string())
}
