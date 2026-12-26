//! Changes one entry in a TOML settings file, by its lines.
use super::{Entry, Present, ENTRY_NAME};

/// One table header, without its brackets, if this line is one.
fn header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let close = trimmed.find(']')?;
    let name = trimmed[..close].trim_start_matches('[');
    Some(name.replace(['"', '\'', ' '], ""))
}

const TABLE: &str = "mcp_servers.linxterm";

/// Splits TOML into its lines, marking which belong to this entry's table and those under it. A line
/// inside a multi-line string is never taken for a header.
fn marked(text: &str) -> Vec<(String, Option<String>)> {
    let mut lines = Vec::new();
    let mut in_string: Option<&str> = None;
    let mut table = String::new();
    for line in text.split_inclusive('\n') {
        if in_string.is_none() {
            if let Some(header) = header(line) {
                table = header;
            }
        }
        lines.push((line.to_string(), Some(table.clone())));
        for mark in ["\"\"\"", "'''"] {
            let count = line.matches(mark).count();
            if count % 2 == 1 {
                in_string = match in_string {
                    Some(open) if open == mark => None,
                    None => Some(mark),
                    other => other,
                };
            }
        }
    }
    lines
}

fn is_entry_table(table: &str) -> bool {
    table == TABLE || table.starts_with(&format!("{TABLE}."))
}

/// Refuses forms of TOML that this would not see, rather than add a second, conflicting entry.
fn check(text: &str) -> Result<(), String> {
    for (line, table) in marked(text) {
        let table = table.unwrap_or_default();
        let bare = line.trim().replace(' ', "");
        if header(&line).is_some() {
            continue;
        }
        let elsewhere = (table.is_empty()
            && (bare.starts_with("mcp_servers=") || bare.starts_with("mcp_servers.linxterm")))
            || (table == "mcp_servers"
                && (bare.starts_with("linxterm=") || bare.starts_with("linxterm.")));
        if elsewhere {
            return Err("It writes this entry in a way this does not edit.".into());
        }
    }
    Ok(())
}

/// Whether a list ends on this line. A bracket inside a string does not end it.
fn closes(line: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for c in line.chars() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None if c == ']' => return true,
            None => {}
        }
    }
    false
}

/// The strings in a TOML value, in order.
fn strings(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = value;
    loop {
        let Some(start) = rest.find(['"', '\'']) else {
            return found;
        };
        let quote = rest[start..].chars().next().unwrap_or('"');
        let body = &rest[start + 1..];
        if quote == '\'' {
            let Some(end) = body.find('\'') else {
                return found;
            };
            found.push(body[..end].to_string());
            rest = &body[end + 1..];
        } else {
            let mut end = None;
            let mut escaped = false;
            for (at, c) in body.char_indices() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end = Some(at);
                    break;
                }
            }
            let Some(end) = end else {
                return found;
            };
            let raw = &rest[start..start + end + 2];
            found.push(serde_json::from_str(raw).unwrap_or_else(|_| body[..end].to_string()));
            rest = &body[end + 1..];
        }
    }
}

/// `command` and `args` in this entry's own table, with the lines they take.
fn statements(text: &str) -> (Option<String>, Vec<String>) {
    let mut command = None;
    let mut args = Vec::new();
    let mut open_args = false;
    for (line, table) in marked(text) {
        if table.as_deref() != Some(TABLE) {
            continue;
        }
        let bare = line.trim();
        if open_args {
            args.extend(strings(bare));
            open_args = !closes(bare);
        } else if let Some(value) = bare
            .strip_prefix("command")
            .map(str::trim_start)
            .and_then(|v| v.strip_prefix('='))
        {
            command = strings(value).into_iter().next();
        } else if let Some(value) = bare
            .strip_prefix("args")
            .map(str::trim_start)
            .and_then(|v| v.strip_prefix('='))
        {
            args = strings(value);
            open_args = !closes(value);
        }
    }
    (command, args)
}

pub fn present(text: &str, entry: &Entry) -> Result<Present, String> {
    check(text)?;
    if !marked(text)
        .iter()
        .any(|(line, table)| table.as_deref() == Some(TABLE) && header(line).is_some())
    {
        return Ok(Present::Absent);
    }
    let (command, args) = statements(text);
    let command = command.unwrap_or_default();
    Ok(if entry.matches(&command, &args) {
        Present::Same
    } else {
        Present::Other { command, args }
    })
}

