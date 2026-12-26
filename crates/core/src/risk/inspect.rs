//! Undoes the ways a command line can hide what it runs, before anything judges it.
//!
//! Every reading of a line is kept: the line as typed, the line with its disguise removed, and
//! whatever it decodes and runs. Each reading is split into simple commands by the same reader the
//! approval rules use, so the risk meter and the rules see one line the same way.
use crate::approvals::{self, Command};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// How deep encoded text inside encoded text is followed.
const MOST_LAYERS: usize = 4;
/// A line longer than this is not unpacked further; it counts as unclear.
const MOST_BYTES: usize = 16 * 1024;
/// What a line may grow to with its aliases and variables written out. Without a limit, a few short
/// lines could name each other until they filled this computer's memory.
const MOST_WRITTEN_OUT: usize = 4 * MOST_BYTES;
const MOST_READINGS: usize = 24;

/// What a line came to once its disguise was undone.
#[derive(Debug, Clone, Default)]
pub struct Inspected {
    /// Each reading, in lower case with the disguise removed, the line itself first.
    pub readings: Vec<String>,
    /// The simple commands of every reading.
    pub commands: Vec<Command>,
    /// Why some part could not be read, from the shell reader.
    pub unclear: Vec<String>,
    /// Layers of encoded text that were decoded.
    pub decoded: usize,
    /// Each kind of disguise found, such as "quotes inside a command's name".
    pub disguises: Vec<&'static str>,
    /// Text that was decoded and then run, rather than only shown.
    pub hidden_run: bool,
    /// A longest word that looks random, as encoded or encrypted text does.
    pub random_text: bool,
}

impl Inspected {
    pub fn text(&self) -> String {
        self.readings.join("\n")
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a fixed pattern"))
}

/// Standard and URL-safe base64, ignoring white space. `None` for anything else.
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    let mut seen = 0usize;
    for c in text.chars() {
        let value = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            '=' => break,
            c if c.is_whitespace() => continue,
            _ => return None,
        };
        seen += 1;
        bits = (bits << 6) | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    (seen >= 4).then_some(out)
}

/// Decoded bytes as text, trying UTF-16LE (PowerShell's encoded commands) when the bytes look like it.
fn as_text(bytes: &[u8]) -> Option<String> {
    let utf16 = bytes.len() >= 4
        && bytes.len().is_multiple_of(2)
        && bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count() * 2 >= bytes.len() / 2;
    let text = if utf16 {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16(&units).ok()?
    } else {
        String::from_utf8(bytes.to_vec()).ok()?
    };
    let printable = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .count();
    (printable * 10 >= text.chars().count() * 9 && !text.trim().is_empty()).then_some(text)
}

fn hex_escapes(text: &str) -> Option<String> {
    static HEX: OnceLock<Regex> = OnceLock::new();
    let hex = re(&HEX, r"(?:\\x[0-9a-fA-F]{2}){3,}");
    if !hex.is_match(text) {
        return None;
    }
    let decoded = hex.replace_all(text, |caps: &regex::Captures| {
        let bytes: Vec<u8> = caps[0]
            .split("\\x")
            .filter(|s| !s.is_empty())
            .filter_map(|s| u8::from_str_radix(s, 16).ok())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    });
    Some(decoded.into_owned())
}

