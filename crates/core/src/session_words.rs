//! A saved session in words. An agent can ask to save or open one, and a person agrees
//! to what they are shown: not only its name and address, but the command it runs, the tunnels that
//! start with it, and what a change to it takes away, such as a database session's read-only guard.
use crate::{Session, Settings, TunnelStart};
use serde_json::Value;
use std::collections::BTreeMap;

const PARTS: [&str; 10] = [
    "name",
    "folder",
    "host",
    "port",
    "settings",
    "vpn",
    "tunnels",
    "reconnect",
    "terminal",
    "id",
];

fn put(label: String, value: &Value, out: &mut Vec<(String, String)>) {
    let said = match value {
        Value::Null => return,
        Value::Bool(on) => if *on { "on" } else { "off" }.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(text) if text.is_empty() => return,
        Value::String(text) if label.ends_with(" start") => match text.as_str() {
            "launch" => "by itself, each time LinXTerm starts".into(),
            "connect" => "with the session".into(),
            other => other.into(),
        },
        Value::String(text) => text.clone(),
        Value::Array(items) if items.is_empty() => return,
        Value::Array(items) if items.iter().all(|i| !i.is_object() && !i.is_array()) => items
            .iter()
            .map(|i| i.as_str().map_or_else(|| i.to_string(), String::from))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Array(items) => {
            for (n, item) in items.iter().enumerate() {
                let name = item["name"].as_str().map_or_else(
                    || (n + 1).to_string(),
                    |name| format!("\u{201c}{name}\u{201d}"),
                );
                put(format!("{label} {name}"), item, out);
            }
            return;
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                // These only group what is in them, and a tunnel's name is in its label.
                let grouping = matches!(key.as_str(), "options" | "forward");
                if key == "name" && !label.is_empty() {
                    continue;
                }
                let own = key.replace('_', " ");
                put(
                    match (label.is_empty(), grouping) {
                        (_, true) => label.clone(),
                        (true, false) => own,
                        (false, false) => format!("{label} {own}"),
                    },
                    value,
                    out,
                );
            }
            return;
        }
    };
    out.push((label, said));
}

fn lines(session: &Session) -> Vec<(String, String)> {
    let value = serde_json::to_value(session).unwrap_or_default();
    let mut out = Vec::new();
    for part in PARTS {
        let label = match part {
            "settings" => "",
            "vpn" => "VPN",
            "tunnels" => "tunnel",
            other => other,
        };
        put(label.into(), &value[part], &mut out);
    }
    // Whatever a later LinXTerm adds to a session is said too.
    for (key, value) in value.as_object().into_iter().flatten() {
        if !PARTS.contains(&key.as_str()) {
            put(key.replace('_', " "), value, &mut out);
        }
    }
    out
}

/// What a new session holds beyond its name, folder and address, a line each.
pub fn written_out(session: &Session) -> Vec<String> {
    let mut plain = session.clone();
    plain.terminal = Default::default();
    plain.reconnect = Default::default();
    let usual: Vec<(String, String)> = lines(&plain)
        .into_iter()
        .filter(|(label, _)| label.starts_with("terminal ") || label.starts_with("reconnect "))
        .collect();
    lines(session)
        .into_iter()
        .filter(|line| {
            !matches!(
                line.0.as_str(),
                "id" | "name" | "folder" | "host" | "port" | "protocol" | "username"
            ) && line.1 != "off"
                && !usual.contains(line)
        })
        .map(|(label, said)| format!("{label}: {said}"))
        .collect()
}

/// What saving `after` over `before` alters, a line each.
pub fn changes(before: &Session, after: &Session) -> Vec<String> {
    let old = lines(before);
    let held: BTreeMap<&str, &str> = old.iter().map(|(l, s)| (l.as_str(), s.as_str())).collect();
    let new = lines(after);
    let mut out: Vec<String> = new
        .iter()
        .filter_map(|(label, said)| match held.get(label.as_str()) {
            Some(was) if was == said => None,
            None if said == "off" => None,
            None => Some(format!("{label}: {said}")),
            Some(was) => Some(format!("{label}: {was} \u{2192} {said}")),
        })
        .collect();
    out.extend(
        old.iter()
            .filter(|(label, was)| was != "off" && !new.iter().any(|(l, _)| l == label))
            .map(|(label, was)| {
                let now = if was == "on" { "off" } else { "none" };
                format!("{label}: {was} \u{2192} {now}")
            }),
    );
    out
}

/// What opening a session does besides connecting, to follow "open saved … session …".
pub fn opening(session: &Session, startup_macro: Option<&str>) -> String {
    let mut out = String::new();
    let command = match &session.settings {
        Settings::Ssh { options, .. } => options.command.as_str(),
        Settings::Rsh { command, .. } => command.as_str(),
        Settings::Rdp { options, .. } => options.start_program.as_str(),
        _ => "",
    };
    if !command.is_empty() {
        out.push_str(&format!(". It runs: {command}"));
    }
    match &session.settings {
        Settings::Shell { program, .. } if !program.is_empty() => {
            out.push_str(&format!(". It runs {program} on this computer"));
        }
        Settings::Shell { .. } | Settings::Wsl { .. } => {
            out.push_str(". It is a shell on this computer");
        }
        _ => {}
    }
    if let Some(name) = startup_macro {
        out.push_str(&format!(". Once it is signed in, macro {name} runs"));
    }
    let started: Vec<&str> = session
        .tunnels
        .iter()
        .filter(|t| t.start == TunnelStart::Connect)
        .map(|t| t.name.as_str())
        .collect();
    if !started.is_empty() {
        out.push_str(&format!(
            ". These tunnels start with it: {}",
            started.join(", ")
        ));
    }
    out
}