/// Everything in the file but this entry, for comparing before and after.
fn without(text: &str) -> String {
    marked(text)
        .into_iter()
        .filter(|(_, table)| !table.as_deref().is_some_and(is_entry_table))
        .map(|(line, _)| line)
        .collect::<String>()
        .trim_end()
        .to_string()
}

pub fn with(text: Option<&str>, entry: Option<&Entry>) -> Result<String, String> {
    let original = text.unwrap_or("");
    check(original)?;
    let newline = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines = marked(original);
    let has_table = lines
        .iter()
        .any(|(line, table)| table.as_deref() == Some(TABLE) && header(line).is_some());
    let mut result = String::new();
    match (entry, has_table) {
        (Some(entry), true) => {
            // Settings beside these two, such as a timeout, stay where they are.
            let mut in_args = false;
            for (line, table) in &lines {
                if table.as_deref() != Some(TABLE) {
                    result.push_str(line);
                    continue;
                }
                let bare = line.trim();
                if header(line).is_some() {
                    result.push_str(line);
                    if !line.ends_with('\n') {
                        result.push_str(newline);
                    }
                    for statement in entry_lines(entry) {
                        result.push_str(&statement);
                        result.push_str(newline);
                    }
                } else if in_args {
                    in_args = !closes(bare);
                } else if bare
                    .strip_prefix("command")
                    .map(str::trim_start)
                    .is_some_and(|v| v.starts_with('='))
                {
                } else if bare
                    .strip_prefix("args")
                    .map(str::trim_start)
                    .is_some_and(|v| v.starts_with('='))
                {
                    in_args = !closes(bare);
                } else {
                    result.push_str(line);
                }
            }
        }
        (Some(entry), false) => {
            result.push_str(original);
            if !original.is_empty() {
                if !original.ends_with('\n') {
                    result.push_str(newline);
                }
                result.push_str(newline);
            }
            result.push_str(&format!("[{TABLE}]{newline}"));
            for statement in entry_lines(entry) {
                result.push_str(&statement);
                result.push_str(newline);
            }
        }
        (None, _) => {
            for (line, table) in &lines {
                if !table.as_deref().is_some_and(is_entry_table) {
                    result.push_str(line);
                }
            }
        }
    }
    if without(&result) != without(original) {
        return Err("Writing it back would have changed something else in the file.".into());
    }
    Ok(result)
}

fn entry_lines(entry: &Entry) -> [String; 2] {
    let json = |value: serde_json::Value| value.to_string();
    [
        format!("command = {}", json(serde_json::json!(entry.command))),
        format!("args = {}", json(serde_json::json!(entry.args))),
    ]
}

/// The key a line sets, and its value.
fn statement(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
    (!key.is_empty() && key.bytes().all(plain)).then_some((key, value.trim()))
}

/// Where a `[[mcp_servers]]` with this entry's name is, with the tables under it, and whether the file
/// says it has no servers at all, which must go before one is added.
struct Listed {
    own: Option<std::ops::Range<usize>>,
    none: Option<usize>,
}

fn listed(text: &str) -> Result<Listed, String> {
    let lines = marked(text);
    // A line inside a longer string is not a header, though it may look like one.
    let headers: Vec<usize> = (0..lines.len())
        .filter(|i| {
            let (line, table) = &lines[*i];
            header(line).is_some() && header(line) == *table && !in_string(&lines, *i)
        })
        .collect();
    let mut own = None;
    for (n, at) in headers.iter().enumerate() {
        let is_list = lines[*at].0.trim().starts_with("[[");
        if lines[*at].1.as_deref() != Some("mcp_servers") {
            continue;
        }
        if !is_list {
            return Err("It writes its servers in a way this does not edit.".into());
        }
        let body = headers.get(n + 1).copied().unwrap_or(lines.len());
        let named = lines[at + 1..body].iter().any(|(line, _)| {
            statement(line).is_some_and(|(key, value)| {
                key == "name" && strings(value).first().is_some_and(|v| v == ENTRY_NAME)
            })
        });
        if named {
            if own.is_some() {
                return Err(format!("It has \"{ENTRY_NAME}\" twice."));
            }
            let end = headers[n + 1..]
                .iter()
                .copied()
                .find(|i| {
                    !lines[*i]
                        .1
                        .as_deref()
                        .is_some_and(|t| t.starts_with("mcp_servers."))
                })
                .unwrap_or(lines.len());
            own = Some(*at..end);
        }
    }
    let mut none = None;
    for (i, (line, table)) in lines.iter().enumerate() {
        if table.as_deref() == Some("") && line.trim().starts_with("mcp_servers") {
            let empty = statement(line)
                .is_some_and(|(key, value)| key == "mcp_servers" && value.replace(' ', "") == "[]");
            if !empty {
                return Err("It writes its servers in a way this does not edit.".into());
            }
            none = Some(i);
        }
    }
    Ok(Listed { own, none })
}