/// Shannon entropy in bits per character.
fn entropy(word: &str) -> f64 {
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    for c in word.chars() {
        *counts.entry(c).or_default() += 1;
    }
    let n = word.chars().count() as f64;
    counts
        .values()
        .map(|&k| {
            let p = k as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// Removes disguise that changes nothing about what runs, recording each kind found.
fn undisguise(
    line: &str,
    variables: &BTreeMap<String, String>,
    marks: &mut Vec<&'static str>,
) -> (String, bool) {
    static CARET: OnceLock<Regex> = OnceLock::new();
    static TICK: OnceLock<Regex> = OnceLock::new();
    static IFS: OnceLock<Regex> = OnceLock::new();
    static CONCAT: OnceLock<Regex> = OnceLock::new();
    static CONCAT2: OnceLock<Regex> = OnceLock::new();
    static SPLICE: OnceLock<Regex> = OnceLock::new();
    static ESCAPE: OnceLock<Regex> = OnceLock::new();
    static BRACE: OnceLock<Regex> = OnceLock::new();
    static ASSIGN: OnceLock<Regex> = OnceLock::new();
    static VAR: OnceLock<Regex> = OnceLock::new();
    let mut text = line.to_string();
    let mark = |marks: &mut Vec<&'static str>, kind: &'static str| {
        if !marks.contains(&kind) {
            marks.push(kind);
        }
    };
    // cmd's caret escapes: s^c q^c.
    let caret = re(&CARET, r"([A-Za-z0-9])\^([A-Za-z0-9])");
    if caret.is_match(&text) {
        mark(marks, "cmd escape characters inside words");
        while caret.is_match(&text) {
            text = caret.replace_all(&text, "$1$2").into_owned();
        }
    }
    // PowerShell's backtick escapes inside a word: I`nv`oke.
    let tick = re(&TICK, r"([A-Za-z])`([A-Za-z])");
    if tick.is_match(&text) && !text.contains("$(") {
        mark(marks, "PowerShell escape characters inside words");
        while tick.is_match(&text) {
            text = tick.replace_all(&text, "$1$2").into_owned();
        }
    }
    // PowerShell's joined strings: 'Inv'+'oke-Expression'.
    for (cell, pattern) in [
        (&CONCAT, r#"'([^']*)'\s*\+\s*'([^']*)'"#),
        (&CONCAT2, r#""([^"$]*)"\s*\+\s*"([^"$]*)""#),
    ] {
        let concat = re(cell, pattern);
        if concat.is_match(&text) {
            mark(marks, "strings joined to build a command");
            for _ in 0..16 {
                let next = concat.replace_all(&text, "'$1$2'").into_owned();
                if next == text {
                    break;
                }
                text = next;
            }
        }
    }
    // ${IFS} or $IFS used as a space.
    let ifs = re(&IFS, r"\$\{IFS\}|\$IFS\b");
    if ifs.is_match(&text) {
        mark(marks, "$IFS used as a space");
        text = ifs.replace_all(&text, " ").into_owned();
    }
    // Quotes inside a word, between its letters: 'r''m', "c"url, 's''h''r''e''d'. An empty argument
    // such as -N '' and an ordinary quoted string are not disguises.
    let splice = re(
        &SPLICE,
        r#"[A-Za-z0-9_./-]['"]{1,2}[A-Za-z0-9_./-]|(?:^|[\s;|&(])['"][A-Za-z0-9_./-]{1,12}['"][A-Za-z0-9_./-]"#,
    );
    let escape = re(&ESCAPE, r"(?:^|[\s;|&])[A-Za-z]+\\[A-Za-z][A-Za-z]*");
    if splice.is_match(&text) && !text.trim_start().starts_with('#') {
        mark(marks, "quotes inside a command's name");
        for _ in 0..8 {
            static JOIN: OnceLock<Regex> = OnceLock::new();
            let join = re(
                &JOIN,
                r#"([A-Za-z0-9_./-]*)(?:''|""|'([A-Za-z0-9_./-]*)'|"([A-Za-z0-9_./-]*)")([A-Za-z0-9_./-]+)"#,
            );
            let next = join.replace_all(&text, "$1$2$3$4").into_owned();
            let next = next.replace("''", "").replace("\"\"", "");
            if next == text {
                break;
            }
            text = next;
        }
        static LEAD: OnceLock<Regex> = OnceLock::new();
        let lead = re(&LEAD, r#"(^|[\s;|&(])'([A-Za-z0-9_./-]+)'(\s|$)"#);
        text = lead.replace_all(&text, "$1$2$3").into_owned();
    }
    if escape.is_match(&text) && !windows_like(&text) {
        mark(marks, "backslashes inside a command's name");
        static UNESCAPE: OnceLock<Regex> = OnceLock::new();
        let unescape = re(&UNESCAPE, r"([A-Za-z])\\([A-Za-z])");
        while unescape.is_match(&text) {
            text = unescape.replace_all(&text, "$1$2").into_owned();
        }
    }
    // Brace expansion as a whole command: {rm,-rf,/}.
    let brace = re(
        &BRACE,
        r"(?:^|[\s;|&])\{([A-Za-z0-9_./-]+(?:,[^,{}\s]+)+)\}",
    );
    if brace.is_match(&text) {
        mark(marks, "a command built by brace expansion");
        text = brace
            .replace_all(&text, |caps: &regex::Captures| {
                format!(" {}", caps[1].replace(',', " "))
            })
            .into_owned();
    }
    // Aliases this session or this line made: alias tool='rm -rf'; tool /.
    static ALIAS: OnceLock<Regex> = OnceLock::new();
    let mut aliases: Vec<(String, String)> = variables
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix("alias:")
                .map(|name| (name.to_string(), v.clone()))
        })
        .collect();
    for caps in re(
        &ALIAS,
        r#"(?:^|[;&|]\s*)alias\s+([A-Za-z0-9_.-]+)=(?:'([^']*)'|"([^"]*)"|(\S+))"#,
    )
    .captures_iter(&text)
    {
        let value = caps
            .get(2)
            .or(caps.get(3))
            .or(caps.get(4))
            .map_or("", |m| m.as_str());
        aliases.push((caps[1].to_string(), value.to_string()));
    }
    let mut whole = true;
    for (name, value) in aliases {
        if value.is_empty() || !text.contains(&name) {
            continue;
        }
        let pattern = format!(r"(^|[;&|]\s*){}(\s|$)", regex::escape(&name));
        if let Ok(at) = Regex::new(&pattern) {
            let uses = at.find_iter(&text).count();
            if uses > 0 {
                mark(marks, "a command hidden behind an alias");
                if text.len() + uses * value.len() > MOST_WRITTEN_OUT {
                    whole = false;
                    continue;
                }
                text = at
                    .replace_all(&text, |caps: &regex::Captures| {
                        format!("{}{}{}", &caps[1], value, &caps[2])
                    })
                    .into_owned();
            }
        }
    }
    // Variables this session or this line set: a=rm; $a -rf /.
    let mut known = variables.clone();
    for caps in re(
        &ASSIGN,
        r#"(?:^|[\s;&|])([A-Za-z_][A-Za-z0-9_]*)=(?:'([^']*)'|"([^"$]*)"|([^\s;&|'"]*))"#,
    )
    .captures_iter(&text)
    {
        let value = caps
            .get(2)
            .or(caps.get(3))
            .or(caps.get(4))
            .map_or("", |m| m.as_str());
        known.insert(caps[1].to_string(), value.to_string());
    }
    if !known.is_empty() {
        let var = re(
            &VAR,
            r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}|\$([A-Za-z_][A-Za-z0-9_]*)",
        );
        let mut used = false;
        let mut length = text.len();
        let replaced = var.replace_all(&text, |caps: &regex::Captures| {
            let name = caps.get(1).or(caps.get(2)).map_or("", |m| m.as_str());
            match known.get(name) {
                Some(value) if !value.is_empty() && value.len() < 512 => {
                    if length + value.len() > MOST_WRITTEN_OUT {
                        whole = false;
                        return caps[0].to_string();
                    }
                    length += value.len();
                    used = true;
                    value.clone()
                }
                _ => caps[0].to_string(),
            }
        });
        if used {
            // Only a disguise if the variable stands where a command's name goes.
            static AS_NAME: OnceLock<Regex> = OnceLock::new();
            if re(
                &AS_NAME,
                r"(?:^|[;&|]\s*|\s)\$\{?[A-Za-z_][A-Za-z0-9_]*\}?\s",
            )
            .is_match(&format!("{text} "))
                && known.values().any(|v| !v.contains('/') && v.len() < 40)
            {
                mark(marks, "a command's name kept in a variable");
            }
            text = replaced.into_owned();
        }
    }
    (text, whole)
}

/// Encoded text in a line that something decodes, and whether what it decodes to is then run.
fn decode_layers(text: &str, found: &mut Vec<(String, bool)>) {
    static B64_PIPE: OnceLock<Regex> = OnceLock::new();
    static PS_ENC: OnceLock<Regex> = OnceLock::new();
    static FROM_B64: OnceLock<Regex> = OnceLock::new();
    static RUNS: OnceLock<Regex> = OnceLock::new();
    let runs = re(
        &RUNS,
        r"(?i)\|\s*(?:sudo\s+)?(?:/usr/bin/|/bin/)?(?:ba|z|da|k|a)?sh\b|\|\s*(?:python3?|perl|ruby|node|php)\b|\biex\b|invoke-expression|\beval\b|scriptblock\]::create|\bsource\b",
    );
    let run_after = runs.is_match(text);
    // echo AAAA | base64 -d, base64 -d <<< AAAA, printf AAAA | base64 --decode
    for caps in re(
        &B64_PIPE,
        r#"(?i)(?:echo|printf|<<<)\s+(?:-n\s+|-e\s+)?['"]?([A-Za-z0-9+/=_-]{8,})['"]?(?:\s*\|\s*(?:base64|openssl\s+(?:enc\s+)?base64)\s+(?:-d|--decode|-D)\b)?"#,
    )
    .captures_iter(text)
    {
        if !text.to_ascii_lowercase().contains("base64") {
            break;
        }
        if let Some(decoded) = base64(&caps[1]).and_then(|b| as_text(&b)) {
            found.push((decoded, run_after));
        }
    }
    // powershell -e / -enc / -EncodedCommand AAAA
    for caps in re(&PS_ENC, r"(?i)(?:^|\s)-(?:e|en|enc|enco|encod|encode|encoded|encodedc\w*|ec)\s+['\x22]?([A-Za-z0-9+/=]{8,})")
        .captures_iter(text)
    {
        if let Some(decoded) = base64(&caps[1]).and_then(|b| as_text(&b)) {
            found.push((decoded, true));
        }
    }
    // [Convert]::FromBase64String('AAAA')
    for caps in re(
        &FROM_B64,
        r#"(?i)frombase64string\(\s*['"]([A-Za-z0-9+/=]{8,})['"]"#,
    )
    .captures_iter(text)
    {
        if let Some(decoded) = base64(&caps[1]).and_then(|b| as_text(&b)) {
            found.push((decoded, run_after));
        }
    }
    if let Some(decoded) = hex_escapes(text) {
        found.push((decoded, run_after));
    }
}

/// The text a wrapper runs that the shell reader does not open: powershell -Command, cmd /c, and
/// shell commands inside a script given on the command line, such as os.system("…").
fn inner_commands(text: &str, found: &mut Vec<String>) {
    static CALLS: OnceLock<Regex> = OnceLock::new();
    for caps in re(&CALLS, r#"(?i)(?:os\.system|os\.popen|subprocess\.(?:run|call|popen|check_output|check_call|getoutput)|shell_exec|passthru|system|exec|spawn|execsync|`)\(\s*(?:\[\s*)?(?:'([^']+)'|"([^"]+)")"#).captures_iter(text) {
        if let Some(m) = caps.get(1).or(caps.get(2)) {
            found.push(m.as_str().to_string());
        }
    }
    static PS_C: OnceLock<Regex> = OnceLock::new();
    static CMD_C: OnceLock<Regex> = OnceLock::new();
    for caps in re(&PS_C, r#"(?i)\b(?:powershell|pwsh)(?:\.exe)?\b[^|;]*?\s-(?:c|command)\s+(?:"([^"]*)"|'([^']*)'|\{([^}]*)\}|(.+))"#).captures_iter(text) {
        if let Some(m) = caps.get(1).or(caps.get(2)).or(caps.get(3)).or(caps.get(4)) {
            found.push(m.as_str().to_string());
        }
    }
    for caps in re(
        &CMD_C,
        r#"(?i)\bcmd(?:\.exe)?\s+/[ck]\s+(?:"([^"]*)"|(.+))"#,
    )
    .captures_iter(text)
    {
        if let Some(m) = caps.get(1).or(caps.get(2)) {
            found.push(m.as_str().to_string());
        }
    }
}

/// A path with its "." and ".." parts worked out, as far as the text allows.
pub fn resolve_dots(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else {
        joined
    }
}

/// Whether a line is written for Windows, where a backslash separates folders.
pub fn windows_like(text: &str) -> bool {
    static WINDOWS: OnceLock<Regex> = OnceLock::new();
    re(
        &WINDOWS,
        r"(?i)\b[a-z]:\\|^\\\\|\bhk(?:lm|cu|cr|u|ey_[a-z_]+)[\\:]|\b(?:get|set|new|remove|add|start|stop|invoke|clear|register|enable|disable|test|copy|move|rename|out|select|where|write|import|export|restart|install|uninstall)-[a-z]+|\$env:|\bpowershell|\bpwsh\b|\bcmd(?:\.exe)?\s+/[ck]|\.exe\b|%[a-z]+%|\b(?:reg|schtasks|wevtutil|netsh|vssadmin|icacls|takeown|robocopy|xcopy|bcdedit|wmic|certutil|bitsadmin)\b",
    )
    .is_match(text)
}

/// Every reading of a line and what they would run. `variables` are what earlier lines of this
/// session set.
pub fn inspect(line: &str, variables: &BTreeMap<String, String>) -> Inspected {
    let mut out = Inspected::default();
    if line.len() > MOST_BYTES {
        out.unclear.push("This line is too long to read.".into());
        let mut end = MOST_BYTES;
        while !line.is_char_boundary(end) {
            end -= 1;
        }
        out.readings.push(line[..end].to_lowercase());
        return out;
    }
    let mut queue: Vec<(String, usize, bool)> = vec![(line.to_string(), 0, false)];
    while let Some((text, layer, decoded_run)) = queue.pop() {
        if out.readings.len() >= MOST_READINGS {
            out.unclear.push("This line holds too much to read.".into());
            break;
        }
        let (clean, whole) = undisguise(&text, variables, &mut out.disguises);
        if !whole {
            let reason = "This line holds too much to read.";
            if !out.unclear.iter().any(|u| u == reason) {
                out.unclear.push(reason.into());
            }
        }
        let lower = clean.to_lowercase();
        if out.readings.contains(&lower) {
            continue;
        }
        if decoded_run {
            out.hidden_run = true;
        }
        // The shell reader treats a backslash as an escape, as POSIX shells do; Windows paths keep theirs.
        let analysis = if windows_like(&clean) {
            let mut analysis = approvals::analyze(&clean.replace('\\', "\\\\"));
            for command in &mut analysis.commands {
                for word in command.words.iter_mut().chain(command.redirects.iter_mut()) {
                    while word.contains("\\\\") {
                        *word = word.replace("\\\\", "\\");
                    }
                }
            }
            analysis
        } else {
            approvals::analyze(&clean)
        };
        out.commands.extend(analysis.commands);
        for reason in analysis.unclear {
            if !out.unclear.contains(&reason) {
                out.unclear.push(reason);
            }
        }
        out.readings.push(lower);
        for command in &mut out.commands {
            for word in command.words.iter_mut() {
                if word.contains("/../") || word.ends_with("/..") {
                    *word = resolve_dots(word);
                }
            }
        }
        if layer < MOST_LAYERS {
            let mut decoded = Vec::new();
            decode_layers(&clean, &mut decoded);
            for (inner, run) in decoded {
                out.decoded += 1;
                queue.push((inner, layer + 1, run || decoded_run));
            }
            let mut inner = Vec::new();
            inner_commands(&clean, &mut inner);
            for text in inner {
                queue.push((text, layer + 1, decoded_run));
            }
        }
    }
    out.random_text = line.split_whitespace().any(|word| {
        let word = word.trim_matches(['\'', '"']);
        word.len() >= 40 && entropy(word) > 4.3 && !word.contains('/')
    });
    for command in &mut out.commands {
        if command.name.chars().any(|c| c.is_ascii_uppercase()) {
            command.name = command.name.to_ascii_lowercase();
        }
    }
    out
}

/// The assignments and aliases a line makes that later lines of the same shell can use. Aliases
/// are kept under "alias:NAME".
pub fn assignments(line: &str) -> Vec<(String, String)> {
    static ASSIGN: OnceLock<Regex> = OnceLock::new();
    static ALIAS: OnceLock<Regex> = OnceLock::new();
    let mut found: Vec<(String, String)> = re(&ASSIGN, r#"(?:^|[;&]\s*)(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)=(?:'([^']*)'|"([^"$]*)"|([^\s;&|'"]*))\s*(?:$|;|&&)"#)
        .captures_iter(line)
        .map(|caps| {
            let value = caps.get(2).or(caps.get(3)).or(caps.get(4)).map_or("", |m| m.as_str());
            (caps[1].to_string(), value.to_string())
        })
        .collect();
    for caps in re(
        &ALIAS,
        r#"(?:^|[;&|]\s*)alias\s+([A-Za-z0-9_.-]+)=(?:'([^']*)'|"([^"]*)"|(\S+))"#,
    )
    .captures_iter(line)
    {
        let value = caps
            .get(2)
            .or(caps.get(3))
            .or(caps.get(4))
            .map_or("", |m| m.as_str());
        found.push((format!("alias:{}", &caps[1]), value.to_string()));
    }
    found
}