fn in_string(lines: &[(String, Option<String>)], at: usize) -> bool {
    let mut open: Option<&str> = None;
    for (line, _) in &lines[..at] {
        for mark in ["\"\"\"", "'''"] {
            if line.matches(mark).count() % 2 == 1 {
                open = match open {
                    Some(o) if o == mark => None,
                    None => Some(mark),
                    other => other,
                };
            }
        }
    }
    open.is_some()
}

pub fn list_present(text: &str, entry: &Entry) -> Result<Present, String> {
    let Some(own) = listed(text)?.own else {
        return Ok(Present::Absent);
    };
    let mut command = String::new();
    let mut args = Vec::new();
    let mut in_args = false;
    for (line, table) in &marked(text)[own.start + 1..own.end] {
        if table.as_deref() != Some("mcp_servers") {
            break;
        }
        if in_args {
            args.extend(strings(line));
            in_args = !closes(line);
        } else if let Some((key, value)) = statement(line) {
            match key {
                "command" => command = strings(value).into_iter().next().unwrap_or_default(),
                "args" => {
                    args = strings(value);
                    in_args = !closes(value);
                }
                _ => {}
            }
        }
    }
    Ok(super::compared(entry, command, args))
}

pub fn list_with(text: Option<&str>, entry: Option<&Entry>) -> Result<String, String> {
    let original = text.unwrap_or("");
    let found = listed(original)?;
    let newline = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines = marked(original);
    let mut result = String::new();
    let must = |entry: &Entry| {
        let mut all = vec!["transport = \"stdio\"".to_string()];
        all.extend(entry_lines(entry));
        all.iter()
            .map(|l| format!("{l}{newline}"))
            .collect::<String>()
    };
    for (i, (line, _)) in lines.iter().enumerate() {
        let own = found.own.as_ref().is_some_and(|own| own.contains(&i));
        let replaced = entry.is_some() && found.none == Some(i);
        if !own && !replaced {
            result.push_str(line);
        }
        if found.own.as_ref().is_some_and(|own| own.start == i) {
            let Some(entry) = entry else { continue };
            result.push_str(line);
            result.push_str(&must(entry));
            let own = found.own.clone().unwrap_or_default();
            let mut dropping = false;
            let mut top = true;
            for (line, table) in &lines[own.start + 1..own.end] {
                top &= table.as_deref() == Some("mcp_servers");
                if top && dropping {
                    dropping = !closes(line);
                    continue;
                }
                match statement(line).filter(|_| top) {
                    Some(("transport" | "command" | "url", _)) => {}
                    Some(("args", value)) => dropping = !closes(value),
                    _ => result.push_str(line),
                }
            }
        }
    }
    if let (Some(entry), None) = (entry, &found.own) {
        if !result.is_empty() {
            if !result.ends_with('\n') {
                result.push_str(newline);
            }
            result.push_str(newline);
        }
        result.push_str(&format!(
            "[[mcp_servers]]{newline}name = \"{ENTRY_NAME}\"{newline}{}",
            must(entry)
        ));
    }
    let outside = |text: &str| -> Result<String, String> {
        let found = listed(text)?;
        Ok(marked(text)
            .into_iter()
            .enumerate()
            .filter(|(i, _)| {
                found.none != Some(*i) && !found.own.as_ref().is_some_and(|own| own.contains(i))
            })
            .map(|(_, (line, _))| line)
            .collect::<String>()
            .trim_end()
            .to_string())
    };
    if outside(&result)? != outside(original)? {
        return Err("Writing it back would have changed something else in the file.".into());
    }
    Ok(result)
}
