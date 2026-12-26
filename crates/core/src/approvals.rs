//! What an agent may run without asking: rules a person writes, checked before agent input is sent.
//!
//! This reads what an agent types, not what a shell ends up doing, so it catches mistakes and is not
//! a wall against an agent working around it: a script, an alias or `python -c` shows nothing here.
//! Rules decide what asks: with no rules nothing asks. Where something
//! cannot be understood it asks only when an Ask or Block rule could be hidden in it, and the strict
//! mode, which asks for everything not allowed, is the one that gives real control. File operations
//! arrive as structured requests, so rules on those are exact.
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const POLICY_VERSION: u32 = 1;
const MOST_RULES: usize = 500;
const MOST_FIELD_BYTES: usize = 1024;
const MOST_LINE_BYTES: usize = 64 * 1024;
const MOST_NESTING: usize = 8;
/// Agent text being held for a line to finish, past which it is treated as not understood.
const MOST_HELD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Runs anything not caught by a rule.
    Listed,
    /// Asks for anything not allowed by a rule.
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Allow,
    Ask,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub action: Action,
    /// A command and the options it must have, such as `rm -rf` or `git push --force`.
    pub command: String,
    /// When set, the rule only covers commands whose paths are here, such as `/srv/data/*`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// When set, the rule only covers what agents do on these hosts, such as `*.prod.example`.
    /// A local shell's host is `localhost`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
}

/// The two rule commands that are not shell commands: opening a connection, such as `connect` or
/// `connect ssh`, and starting a tunnel, such as `tunnel` or `tunnel remote`.
const CONNECT: &str = "connect";
const TUNNEL: &str = "tunnel";
/// An agent's script on a Database tab: `sql`, or `sql delete`, `sql drop` and the like for
/// statements that start with that word.
const SQL: &str = "sql";

/// A rule on opening connections, starting tunnels or running SQL, rather than on shell commands.
fn is_connection_rule(rule: &Rule) -> bool {
    pattern(&rule.command)
        .is_ok_and(|found| found.name == CONNECT || found.name == TUNNEL || found.name == SQL)
}

/// A host pattern with `*` for any run of characters, ignoring case.
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let host: Vec<char> = host.to_ascii_lowercase().chars().collect();
    let (mut p, mut h, mut star, mut mark) = (0, 0, None, 0);
    while h < host.len() {
        if p < pattern.len() && pattern[p] == host[h] {
            p += 1;
            h += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = h;
            p += 1;
        } else if let Some(at) = star {
            p = at + 1;
            mark += 1;
            h = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub version: u32,
    pub mode: Mode,
    pub rules: Vec<Rule>,
    /// How long the record of what agents did is kept.
    #[serde(default = "default_log_days")]
    pub log_days: u32,
    /// Records every agent action, rather than only those under Approve All Future Requests.
    #[serde(default)]
    pub log_everything: bool,
    /// Refuses agents' mouse and keyboard on RDP and VNC, where no command can be read to judge.
    #[serde(default)]
    pub block_desktop_input: bool,
    /// What an agent that is not attached to the window does when something asks: a small LinXTerm
    /// window asks a person (the default), or, when off, it is refused.
    #[serde(default = "default_ask_without_window")]
    pub ask_without_window: bool,
}

pub const DEFAULT_LOG_DAYS: u32 = 30;
const MOST_LOG_DAYS: u32 = 3650;

fn default_log_days() -> u32 {
    DEFAULT_LOG_DAYS
}

fn default_ask_without_window() -> bool {
    true
}

fn rule(action: Action, command: &str) -> Rule {
    Rule {
        action,
        command: command.into(),
        paths: Vec::new(),
        hosts: Vec::new(),
    }
}

impl Default for Policy {
    /// What a person would want asked about before they have thought about it.
    fn default() -> Self {
        use Action::{Ask, Block};
        let mut rules = vec![
            rule(Block, "mkfs"),
            rule(Ask, "rm -r"),
            rule(Ask, "rm -f"),
            rule(Ask, "shred"),
            rule(Ask, "dd"),
            rule(Ask, "fdisk"),
            rule(Ask, "parted"),
            rule(Ask, "wipefs"),
            rule(Ask, "shutdown"),
            rule(Ask, "reboot"),
            rule(Ask, "poweroff"),
            rule(Ask, "halt"),
            rule(Ask, "chmod -R"),
            rule(Ask, "chown -R"),
            rule(Ask, "userdel"),
            rule(Ask, "passwd"),
            rule(Ask, "iptables"),
            rule(Ask, "nft"),
            rule(Ask, "ufw"),
            rule(Ask, "systemctl stop"),
            rule(Ask, "systemctl disable"),
            rule(Ask, "systemctl mask"),
            rule(Ask, "apt remove"),
            rule(Ask, "apt purge"),
            rule(Ask, "apt-get remove"),
            rule(Ask, "apt-get purge"),
            rule(Ask, "git push --force"),
            rule(Ask, "git reset --hard"),
            rule(Ask, "git clean"),
            rule(Ask, "docker system prune"),
            rule(Ask, "kubectl delete"),
        ];
        rules.extend(
            [
                "Remove-Item -Recurse",
                "Format-Volume",
                "Clear-Disk",
                "Stop-Computer",
                "Restart-Computer",
            ]
            .iter()
            .map(|command| rule(Ask, command)),
        );
        // Programs that click and type for a person could answer an approval window.
        rules.extend(
            ["xdotool", "ydotool", "wtype", "dotool", "dotoolc"]
                .iter()
                .map(|command| rule(Ask, command)),
        );
        Self {
            version: POLICY_VERSION,
            mode: Mode::Listed,
            rules,
            log_days: DEFAULT_LOG_DAYS,
            log_everything: false,
            block_desktop_input: false,
            ask_without_window: true,
        }
    }
}

impl Policy {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != POLICY_VERSION {
            return Err(format!(
                "This approval list is version {}, which this version does not read.",
                self.version
            ));
        }
        if !(1..=MOST_LOG_DAYS).contains(&self.log_days) {
            return Err(format!(
                "The record of agent actions can be kept for 1 to {MOST_LOG_DAYS} days."
            ));
        }
        if self.rules.len() > MOST_RULES {
            return Err(format!(
                "An approval list can hold at most {MOST_RULES} rules."
            ));
        }
        for rule in &self.rules {
            pattern(&rule.command)?;
            if is_connection_rule(rule) && !rule.paths.is_empty() {
                return Err(format!(
                    "{} has places, which connections and tunnels do not have: limit it to hosts instead.",
                    rule.command
                ));
            }
            for host in &rule.hosts {
                if host.is_empty()
                    || host.len() > 253
                    || !host.chars().all(|c| {
                        c.is_ascii_alphanumeric()
                            || matches!(c, '-' | '.' | '_' | ':' | '[' | ']' | '*')
                    })
                {
                    return Err(format!(
                        "{host} is not a host name, address or pattern such as *.example.com."
                    ));
                }
            }
            for path in &rule.paths {
                if path.is_empty()
                    || path.len() > MOST_FIELD_BYTES
                    || path.chars().any(char::is_control)
                {
                    return Err("A path in a rule must be 1 to 1024 characters, with no control characters.".into());
                }
                if !absolute(path) {
                    return Err(format!(
                        "{path} must be a full path, starting at the top of the disk."
                    ));
                }
            }
        }
        Ok(())
    }
    /// A file that cannot be read means asking, not running: see `Decision::unreadable`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(error) => return Err(format!("Cannot read the approval list: {error}")),
        };
        let policy: Self = serde_json::from_str(&text)
            .map_err(|error| format!("The approval list is damaged: {error}"))?;
        policy.validate()?;
        Ok(policy)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let staged = path.with_extension("new");
        std::fs::write(&staged, text).map_err(|error| error.to_string())?;
        std::fs::rename(&staged, path).map_err(|error| error.to_string())
    }
}

impl Policy {
    /// The rules that apply on one host: those for every host, and those naming this one. With no
    /// host known, rules for particular hosts are left out.
    pub fn for_host(&self, host: Option<&str>) -> Policy {
        let mut scoped = self.clone();
        scoped.rules.retain(|rule| {
            rule.hosts.is_empty()
                || host.is_some_and(|host| rule.hosts.iter().any(|p| host_matches(p, host)))
        });
        scoped
    }
    /// Without the connection and tunnel rules, which a shell command of the same name must not meet.
    fn for_commands(&self) -> Policy {
        let mut scoped = self.clone();
        scoped.rules.retain(|rule| !is_connection_rule(rule));
        scoped
    }
    /// Whether something that cannot be followed needs a person: in the strict mode always, and
    /// otherwise only when an Ask or Block rule on commands could be hidden in it. With no such
    /// rule, nothing asks.
    pub fn guards(&self) -> bool {
        self.mode == Mode::Strict
            || self
                .rules
                .iter()
                .any(|rule| rule.action != Action::Allow && !is_connection_rule(rule))
    }
}

pub fn policy_path(directory: &Path) -> std::path::PathBuf {
    directory.join("agent_policy.json")
}

fn absolute(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (path.len() >= 3
            && path.as_bytes()[1] == b':'
            && matches!(path.as_bytes()[2], b'/' | b'\\'))
}

/// One simple command: its name, the options it has, and everything else it was given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    /// Single letters, from `-rf` or `-r -f`.
    pub short: Vec<char>,
    /// Long ones without their dashes or values, in lower case.
    pub long: Vec<String>,
    pub words: Vec<String>,
    /// A word that the shell would change, so its real value is not known here.
    pub unresolved: bool,
    pub redirects: Vec<String>,
}

/// A line split into what it would run. `unclear` holds why any part could not be understood.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    pub commands: Vec<Command>,
    pub unclear: Vec<String>,
    /// What runs another command, such as sudo: that command is in `commands`, and is what counts, but
    /// a rule may name this one too.
    pub runners: Vec<Command>,
    /// Variables the line sets that decide which programs run, or what they load.
    pub loads: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word { text: String, plain: bool },
    Operator(String),
}

/// Splits a line as a POSIX shell would, keeping what cannot be known statically marked as such.
#[allow(unused_assignments)]
fn tokenize(line: &str, unclear: &mut Vec<String>, nested: &mut Vec<String>) -> Vec<Token> {
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    let mut word = String::new();
    let mut in_word = false;
    let mut plain = true;
    // Groups of commands, `{ rm x; }`, and PowerShell's script blocks, `% {rm x}`.
    let mut groups = 0;
    macro_rules! finish {
        () => {
            if in_word {
                tokens.push(Token::Word {
                    text: std::mem::take(&mut word),
                    plain,
                });
                in_word = false;
                plain = true;
            }
        };
    }
    while at < chars.len() {
        let c = chars[at];
        match c {
            ' ' | '\t' => {
                finish!();
                at += 1;
            }
            '#' if !in_word => break,
            // On a Windows path this is the separator rather than an escape.
            '\\' if word.as_bytes().get(1) == Some(&b':')
                || word.starts_with('\\')
                || (word.is_empty() && chars.get(at + 1) == Some(&'\\')) =>
            {
                in_word = true;
                word.push('\\');
                at += 1;
            }
            '\\' => {
                in_word = true;
                at += 1;
                if let Some(next) = chars.get(at) {
                    word.push(*next);
                    at += 1;
                }
            }
            '\'' => {
                in_word = true;
                at += 1;
                while at < chars.len() && chars[at] != '\'' {
                    word.push(chars[at]);
                    at += 1;
                }
                if at >= chars.len() {
                    unclear.push("A quote is not closed.".into());
                }
                at += 1;
            }
            '"' => {
                in_word = true;
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    match chars[at] {
                        '\\' if matches!(chars.get(at + 1), Some('"' | '\\' | '$' | '`')) => {
                            word.push(chars[at + 1]);
                            at += 2;
                        }
                        '$' => {
                            plain = false;
                            at = substitution(&chars, at, nested, unclear, &mut word);
                        }
                        '`' => {
                            plain = false;
                            at = backticks(&chars, at, nested, unclear);
                        }
                        other => {
                            word.push(other);
                            at += 1;
                        }
                    }
                }
                if at >= chars.len() {
                    unclear.push("A quote is not closed.".into());
                }
                at += 1;
            }
            '$' => {
                in_word = true;
                plain = false;
                at = substitution(&chars, at, nested, unclear, &mut word);
            }
            '`' => {
                in_word = true;
                plain = false;
                at = backticks(&chars, at, nested, unclear);
            }
            ';' | '&' | '|' | '(' | ')' | '\n' | '\r' => {
                finish!();
                let mut op = c.to_string();
                if matches!(c, '&' | '|') && chars.get(at + 1) == Some(&c) {
                    op.push(c);
                    at += 1;
                }
                at += 1;
                tokens.push(Token::Operator(op));
            }
            '<' | '>' => {
                // A number right before is which stream, such as 2>, rather than a word of its own.
                if in_word && word.chars().all(|d| d.is_ascii_digit()) {
                    word.clear();
                    in_word = false;
                }
                finish!();
                let mut op = c.to_string();
                while matches!(chars.get(at + 1), Some('<' | '>' | '&')) {
                    at += 1;
                    op.push(chars[at]);
                }
                at += 1;
                tokens.push(Token::Operator(op));
            }
            '{' if (!in_word || matches!(word.as_str(), "%" | "?"))
                && opens_a_group(&chars, at) =>
            {
                finish!();
                groups += 1;
                at += 1;
                tokens.push(Token::Operator("{".into()));
            }
            '}' if groups > 0 => {
                finish!();
                groups -= 1;
                at += 1;
                tokens.push(Token::Operator("}".into()));
            }
            _ => {
                in_word = true;
                word.push(c);
                at += 1;
            }
        }
    }
    finish!();
    tokens
}

/// Whether the brace here opens a group of commands, rather than `{}`, `{a,b}` or `{1..9}`.
fn opens_a_group(chars: &[char], at: usize) -> bool {
    let inside: String = chars[at + 1..]
        .iter()
        .take_while(|c| !c.is_whitespace() && **c != '}')
        .collect();
    let closed = chars.get(at + 1 + inside.chars().count()) == Some(&'}');
    !(closed && (inside.is_empty() || inside.contains(',') || inside.contains("..")))
}

/// `$(...)` is looked inside; `$NAME` and `${NAME}` are only known to the shell.
fn substitution(
    chars: &[char],
    at: usize,
    nested: &mut Vec<String>,
    unclear: &mut Vec<String>,
    word: &mut String,
) -> usize {
    match chars.get(at + 1) {
        Some('(') => {
            let mut depth = 1;
            let mut end = at + 2;
            while end < chars.len() && depth > 0 {
                match chars[end] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
            if depth != 0 {
                unclear.push("A $( is not closed.".into());
            } else {
                nested.push(chars[at + 2..end - 1].iter().collect());
            }
            word.push('$');
            end
        }
        Some('{') => {
            let mut end = at + 2;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            word.push('$');
            end + 1
        }
        Some(next)
            if next.is_alphanumeric()
                || matches!(next, '_' | '@' | '*' | '#' | '?' | '$' | '!' | '-') =>
        {
            let mut end = at + 2;
            if next.is_alphabetic() || *next == '_' {
                while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                    end += 1;
                }
            }
            word.push('$');
            end
        }
        _ => {
            word.push('$');
            at + 1
        }
    }
}

fn backticks(
    chars: &[char],
    at: usize,
    nested: &mut Vec<String>,
    unclear: &mut Vec<String>,
) -> usize {
    let mut end = at + 1;
    while end < chars.len() && chars[end] != '`' {
        end += 1;
    }
    if end >= chars.len() {
        unclear.push("A ` is not closed.".into());
        return end;
    }
    nested.push(chars[at + 1..end].iter().collect());
    end + 1
}

/// Runs what it is given, so what matters is what comes after it.
struct Runner {
    /// Its options that take a value of their own, as the next word.
    valued: &'static [&'static str],
    /// How many words come before the command, such as timeout's duration.
    first: usize,
}

fn runner(name: &str) -> Option<Runner> {
    let (valued, first): (&'static [&'static str], usize) = match name {
        "sudo" => (
            &[
                "-u",
                "-g",
                "-h",
                "-p",
                "-C",
                "-T",
                "-r",
                "-t",
                "-U",
                "-D",
                "-R",
                "--user",
                "--group",
                "--host",
                "--prompt",
                "--close-from",
                "--command-timeout",
                "--role",
                "--type",
                "--other-user",
                "--chdir",
                "--chroot",
            ],
            0,
        ),
        "doas" => (&["-u", "-C"], 0),
        "pkexec" => (&["--user"], 0),
        "runuser" | "setpriv" => (&["-u", "--user", "-g", "--group", "-G", "--supp-group"], 0),
        "env" => (&["-u", "-C", "--unset", "--chdir"], 0),
        "nohup" | "command" | "builtin" | "exec" | "setsid" | "stdbuf" | "unbuffer" => {
            (&["-a", "-i", "-o", "-e"], 0)
        }
        "nice" => (&["-n", "--adjustment"], 0),
        "ionice" => (&["-c", "-n", "-p", "--class", "--classdata", "--pid"], 0),
        "chrt" | "taskset" => (&["-p", "--pid"], 1),
        "chroot" => (&[], 1),
        "time" => (&["-f", "-o", "--format", "--output"], 0),
        "timeout" => (&["-k", "-s", "--kill-after", "--signal"], 1),
        "flock" => (&["-w", "--timeout", "-E", "--conflict-exit-code"], 1),
        "xargs" => (
            &[
                "-a",
                "-d",
                "-E",
                "-I",
                "-L",
                "-n",
                "-P",
                "-s",
                "--arg-file",
                "--delimiter",
                "--max-args",
                "--max-procs",
                "--max-chars",
            ],
            0,
        ),
        "watch" => (&["-n", "-d", "--interval"], 0),
        "strace" | "ltrace" => (&["-e", "-o", "-p", "-s", "-u", "-E", "-a", "-P"], 0),
        "systemd-run" => (
            &[
                "-p",
                "--property",
                "-u",
                "--unit",
                "-M",
                "--machine",
                "-H",
                "--host",
                "-E",
            ],
            0,
        ),
        "unshare" | "nsenter" => (&["-t", "--target", "-S", "-G"], 0),
        "busybox" | "coproc" | "fakeroot" | "caffeinate" | "winpty" | "torsocks"
        | "proxychains" | "proxychains4" | "dbus-run-session" => (&[], 0),
        "ssh" => (
            &[
                "-b", "-c", "-D", "-E", "-e", "-F", "-I", "-i", "-J", "-L", "-l", "-m", "-O", "-o",
                "-p", "-Q", "-R", "-S", "-W", "-w", "-B", "-P",
            ],
            1,
        ),
        "wsl" => (&["-d", "--distribution", "-u", "--user", "--cd"], 0),
        _ => return None,
    };
    Some(Runner { valued, first })
}

/// Those that only pass a command on, on this computer: allowing the command allows it under them too,
/// unless a rule names them. The rest reach somewhere else, or change what the command can do, so the
/// strict mode wants them allowed as well.
const PASS_ON: [&str; 18] = [
    "sudo", "doas", "env", "nohup", "command", "builtin", "exec", "setsid", "stdbuf", "unbuffer",
    "nice", "ionice", "time", "timeout", "xargs", "watch", "busybox", "coproc",
];

/// Containers, whose `exec` runs a command in one that is already there.
const CONTAINERS: [&str; 6] = ["docker", "podman", "nerdctl", "kubectl", "oc", "lxc"];

/// The shell's own words, which stand before a command without being one.
const BEFORE_A_COMMAND: [&str; 8] = ["if", "then", "elif", "else", "while", "until", "do", "!"];
/// And those that end something, after which there may be only redirects.
const AFTER_COMMANDS: [&str; 3] = ["fi", "done", "esac"];

/// Variables that decide which programs run, or what those load before they do anything.
const LOADERS: [&str; 12] = [
    "PATH",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "BASH_ENV",
    "ENV",
    "PROMPT_COMMAND",
    "PYTHONPATH",
    "PERL5OPT",
    "NODE_OPTIONS",
];

const SHELLS: [&str; 7] = ["sh", "bash", "dash", "zsh", "ksh", "fish", "ash"];
/// Windows' shells, read by `windows_shell` (they ran unread before).
const WINDOWS_SHELLS: [&str; 3] = ["powershell", "pwsh", "cmd"];
/// These run text this reader never gets to see.
const OPAQUE: [&str; 17] = [
    "eval",
    "source",
    ".",
    "python",
    "python3",
    "perl",
    "ruby",
    "node",
    "php",
    "lua",
    "invoke-expression",
    "iex",
    "start-process",
    "saps",
    "cscript",
    "wscript",
    "mshta",
];

/// A command named like a script file runs that script, which is not read here.
const SCRIPT_ENDINGS: [&str; 9] = [
    ".bat", ".cmd", ".ps1", ".vbs", ".js", ".py", ".sh", ".pl", ".rb",
];

/// PowerShell or cmd: the text given to `-Command` or `/c` is read as a line of its own; a script
/// file, encoded text, text piped in, or a shell started with nothing to run is not read here.
fn windows_shell(
    name: &str,
    words: &[(String, bool)],
    piped: bool,
    depth: usize,
    analysis: &mut Analysis,
) {
    let text_after = |position: usize, analysis: &mut Analysis| {
        let rest = &words[position + 1..];
        if rest.is_empty() {
            analysis
                .unclear
                .push("This shell runs text only it knows.".into());
        } else if rest.iter().all(|(_, plain)| *plain) && !(rest.len() == 1 && rest[0].0 == "-") {
            let text: Vec<&str> = rest.iter().map(|(word, _)| word.as_str()).collect();
            analyze_into(&text.join(" "), depth + 1, analysis);
        } else {
            analysis
                .unclear
                .push("This shell runs text only it knows.".into());
        }
    };
    if name == "cmd" {
        match words[1..]
            .iter()
            .position(|(word, _)| matches!(word.to_ascii_lowercase().as_str(), "/c" | "/k" | "/r"))
        {
            Some(position) => text_after(position + 1, analysis),
            None if piped => analysis
                .unclear
                .push("This pipes text into a shell, which then runs it.".into()),
            None => analysis.unclear.push("This starts another shell.".into()),
        }
        return;
    }
    for (position, (word, _)) in words.iter().enumerate().skip(1) {
        let Some(option) = word
            .strip_prefix('-')
            .or_else(|| word.strip_prefix('/'))
            .map(|o| o.split(':').next().unwrap_or(o).to_ascii_lowercase())
        else {
            continue;
        };
        if option.is_empty() {
            continue;
        }
        if "command".starts_with(&option) {
            text_after(position, analysis);
            return;
        }
        if "file".starts_with(&option) {
            analysis.unclear.push(format!(
                "This runs the script {}, which is not read here.",
                words.get(position + 1).map_or("", |(w, _)| w.as_str())
            ));
            return;
        }
        if "encodedcommand".starts_with(&option) || option == "ec" {
            analysis
                .unclear
                .push("This runs encoded text, which is not read here.".into());
            return;
        }
    }
    analysis.unclear.push(if piped {
        "This pipes text into a shell, which then runs it.".into()
    } else {
        "This starts PowerShell, which runs what it is given.".into()
    });
}

fn is_a_shell(program: &str) -> bool {
    let name = base_name(program).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    SHELLS.contains(&name) || WINDOWS_SHELLS.contains(&name)
}

fn base_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn analyze_into(line: &str, depth: usize, analysis: &mut Analysis) {
    if depth > MOST_NESTING {
        analysis
            .unclear
            .push("Commands are nested too deeply to read.".into());
        return;
    }
    if line.len() > MOST_LINE_BYTES {
        analysis
            .unclear
            .push("This line is too long to read.".into());
        return;
    }
    let mut nested = Vec::new();
    let tokens = tokenize(line, &mut analysis.unclear, &mut nested);
    let mut current: Vec<(String, bool)> = Vec::new();
    let mut redirects = Vec::new();
    let mut piped = false;
    let mut iter = tokens.into_iter().peekable();
    while let Some(token) = iter.next() {
        match token {
            Token::Word { text, plain } => current.push((text, plain)),
            Token::Operator(op) if op.starts_with('<') || op.starts_with('>') => {
                if op.starts_with("<<") {
                    analysis
                        .unclear
                        .push("A here-document's text is not read until it is typed.".into());
                }
                if let Some(Token::Word { text, plain }) = iter.peek() {
                    if !plain {
                        analysis
                            .unclear
                            .push("A redirect goes somewhere only the shell knows.".into());
                    }
                    if op.starts_with('>') {
                        redirects.push(text.clone());
                    }
                    iter.next();
                }
            }
            Token::Operator(op) => {
                // What is piped into a group reaches the first command in it.
                let opened = piped && current.is_empty() && (op == "{" || op == "(");
                finish_command(&mut current, &mut redirects, piped, depth, analysis);
                piped = op == "|" || op == "|&" || opened;
            }
        }
    }
    finish_command(&mut current, &mut redirects, piped, depth, analysis);
    for inner in nested {
        analyze_into(&inner, depth + 1, analysis);
    }
}

fn finish_command(
    current: &mut Vec<(String, bool)>,
    redirects: &mut Vec<String>,
    piped: bool,
    depth: usize,
    analysis: &mut Analysis,
) {
    let words = std::mem::take(current);
    let redirects = std::mem::take(redirects);
    if words.is_empty() && redirects.is_empty() {
        return;
    }
    let mut at = 0;
    while words
        .get(at)
        .is_some_and(|(word, _)| BEFORE_A_COMMAND.contains(&word.as_str()))
    {
        at += 1;
    }
    if words
        .get(at)
        .is_some_and(|(word, _)| AFTER_COMMANDS.contains(&word.as_str()))
    {
        at += 1;
    } else if words.get(at).is_some_and(|(word, _)| word == "function") {
        // Its name; what it does comes in the group after it.
        at += 2;
    }
    // NAME=value before a command only sets its environment.
    let mut set = None;
    while at < words.len() && is_assignment(&words[at].0) {
        let name = words[at].0.split('=').next().unwrap_or("").to_string();
        if LOADERS.contains(&name.as_str()) {
            analysis.loads.push(name.clone());
        }
        set = Some(name);
        at += 1;
    }
    let words = words.get(at..).unwrap_or_default();
    let Some((first, first_plain)) = words.first() else {
        // Nothing runs, but a variable set or a file emptied is still something that nothing allowed.
        if !redirects.is_empty() || set.is_some() {
            analysis.commands.push(Command {
                name: match (&set, redirects.is_empty()) {
                    (Some(name), true) => format!("{}=", name.to_ascii_lowercase()),
                    _ => ">".into(),
                },
                redirects,
                ..Command::default()
            });
        }
        return;
    };
    if !first_plain {
        analysis
            .unclear
            .push("Which command runs here is only known to the shell.".into());
    }
    let name = base_name(first).to_string();
    let lower = name.to_ascii_lowercase();
    if let Some(Runner { valued, first }) = runner(&lower) {
        let mut index = 1;
        let mut given = 0;
        while index < words.len() {
            let word = &words[index].0;
            let split = (lower == "env")
                .then(|| {
                    word.strip_prefix("--split-string=")
                        .or_else(|| word.strip_prefix("-S"))
                        .filter(|text| !text.is_empty())
                })
                .flatten();
            if let Some(text) = split {
                analyze_into(text, depth + 1, analysis);
                index += 1;
            } else if is_assignment(word) && matches!(lower.as_str(), "env" | "sudo" | "doas") {
                let name = word.split('=').next().unwrap_or("");
                if LOADERS.contains(&name) {
                    analysis.loads.push(name.to_string());
                }
                index += 1;
            } else if matches!(word.as_str(), "-c" | "--command")
                && matches!(lower.as_str(), "runuser" | "flock")
                || matches!(word.as_str(), "-S" | "--split-string") && lower == "env"
            {
                // The next word is a line of its own.
                match words.get(index + 1) {
                    Some((text, true)) => analyze_into(text, depth + 1, analysis),
                    _ => analysis
                        .unclear
                        .push(format!("{name} runs text only it knows.")),
                }
                index += 2;
            } else if word.starts_with('-') && word.len() > 1 {
                index += if valued.contains(&word.as_str()) {
                    2
                } else {
                    1
                };
            } else if given < first {
                given += 1;
                index += 1;
            } else {
                break;
            }
        }
        if lower == "xargs" {
            analysis
                .unclear
                .push("xargs adds arguments that are not visible here.".into());
        }
        let own = command_of(lower.clone(), &words[1..index.min(words.len())]);
        if index >= words.len() {
            if matches!(
                lower.as_str(),
                "sudo" | "doas" | "pkexec" | "runuser" | "chroot"
            ) {
                analysis.unclear.push("This starts another shell.".into());
            }
            analysis.commands.push(Command { redirects, ..own });
            return;
        }
        if PASS_ON.contains(&lower.as_str()) {
            analysis.runners.push(own);
        } else {
            analysis.commands.push(own);
        }
        let rest: Vec<(String, bool)> = words[index..].to_vec();
        if matches!(lower.as_str(), "ssh" | "watch" | "wsl") {
            // Those hand their words to a shell, which reads them as a line again.
            if rest.iter().any(|(_, plain)| !plain) {
                analysis
                    .unclear
                    .push(format!("{name} runs text only the shell knows."));
            }
            let line: Vec<&str> = rest.iter().map(|(word, _)| word.as_str()).collect();
            analyze_into(&line.join(" "), depth + 1, analysis);
            // Where its output goes is up to this shell.
            if !redirects.is_empty() {
                analysis.commands.push(Command {
                    name: ">".into(),
                    redirects,
                    ..Command::default()
                });
            }
            return;
        }
        let mut inner = rest;
        let mut inner_redirects = redirects;
        finish_command(&mut inner, &mut inner_redirects, piped, depth + 1, analysis);
        return;
    }
    run_by(&lower, words, piped, depth, analysis);
    if WINDOWS_SHELLS.contains(&lower.as_str()) {
        windows_shell(&lower, words, piped, depth, analysis);
    }
    if SHELLS.contains(&lower.as_str()) {
        if let Some(position) = words
            .iter()
            .position(|(word, _)| is_shell_command_flag(word))
        {
            match words.get(position + 1) {
                Some((text, true)) => analyze_into(text, depth + 1, analysis),
                _ => analysis
                    .unclear
                    .push("This shell runs text only it knows.".into()),
            }
            return;
        }
        if piped {
            analysis
                .unclear
                .push("This pipes text into a shell, which then runs it.".into());
        } else if words.len() > 1 {
            analysis.unclear.push(format!(
                "This runs the script {}, which is not read here.",
                words[1].0
            ));
        } else {
            analysis.unclear.push("This starts another shell.".into());
        }
    }
    if OPAQUE.contains(&lower.as_str()) {
        analysis
            .unclear
            .push(format!("{name} runs code that is not read here."));
    }
    if SCRIPT_ENDINGS.iter().any(|ending| lower.ends_with(ending)) {
        analysis.unclear.push(format!(
            "This runs the script {first}, which is not read here."
        ));
    }
    if (first.contains('/') || first.contains('\\'))
        && !lower.contains('$')
        && !KNOWN_PATHS.iter().any(|known| first.starts_with(known))
    {
        analysis
            .unclear
            .push(format!("This runs {first}, which is not read here."));
    }
    analysis.commands.push(Command {
        redirects,
        ..command_of(lower, &words[1..])
    });
}

/// Commands that a program which is something in itself also runs: `find -exec`, `docker exec`,
/// `su -c`, and the lines kept for later by `alias` and `trap`.
fn run_by(
    name: &str,
    words: &[(String, bool)],
    piped: bool,
    depth: usize,
    analysis: &mut Analysis,
) {
    if depth > MOST_NESTING {
        analysis
            .unclear
            .push("Commands are nested too deeply to read.".into());
        return;
    }
    let run = |inner: &[(String, bool)], analysis: &mut Analysis| {
        finish_command(
            &mut inner.to_vec(),
            &mut Vec::new(),
            piped,
            depth + 1,
            analysis,
        )
    };
    match name {
        "find" => {
            let mut rest = &words[1..];
            while let Some(at) = rest.iter().position(|(word, _)| {
                matches!(word.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir")
            }) {
                rest = &rest[at + 1..];
                let end = rest
                    .iter()
                    .position(|(word, _)| word == ";" || word == "+")
                    .unwrap_or(rest.len());
                run(&rest[..end], analysis);
                rest = &rest[end..];
            }
        }
        "su" => {
            if let Some(at) = words
                .iter()
                .position(|(word, _)| word == "-c" || word == "--command")
            {
                match words.get(at + 1) {
                    Some((text, true)) => analyze_into(text, depth + 1, analysis),
                    _ => analysis
                        .unclear
                        .push("This shell runs text only it knows.".into()),
                }
            } else {
                analysis.unclear.push("This starts another shell.".into());
            }
        }
        "alias" => {
            for (word, _) in &words[1..] {
                if let Some((_, text)) = word.split_once('=') {
                    analyze_into(text, depth + 1, analysis);
                }
            }
        }
        "trap" => {
            if let Some((text, _)) = words.get(1).filter(|(word, _)| !word.starts_with('-')) {
                analyze_into(text, depth + 1, analysis);
            }
        }
        _ if CONTAINERS.contains(&name) && words.get(1).is_some_and(|(w, _)| w == "exec") => {
            let rest = &words[2..];
            let start = match rest.iter().position(|(word, _)| word == "--") {
                Some(dashes) => dashes + 1,
                None => {
                    // Options, some with a value of their own, and then the container.
                    let mut at = 0;
                    while let Some((word, _)) = rest.get(at).filter(|(w, _)| w.starts_with('-')) {
                        at += if matches!(
                            word.as_str(),
                            "-e" | "--env"
                                | "-u"
                                | "--user"
                                | "-w"
                                | "--workdir"
                                | "--env-file"
                                | "-c"
                                | "--container"
                                | "-n"
                                | "--namespace"
                        ) {
                            2
                        } else {
                            1
                        };
                    }
                    at + 1
                }
            };
            match rest.get(start..).filter(|inner| !inner.is_empty()) {
                Some(inner) => run(inner, analysis),
                None => analysis
                    .unclear
                    .push(format!("What {name} runs here is not understood.")),
            }
        }
        _ => {}
    }
}

/// A command's options and other words.
fn command_of(name: String, words: &[(String, bool)]) -> Command {
    let mut command = Command {
        name,
        ..Command::default()
    };
    let mut after_dashes = false;
    for (word, plain) in words {
        if !plain {
            command.unresolved = true;
        }
        if after_dashes {
            command.words.push(word.clone());
        } else if word == "--" {
            after_dashes = true;
        } else if let Some(long) = word.strip_prefix("--") {
            command
                .long
                .push(long.split('=').next().unwrap_or(long).to_ascii_lowercase());
        } else if let Some(short) = word.strip_prefix('-') {
            if short.is_empty() {
                command.words.push(word.clone());
            } else {
                // PowerShell's options are whole words after one dash, so both readings are kept.
                command.long.push(
                    short
                        .split(':')
                        .next()
                        .unwrap_or(short)
                        .to_ascii_lowercase(),
                );
                if short.chars().all(|c| c.is_ascii_alphabetic()) {
                    command.short.extend(short.chars());
                }
            }
        } else {
            command.words.push(word.clone());
        }
    }
    command
}

/// Where the system's own programs are, so that running `/bin/rm` is just `rm`.
const KNOWN_PATHS: [&str; 6] = [
    "/bin/",
    "/usr/bin/",
    "/sbin/",
    "/usr/sbin/",
    "/usr/local/bin/",
    "/usr/local/sbin/",
];

fn is_shell_command_flag(word: &str) -> bool {
    word.len() >= 2 && word.starts_with('-') && !word.starts_with("--") && word.contains('c')
}

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

pub fn analyze(line: &str) -> Analysis {
    let mut analysis = Analysis::default();
    analyze_into(line, 0, &mut analysis);
    analysis
}

/// A rule's command, split into what it asks a command to have.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pattern {
    name: String,
    short: Vec<char>,
    long: Vec<String>,
    words: Vec<String>,
}

fn pattern(text: &str) -> Result<Pattern, String> {
    if text.trim().is_empty() || text.len() > MOST_FIELD_BYTES || text.chars().any(char::is_control)
    {
        return Err(
            "A rule needs a command of 1 to 1024 characters, with no control characters.".into(),
        );
    }
    let mut parts = text.split_whitespace();
    let name = base_name(parts.next().unwrap_or("")).to_ascii_lowercase();
    let mut found = Pattern {
        name,
        short: Vec::new(),
        long: Vec::new(),
        words: Vec::new(),
    };
    for part in parts {
        if let Some(long) = part.strip_prefix("--") {
            found.long.push(long.to_ascii_lowercase());
        } else if let Some(short) = part.strip_prefix('-') {
            // One dash can be letters or, for PowerShell, a word: long enough means a word.
            if short.chars().count() > 3 {
                found.long.push(short.to_ascii_lowercase());
            } else {
                found.short.extend(short.chars());
            }
        } else {
            found.words.push(part.to_string());
        }
    }
    Ok(found)
}

/// What a letter means spelled out, for the commands where that matters most.
fn long_for(name: &str, letter: char) -> Option<&'static str> {
    Some(match (name, letter) {
        ("rm" | "chmod" | "chown" | "chgrp" | "cp", 'r' | 'R') => "recursive",
        ("rm" | "cp" | "mv" | "git", 'f') => "force",
        ("git", 'd') => "delete",
        _ => return None,
    })
}

fn matches_pattern(command: &Command, wanted: &Pattern) -> bool {
    // mkfs.ext4 and the like are one tool under several names.
    let same =
        command.name == wanted.name || (wanted.name == "mkfs" && command.name.starts_with("mkfs."));
    if !same {
        return false;
    }
    let has_letter = |letter: char| {
        command.short.contains(&letter)
            || (command.name == "rm"
                && matches!(letter, 'r' | 'R')
                && (command.short.contains(&'r') || command.short.contains(&'R')))
            || long_for(&command.name, letter)
                .is_some_and(|long| command.long.iter().any(|have| have == long))
    };
    wanted.short.iter().all(|letter| has_letter(*letter))
        && wanted.long.iter().all(|long| {
            command.long.iter().any(|have| have == long)
                || (long == "force" && command.name == "git" && command.short.contains(&'f'))
                || (long == "recursive"
                    && (command.short.contains(&'r') || command.short.contains(&'R')))
        })
        && wanted.words.iter().all(|word| {
            command
                .words
                .iter()
                .any(|have| have.eq_ignore_ascii_case(word))
        })
}

/// Resolves `.` and `..` as text, so `/a/b/../../etc` is seen for what it is. None if it has no fixed
/// place: relative, or under `~`, or holding a part only the shell knows.
fn normal_path(path: &str, folder: Option<&str>) -> Option<String> {
    if path.contains('$') {
        return None;
    }
    let joined = if absolute(path) {
        path.replace('\\', "/")
    } else {
        if path.starts_with('~') {
            return None;
        }
        format!("{}/{}", folder?.trim_end_matches('/'), path).replace('\\', "/")
    };
    let (prefix, rest) = match joined.as_bytes().get(1) {
        Some(b':') => joined.split_at(2),
        _ => ("", joined.as_str()),
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    Some(format!("{prefix}/{}", parts.join("/")))
}

/// `/srv/data/*` covers everything below that folder but not the folder, `/srv/data` only that exact
/// place, and a `*` or `?` elsewhere stays within its own part of the path.
fn path_matches(path: &str, allowed: &str) -> bool {
    let insensitive = allowed.as_bytes().get(1) == Some(&b':');
    let (path, allowed) = if insensitive {
        (path.to_ascii_lowercase(), allowed.to_ascii_lowercase())
    } else {
        (path.to_string(), allowed.to_string())
    };
    let allowed = allowed.replace('\\', "/");
    if let Some(folder) = allowed.strip_suffix("/*") {
        if let Some(rest) = path.strip_prefix(folder) {
            let below = rest.strip_prefix('/').is_some_and(|rest| !rest.is_empty());
            if !folder.contains(['*', '?']) {
                return below;
            }
        }
    }
    let wanted: Vec<&str> = allowed.split('/').collect();
    let have: Vec<&str> = path.split('/').collect();
    if allowed.ends_with("/*") && have.len() > wanted.len() {
        return have[..wanted.len() - 1]
            .iter()
            .zip(&wanted)
            .all(|(h, w)| part_matches(h, w));
    }
    wanted.len() == have.len() && have.iter().zip(&wanted).all(|(h, w)| part_matches(h, w))
}

fn part_matches(have: &str, wanted: &str) -> bool {
    fn walk(have: &[char], wanted: &[char]) -> bool {
        match wanted.split_first() {
            None => have.is_empty(),
            Some(('*', rest)) => (0..=have.len()).any(|skip| walk(&have[skip..], rest)),
            Some(('?', rest)) => !have.is_empty() && walk(&have[1..], rest),
            Some((c, rest)) => have.first() == Some(c) && walk(&have[1..], rest),
        }
    }
    let (have, wanted): (Vec<char>, Vec<char>) = (have.chars().collect(), wanted.chars().collect());
    wanted.iter().filter(|c| **c == '*').count() <= 8 && walk(&have, &wanted)
}

/// Whether every place this command touches is inside the rule's paths. Anything that cannot be
/// placed means no: for an allow rule that falls through to asking.
fn all_inside(command: &Command, paths: &[String], folder: Option<&str>) -> bool {
    if command.unresolved || command.words.is_empty() {
        return false;
    }
    command.words.iter().all(|word| {
        // A wildcard stays under what comes before it, so the part before it is what must be inside.
        if word.contains(['*', '?', '[']) && word.contains("..") {
            return false;
        }
        normal_path(word, folder).is_some_and(|place| {
            let lookup = place.replace(['[', ']'], "");
            paths.iter().any(|allowed| path_matches(&lookup, allowed))
        })
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Inside,
    /// Where it ends up is only known to the shell, and that could be there.
    Maybe,
    Outside,
}

/// Whether a command touches any of these places, including through a folder that holds them.
fn reach(command: &Command, paths: &[String], folder: Option<&str>) -> Reach {
    let mut found = if command.unresolved {
        Reach::Maybe
    } else {
        Reach::Outside
    };
    for word in &command.words {
        let Some(place) = normal_path(word, folder) else {
            if found == Reach::Outside {
                found = Reach::Maybe;
            }
            continue;
        };
        let holds = |blocked: &String| {
            let inner = blocked.strip_suffix("/*").unwrap_or(blocked);
            place == "/" || inner.starts_with(&format!("{}/", place.trim_end_matches('/')))
        };
        if paths
            .iter()
            .any(|blocked| path_matches(&place, blocked) || holds(blocked))
        {
            return Reach::Inside;
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Allow,
    Ask,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub verdict: Verdict,
    pub reason: String,
    /// This might reach something blocked, so Approve All Future Requests does not cover it.
    pub near_block: bool,
}

impl Decision {
    pub fn allow(reason: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::Allow,
            reason: reason.into(),
            near_block: false,
        }
    }
    fn ask(reason: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::Ask,
            reason: reason.into(),
            near_block: false,
        }
    }
    fn block(reason: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::Block,
            reason: reason.into(),
            near_block: false,
        }
    }
    /// A decision an adapter has already made, for this window to ask about or record.
    pub fn requested(_blocked: bool, reason: String, near_block: bool) -> Self {
        Self {
            verdict: Verdict::Ask,
            reason,
            near_block,
        }
    }
    /// An approval list that cannot be read must not mean everything runs.
    /// Blocks cannot be seen in a list that cannot be read, so Approve All does not cover this.
    pub fn unreadable(error: &str) -> Self {
        let mut decision = Self::ask(format!(
            "{error} Nothing runs without asking until it is fixed."
        ));
        decision.near_block = true;
        decision
    }
    /// With Approve All Future Requests on, what would ask runs. A block never does, and neither
    /// does anything that might turn out to be blocked once the shell has worked out where it goes.
    pub fn approved_by_all(&self) -> bool {
        self.verdict == Verdict::Ask && !self.near_block
    }
    /// What ends up happening, given whether Approve All Future Requests is on.
    pub fn outcome(&self, approve_all: bool) -> Verdict {
        if approve_all && self.approved_by_all() {
            Verdict::Allow
        } else {
            self.verdict
        }
    }
    fn weight(&self) -> u8 {
        match self.verdict {
            Verdict::Allow => 0,
            Verdict::Ask if self.near_block => 2,
            Verdict::Ask => 1,
            Verdict::Block => 3,
        }
    }
}

/// The most specific rule wins, and a rule naming where it applies is more specific than one that
/// does not: so `rm -rf` can ask everywhere and be allowed in one folder.
fn decide_command(policy: &Policy, command: &Command, folder: Option<&str>) -> Decision {
    let rules: Vec<(&Rule, Pattern)> = policy
        .rules
        .iter()
        .filter_map(|rule| pattern(&rule.command).ok().map(|found| (rule, found)))
        .filter(|(_, found)| matches_pattern(command, found))
        .collect();
    let described = |rule: &Rule| {
        let mut text = format!("the rule for {}", rule.command);
        if !rule.paths.is_empty() {
            text.push_str(&format!(" in {}", rule.paths.join(", ")));
        }
        if !rule.hosts.is_empty() {
            text.push_str(&format!(" on {}", rule.hosts.join(", ")));
        }
        text
    };
    for (rule, _) in &rules {
        if rule.action == Action::Block
            && !rule.paths.is_empty()
            && reach(command, &rule.paths, folder) == Reach::Inside
        {
            return Decision::block(format!("Blocked by {}.", described(rule)));
        }
    }
    let mut ordered: Vec<&(&Rule, Pattern)> = rules
        .iter()
        .filter(|(rule, _)| rule.action == Action::Block)
        .collect();
    ordered.extend(rules.iter().filter(|(rule, _)| rule.action == Action::Ask));
    for (rule, _) in ordered {
        // Blocking takes being sure. If it only might be there, that is for a person to look at.
        if !rule.paths.is_empty() {
            match reach(command, &rule.paths, folder) {
                Reach::Inside => {
                    return Decision::ask(format!("Needs approval under {}.", described(rule)))
                }
                Reach::Maybe => {
                    let mut decision = Decision::ask(format!(
                        "This could reach what is covered by {}.",
                        described(rule)
                    ));
                    decision.near_block = rule.action == Action::Block;
                    return decision;
                }
                Reach::Outside => {}
            }
        }
    }
    for (rule, _) in &rules {
        if rule.action == Action::Allow
            && !rule.paths.is_empty()
            && all_inside(command, &rule.paths, folder)
        {
            return Decision::allow(format!("Allowed by {}.", described(rule)));
        }
    }
    for (rule, _) in &rules {
        if rule.action == Action::Block && rule.paths.is_empty() {
            return Decision::block(format!("Blocked by {}.", described(rule)));
        }
    }
    for (rule, _) in &rules {
        if rule.action == Action::Ask && rule.paths.is_empty() {
            return Decision::ask(format!("Needs approval under {}.", described(rule)));
        }
    }
    for (rule, _) in &rules {
        if rule.action == Action::Allow && rule.paths.is_empty() {
            return Decision::allow(format!("Allowed by {}.", described(rule)));
        }
    }
    // An allow rule that named a place this is not in says something is wrong with where it goes.
    if rules.iter().any(|(rule, _)| rule.action == Action::Allow) {
        return Decision::ask(format!(
            "{} is only allowed in certain places, and this is not one of them.",
            command.name
        ));
    }
    match policy.mode {
        Mode::Listed => Decision::allow("No rule covers this."),
        Mode::Strict => Decision::ask(format!("Nothing allows {} yet.", command.name)),
    }
}

/// Writing over a device or a system file with `>` is dangerous whatever the command doing it.
fn decide_redirect(target: &str) -> Option<Decision> {
    let place = target.replace('\\', "/");
    if place == "/dev/null"
        || place == "/dev/stdout"
        || place == "/dev/stderr"
        || place == "/dev/tty"
    {
        return None;
    }
    (place.starts_with("/dev/")
        || place.starts_with("/etc/")
        || place.starts_with("/boot/")
        || place.starts_with("/sys/")
        || place.starts_with("/proc/"))
    .then(|| Decision::ask(format!("This writes straight to {target}.")))
}

/// One finished line, as an agent would run it. `folder` is the shell's folder, if known.
pub fn decide(policy: &Policy, line: &str, folder: Option<&str>) -> Decision {
    if line.trim().is_empty() {
        return Decision::allow("An empty line.");
    }
    let policy = &policy.for_commands();
    let analysis = analyze(line);
    let mut worst = Decision::allow("No rule covers this.");
    for command in &analysis.commands {
        let decision = decide_command(policy, command, folder);
        if decision.weight() > worst.weight()
            || (worst.verdict == Verdict::Allow
                && decision.verdict == Verdict::Allow
                && decision.reason.starts_with("Allowed"))
        {
            worst = decision;
        }
        // Writing over a device or a system file asks in the strict mode, where nothing asked of
        // is let through; otherwise only rules ask.
        if policy.mode == Mode::Strict {
            for target in &command.redirects {
                if let Some(decision) = decide_redirect(target) {
                    if decision.weight() > worst.weight() {
                        worst = decision;
                    }
                }
            }
        }
    }
    // What runs a command, such as sudo, only counts where a rule names it: strictness is about the
    // command itself.
    let named = Policy {
        mode: Mode::Listed,
        ..policy.clone()
    };
    for runner in &analysis.runners {
        let decision = decide_command(&named, runner, folder);
        if decision.weight() > worst.weight() {
            worst = decision;
        }
    }
    if !policy.guards() {
        return worst;
    }
    if policy.mode == Mode::Strict && worst.weight() < 1 {
        if let Some(name) = analysis.loads.first() {
            worst = Decision::ask(format!(
                "This sets {name}, which decides what programs run or load."
            ));
        }
    }
    // The policy's own file is not something an agent should be changing unseen, while it has
    // rules to change.
    if line.contains("agent_policy") && worst.weight() < 1 {
        worst = Decision::ask("This mentions the approval list itself.");
    }
    if worst.verdict != Verdict::Block && !worst.near_block {
        if let Some(reason) = analysis.unclear.first() {
            return Decision::ask(unclear(policy, reason));
        }
    }
    worst
}

/// Why something that cannot be followed asks.
fn unclear(policy: &Policy, reason: &str) -> String {
    if policy.mode == Mode::Strict {
        reason.to_string()
    } else {
        format!("{reason} A rule in the approval list could be hidden in it.")
    }
}

/// A file operation from the agent tools, which is exact rather than read from a line of text.
pub fn decide_file(policy: &Policy, command: &str, paths: &[String]) -> Decision {
    let policy = &policy.for_commands();
    let mut analysis = Analysis::default();
    let Ok(found) = pattern(command) else {
        return Decision::ask("This file operation is not understood.");
    };
    analysis.commands.push(Command {
        name: found.name,
        short: found.short,
        long: found.long,
        words: paths.to_vec(),
        unresolved: false,
        redirects: Vec::new(),
    });
    let mut worst = Decision::allow("No rule covers this.");
    for command in &analysis.commands {
        let decision = decide_command(policy, command, None);
        if decision.weight() >= worst.weight() {
            worst = decision;
        }
    }
    worst
}

/// Several file operations that one request makes, such as a permission change that also
/// changes the owner: the strictest decision of them all.
pub fn decide_files(policy: &Policy, requests: &[(&str, Vec<String>)]) -> Decision {
    let mut worst = Decision::allow("No rule covers this.");
    for (command, paths) in requests {
        let decision = decide_file(policy, command, paths);
        if decision.weight() >= worst.weight() {
            worst = decision;
        }
    }
    worst
}

/// Only the connection and tunnel rules, for one host.
fn decide_opening(policy: &Policy, name: &str, word: &str, host: &str) -> Decision {
    let mut scoped = policy.for_host(Some(host));
    scoped.rules.retain(is_connection_rule);
    let command = Command {
        name: name.into(),
        short: Vec::new(),
        long: Vec::new(),
        words: vec![word.to_ascii_lowercase()],
        unresolved: false,
        redirects: Vec::new(),
    };
    decide_command(&scoped, &command, None)
}

/// An agent opening a connection, by its protocol such as `ssh`, `sftp` or `vnc`, to a host.
pub fn decide_connection(policy: &Policy, protocol: &str, host: &str) -> Decision {
    decide_opening(policy, CONNECT, protocol, host)
}

/// An agent starting a tunnel, `local`, `remote` or `dynamic`, on a connection to a host.
pub fn decide_tunnel(policy: &Policy, kind: &str, host: &str) -> Decision {
    decide_opening(policy, TUNNEL, kind, host)
}

/// A saved session an agent has opened as `protocol`, held to the list as if the agent did all that it
/// does by itself: the connection, the jump host before it, the command that runs in place of a shell,
/// and each tunnel that starts with it. Opened as files, only the connections count.
pub fn decide_session(policy: &Policy, protocol: &str, session: &crate::Session) -> Decision {
    use crate::Settings;
    let mut worst = decide_connection(policy, protocol, &session.host);
    let mut keep = |decision: Decision| {
        if decision.weight() > worst.weight() {
            worst = decision;
        }
    };
    if let Settings::Ssh { options, .. } | Settings::Sftp { options, .. } = &session.settings {
        if !options.jump_host.is_empty() {
            let host = crate::sftp::jump_endpoint(&options.jump_host, "user")
                .map_or_else(|_| options.jump_host.clone(), |(_, host, _)| host);
            keep(decide_connection(policy, "ssh", &host));
        }
    }
    if protocol != session.settings.protocol_name().to_ascii_lowercase() {
        return worst;
    }
    let (command, on) = match &session.settings {
        Settings::Ssh { options, .. } => (options.command.clone(), session.host.as_str()),
        Settings::Rsh { command, .. } => (command.clone(), session.host.as_str()),
        Settings::Rdp { options, .. } => (options.start_program.clone(), session.host.as_str()),
        // A shell by itself runs nothing yet, and each line an agent types in it is judged. It takes no
        // arguments here, so nothing is hidden in it: only a rule that names it counts.
        Settings::Shell { program, .. } if is_a_shell(program) => {
            let named = Policy {
                mode: Mode::Listed,
                ..policy.for_host(Some("localhost")).for_commands()
            };
            for command in &analyze(&format!("\"{program}\"")).commands {
                keep(decide_command(&named, command, None));
            }
            (String::new(), "localhost")
        }
        Settings::Shell { program, .. } if !program.is_empty() => {
            (format!("\"{program}\""), "localhost")
        }
        _ => (String::new(), "localhost"),
    };
    keep(decide(&policy.for_host(Some(on)), &command, None));
    for tunnel in &session.tunnels {
        if tunnel.start != crate::TunnelStart::Manual {
            let forward = serde_json::to_value(&tunnel.forward).unwrap_or_default();
            let kind = forward["kind"].as_str().unwrap_or("");
            keep(decide_tunnel(policy, kind, &session.host));
        }
    }
    worst
}

/// An agent's script on a Database tab connected to `host`: each kind of statement in it (see
/// `database::sql::statement_kinds`) is judged by the `sql` rules for that host, and the strictest
/// answer counts. With no rule, nothing asks. A change on a Production session always waits for a
/// person, whatever the rules allow, and Approve All Future Requests does not answer for it.
pub fn decide_database(
    policy: &Policy,
    host: &str,
    kinds: &[String],
    changes: bool,
    production: bool,
) -> Decision {
    let mut worst = Decision::allow("No rule covers this.");
    for kind in kinds {
        let decision = decide_opening(policy, SQL, kind, host);
        if decision.weight() >= worst.weight() {
            worst = decision;
        }
    }
    if production && changes && worst.verdict != Verdict::Block {
        worst = Decision {
            verdict: Verdict::Ask,
            reason: "This is a Production session, and the script may change data: a person answers each such request.".into(),
            near_block: true,
        };
    }
    worst
}

/// What a person tries on the rules page: a connection or tunnel when it starts with one of
/// those words, otherwise a command line, on a host when one is given.
pub fn decide_try(policy: &Policy, line: &str, host: Option<&str>) -> Decision {
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or("").to_ascii_lowercase();
    if first == CONNECT || first == TUNNEL || first == SQL {
        let word = words.next().unwrap_or("");
        let host = host.unwrap_or("");
        return decide_opening(policy, &first, word, host);
    }
    decide(&policy.for_host(host), line, None)
}

/// What an agent has typed so far on the current line, since a command can arrive in pieces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineTracker {
    held: String,
    /// Something happened that this cannot follow, such as recalling history or completing a word.
    unknown: Option<String>,
}

/// What agent input comes to, once it has been read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub decision: Decision,
    /// The lines this would finish, for showing a person.
    pub lines: Vec<String>,
}

impl LineTracker {
    pub fn current(&self) -> &str {
        &self.held
    }
    /// What takes back everything followed so far, in any shell: not Ctrl+U, which only clears a line
    /// in some of them. What could not be followed stays unknown, so the next line still asks.
    pub fn erase(&mut self) -> String {
        let keys = "\u{7f}".repeat(self.held.chars().count());
        self.held.clear();
        keys
    }
    /// Text that finishes no line changes nothing yet, so it needs no decision of its own.
    pub fn check_text(&self, policy: &Policy, text: &str, folder: Option<&str>) -> Option<Checked> {
        let mut pending = self.held.clone();
        let mut lines = Vec::new();
        for c in text.chars() {
            match c {
                '\r' | '\n' | CTRL_O => lines.push(std::mem::take(&mut pending)),
                _ => {
                    if matches!(c, '\u{18}' | '\u{1b}') && !pending.is_empty() {
                        lines.push(pending.clone());
                    }
                    pending.push(c);
                }
            }
        }
        (!lines.is_empty()).then(|| self.judge(policy, lines, folder))
    }
    /// What Return would run right now.
    pub fn check_return(&self, policy: &Policy, folder: Option<&str>) -> Checked {
        self.judge(policy, vec![self.held.clone()], folder)
    }
    fn judge(&self, policy: &Policy, lines: Vec<String>, folder: Option<&str>) -> Checked {
        let mut worst = Decision::allow("No rule covers this.");
        for line in &lines {
            let decision = decide(policy, line, folder);
            if decision.weight() > worst.weight() {
                worst = decision;
            }
        }
        let rules = policy.for_commands();
        if worst.verdict != Verdict::Block && !worst.near_block && rules.guards() {
            // A character such as Ctrl+U can make a shell run something else than the line shows.
            if lines.iter().any(|line| line.chars().any(char::is_control)) {
                worst = Decision::ask(unclear(
                    &rules,
                    "This line holds keys whose effect cannot be followed.",
                ));
            } else if let Some(reason) = &self.unknown {
                worst = Decision::ask(unclear(&rules, reason));
            }
        }
        Checked {
            decision: worst,
            lines,
        }
    }
    /// Records text that went to the terminal.
    pub fn sent_text(&mut self, text: &str) {
        let mut rest = text;
        while let Some(end) = rest.find(['\r', '\n']) {
            rest = &rest[end + 1..];
            self.held.clear();
            self.unknown = None;
        }
        for c in rest.chars() {
            match c {
                CTRL_O => {
                    self.held.clear();
                    self.unknown = Some(HISTORY.into());
                }
                '\u{7f}' | '\u{8}' => {
                    self.held.pop();
                }
                '\u{3}' => {
                    self.held.clear();
                    self.unknown = None;
                }
                c if c.is_control() => {
                    self.unknown =
                        Some("This line used keys whose effect cannot be followed.".into())
                }
                c => self.held.push(c),
            }
        }
        if self.held.len() > MOST_HELD_BYTES {
            self.held.clear();
            self.unknown = Some("This line is too long to follow.".into());
        }
    }
    /// Records a named key that went to the terminal.
    pub fn sent_key(&mut self, key: &str) {
        match key {
            "Return" | "Enter" | "Ctrl+M" | "Ctrl+J" | "Ctrl+C" => {
                self.held.clear();
                self.unknown = None;
            }
            "Backspace" => {
                self.held.pop();
            }
            // It runs the line, and brings back the one after it in the history.
            "Ctrl+O" => {
                self.held.clear();
                self.unknown = Some(HISTORY.into());
            }
            "Up" | "Down" | "PageUp" | "PageDown" | "Ctrl+R" | "Ctrl+P" | "Ctrl+N" => {
                self.unknown = Some(HISTORY.into());
            }
            "Tab" => {
                self.unknown = Some(
                    "The shell completed part of this line, which is not visible here.".into(),
                );
            }
            // Ctrl+U clears a line in bash, and in Windows PowerShell only adds a character to it.
            "Left" | "Right" | "Home" | "End" | "Delete" | "Ctrl+A" | "Ctrl+E" | "Ctrl+W"
            | "Ctrl+K" | "Ctrl+Y" | "Ctrl+U" => {
                self.unknown =
                    Some("This line was edited in ways that cannot be followed here.".into());
            }
            // Escape and the rest can recall or change text in some shells.
            _ => {
                self.unknown = Some("This line used keys whose effect cannot be followed.".into());
            }
        }
    }
}

/// Ctrl+O as a character. Bash, zsh and PowerShell's Emacs keys run the line with it.
const CTRL_O: char = '\u{f}';
const HISTORY: &str = "This line came from the shell's history, which is not visible here.";

/// Whether a key sends what is on the line.
fn finishes_line(key: &str) -> bool {
    matches!(
        key,
        "Return" | "Enter" | "KP_Enter" | "Ctrl+M" | "Ctrl+J" | "Ctrl+O"
    )
}

/// Whether a key can lead to the line being run without Return: Ctrl+X Ctrl+E runs it once an
/// editor closes, and Escape or Alt with a letter runs it in zsh. Only keys known to move, change or
/// drop the line are left out.
fn may_run_line(key: &str) -> bool {
    let control = |letters: &str| {
        key.strip_prefix("Ctrl+")
            .is_some_and(|l| l.len() == 1 && letters.contains(l))
    };
    !(matches!(
        key,
        "Up" | "Down"
            | "Left"
            | "Right"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "Insert"
            | "Delete"
            | "Backspace"
            | "Tab"
            | "Backtab"
    ) || control("ABCDEFGHIKLNPQRSTUVWYZ")
        || key
            .strip_prefix('F')
            .is_some_and(|n| n.parse::<u8>().is_ok()))
}

/// What agent input comes to, if it finishes a line: nothing to decide otherwise. A list that cannot
/// be read still shows what would run, and means asking.
pub fn check_input(
    policy: &Result<Policy, String>,
    line: &LineTracker,
    text: Option<&str>,
    key: Option<&str>,
) -> Option<Checked> {
    let rules = policy.as_ref().ok().cloned().unwrap_or_default();
    let mut checked = match (text, key) {
        (Some(text), _) => line.check_text(&rules, text, None),
        (_, Some(key)) if finishes_line(key) => Some(line.check_return(&rules, None)),
        (_, Some(key))
            if may_run_line(key)
                && (!line.held.is_empty() || line.unknown.as_deref() == Some(HISTORY)) =>
        {
            Some(line.check_return(&rules, None))
        }
        _ => None,
    }?;
    if let Err(error) = policy {
        checked.decision = Decision::unreadable(error);
    }
    Some(checked)
}

/// What a macro types, held to the list as if an agent typed it: the strictest answer to any line it
/// finishes, or leaves for something else to finish.
pub fn decide_macro(policy: &Policy, steps: &[crate::workspace::MacroStep]) -> Decision {
    use crate::workspace::MacroStep;
    let rules = Ok(policy.clone());
    let mut line = LineTracker::default();
    let mut worst = Decision::allow("No rule covers this.");
    let mut keep = |decision: Decision| {
        if decision.weight() > worst.weight() {
            worst = decision;
        }
    };
    for step in steps {
        match step {
            MacroStep::Paste { text } | MacroStep::Text { text, .. } => {
                if let Some(checked) = check_input(&rules, &line, Some(text), None) {
                    keep(checked.decision);
                }
                line.sent_text(text);
            }
            MacroStep::Key { key } => {
                if let Some(checked) = check_input(&rules, &line, None, Some(key)) {
                    keep(checked.decision);
                }
                line.sent_key(key);
            }
            MacroStep::Sleep { .. } | MacroStep::Wait { .. } => {}
        }
    }
    keep(line.check_return(policy, None).decision);
    worst
}

/// What to do with agent input, once rules and any standing approval have been applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Go,
    Refused(String),
    Waiting { id: u64, reason: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingRequest {
    pub id: u64,
    pub tab: String,
    pub host: String,
    pub action: String,
    pub reason: String,
    /// Approve All Future Requests does not cover this, and the prompt says so.
    pub near_block: bool,
    #[serde(skip)]
    created: std::time::Instant,
}

/// How long a request waits for a person before it counts as refused.
const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(180);
const MOST_WAITING: usize = 32;
const MOST_REMEMBERED: usize = 256;
const MOST_SHOWN_BYTES: usize = 4096;
const PURGE_EVERY: u64 = 86_400;

/// Who has been asked what. A person answers only through the window: there is no agent operation
/// that reaches `answer` or `set_approve_all`.
#[derive(Default)]
pub struct ApprovalCenter {
    directory: Option<std::path::PathBuf>,
    approve_all: bool,
    pending: Vec<PendingRequest>,
    settled: std::collections::BTreeMap<u64, &'static str>,
    /// Why a request ended as it did, when that is more than its state.
    notes: std::collections::BTreeMap<u64, String>,
    /// Requests the person's own reviewer of the risk meter is looking at, and since when.
    reviewing: std::collections::BTreeMap<u64, std::time::Instant>,
    next_id: u64,
    last_purge: u64,
    logged: u64,
}

fn seconds_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn shown(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if out.len() > MOST_SHOWN_BYTES {
        // The middle goes, not the end: what a long command ends with matters as much.
        let mut start = MOST_SHOWN_BYTES * 3 / 4;
        while !out.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = out.len() - MOST_SHOWN_BYTES / 4;
        while !out.is_char_boundary(end) {
            end += 1;
        }
        out.replace_range(start..end, "\u{2026}");
    }
    out
}

impl ApprovalCenter {
    pub fn set_directory(&mut self, directory: std::path::PathBuf) {
        self.directory = Some(directory);
    }
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }
    pub fn policy(&self) -> Result<Policy, String> {
        match &self.directory {
            Some(directory) => Policy::load(&policy_path(directory)),
            None => Err("The approval list has no place to be read from.".into()),
        }
    }
    pub fn save_policy(&self, policy: &Policy) -> Result<(), String> {
        let directory = self
            .directory
            .as_ref()
            .ok_or("The approval list has no place to be saved.")?;
        policy.save(&policy_path(directory))
    }
    pub fn approve_all(&self) -> bool {
        self.approve_all
    }
    pub fn pending(&self) -> &[PendingRequest] {
        &self.pending
    }
    pub fn logged(&self) -> u64 {
        self.logged
    }
    /// The newest entries of the action log, newest first.
    pub fn recent_actions(&self, limit: usize) -> Vec<serde_json::Value> {
        self.directory
            .as_ref()
            .map_or_else(Vec::new, |d| ActionLog::new(d).recent(limit))
    }
    pub fn log_folder(&self) -> Option<std::path::PathBuf> {
        self.directory
            .as_ref()
            .map(|d| ActionLog::new(d).folder().to_path_buf())
    }
    fn record(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        reason: &str,
        under_approve_all: bool,
    ) -> Result<(), String> {
        let directory = self
            .directory
            .as_ref()
            .ok_or("The action log has no place to be written.")?;
        ActionLog::new(directory).record(
            seconds_now(),
            &ActionRecord {
                tab: tab.into(),
                host: host.into(),
                action: action.into(),
                reason: reason.into(),
                under_approve_all,
            },
        )?;
        self.logged += 1;
        Ok(())
    }
    /// Applies a decision to something an agent wants to do. Under Approve All Future Requests,
    /// what cannot be recorded does not run.
    pub fn request(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        decision: &Decision,
        secret: bool,
    ) -> Gate {
        let policy = self.policy();
        let log_everything = policy.as_ref().is_ok_and(|p| p.log_everything);
        let written = if secret && decision.reason == "No rule covers this." {
            "[typed at a password prompt]".to_string()
        } else {
            shown(action)
        };
        match decision.outcome(self.approve_all) {
            Verdict::Block => Gate::Refused(decision.reason.clone()),
            Verdict::Allow => {
                if self.approve_all || log_everything {
                    let under_approve_all = self.approve_all;
                    if let Err(error) =
                        self.record(tab, host, &written, &decision.reason, under_approve_all)
                    {
                        return Gate::Refused(format!("{error} So this was not run."));
                    }
                }
                Gate::Go
            }
            Verdict::Ask => {
                self.expire();
                if self.pending.len() >= MOST_WAITING {
                    return Gate::Refused(
                        "Too many requests are already waiting for an answer.".into(),
                    );
                }
                self.next_id += 1;
                let id = self.next_id;
                self.pending.push(PendingRequest {
                    id,
                    tab: shown(tab),
                    host: shown(host),
                    action: crate::agent_prompt::asked(action),
                    reason: shown(&decision.reason),
                    near_block: decision.near_block,
                    created: std::time::Instant::now(),
                });
                Gate::Waiting {
                    id,
                    reason: decision.reason.clone(),
                }
            }
        }
    }
    fn remember(&mut self, id: u64, state: &'static str) {
        self.settled.insert(id, state);
        while self.settled.len() > MOST_REMEMBERED {
            self.settled.pop_first();
        }
        while self.notes.len() > MOST_REMEMBERED {
            self.notes.pop_first();
        }
    }
    /// Holds a request while the risk meter's reviewer of the person's own is asked; it reads as
    /// waiting until [`ApprovalCenter::finish_review`] or [`ApprovalCenter::refuse_review`].
    pub fn start_review(&mut self) -> u64 {
        self.next_id += 1;
        self.reviewing
            .insert(self.next_id, std::time::Instant::now());
        self.next_id
    }
    pub fn reviewing(&self, id: u64) -> bool {
        self.reviewing.contains_key(&id)
    }
    /// Applies the decision made once the reviewer has answered, under the request's own number:
    /// allowed, refused, or asked of a person as any other request.
    pub fn finish_review(
        &mut self,
        id: u64,
        tab: &str,
        host: &str,
        action: &str,
        decision: &Decision,
    ) -> Gate {
        self.reviewing.remove(&id);
        match self.request(tab, host, action, decision, false) {
            Gate::Go => {
                self.remember(id, "approved");
                Gate::Go
            }
            Gate::Refused(reason) => {
                self.notes.insert(id, reason.clone());
                self.remember(id, "denied");
                Gate::Refused(reason)
            }
            Gate::Waiting { id: asked, reason } => {
                if let Some(request) = self.pending.iter_mut().find(|p| p.id == asked) {
                    request.id = id;
                }
                Gate::Waiting { id, reason }
            }
        }
    }
    pub fn refuse_review(&mut self, id: u64, reason: &str) {
        self.reviewing.remove(&id);
        self.notes.insert(id, reason.to_string());
        self.remember(id, "denied");
    }
    /// Why a request ended as it did, or what it waits for, when known.
    pub fn note_of(&self, id: u64) -> Option<String> {
        if self.reviewing.contains_key(&id) {
            return Some("The risk meter's reviewer of your own is looking at it.".into());
        }
        self.notes.get(&id).cloned()
    }
    /// Records something that needs no decision, if everything is being recorded. Whether it did is
    /// returned, and failing to means it should not run.
    pub fn note(
        &mut self,
        tab: &str,
        host: &str,
        action: &str,
        reason: &str,
    ) -> Result<bool, String> {
        let log_everything = self.policy().is_ok_and(|p| p.log_everything);
        if !self.approve_all && !log_everything {
            return Ok(false);
        }
        let under_approve_all = self.approve_all;
        self.record(tab, host, &shown(action), reason, under_approve_all)?;
        Ok(true)
    }
    /// Only ever called from the window.
    pub fn answer(&mut self, id: u64, allow: bool) -> Result<(), String> {
        let at = self
            .pending
            .iter()
            .position(|p| p.id == id)
            .ok_or("This request is no longer waiting.")?;
        let request = self.pending.remove(at);
        if allow {
            let _ = self.note(
                &request.tab,
                &request.host,
                &request.action,
                &request.reason,
            );
        }
        self.remember(id, if allow { "approved" } else { "denied" });
        Ok(())
    }
    /// Only ever called from the window. Turning it on also answers what is waiting and covered by it.
    pub fn set_approve_all(&mut self, on: bool) {
        self.approve_all = on;
        if !on {
            return;
        }
        let waiting: Vec<u64> = self
            .pending
            .iter()
            .filter(|p| !p.near_block)
            .map(|p| p.id)
            .collect();
        for id in waiting {
            let Some(at) = self.pending.iter().position(|p| p.id == id) else {
                continue;
            };
            let request = self.pending.remove(at);
            match self.record(
                &request.tab,
                &request.host,
                &request.action,
                &request.reason,
                true,
            ) {
                Ok(()) => self.remember(id, "approved"),
                Err(_) => self.remember(id, "denied"),
            }
        }
    }
    pub fn expire(&mut self) {
        let old: Vec<u64> = self
            .pending
            .iter()
            .filter(|p| p.created.elapsed() >= ANSWER_WAIT)
            .map(|p| p.id)
            .collect();
        for id in old {
            self.pending.retain(|p| p.id != id);
            self.remember(id, "expired");
        }
    }
    pub fn status(&mut self, id: u64) -> Option<&'static str> {
        self.expire();
        if self.reviewing.contains_key(&id) || self.pending.iter().any(|p| p.id == id) {
            return Some("waiting");
        }
        self.settled.get(&id).copied()
    }
    /// Removes old action logs, at most once a day.
    pub fn purge_old_logs(&mut self) {
        let now = seconds_now();
        if now.saturating_sub(self.last_purge) < PURGE_EVERY {
            return;
        }
        self.last_purge = now;
        let days = self.policy().map_or(DEFAULT_LOG_DAYS, |p| p.log_days);
        if let Some(directory) = &self.directory {
            ActionLog::new(directory).purge(now, days);
        }
    }
}

/// Whether what is on screen looks like a password prompt, so that what is typed next is not written
/// to the log. This only decides what is recorded, never whether anything runs: a program can print
/// anything, so it must not be able to talk its way past a rule.
pub fn looks_like_secret_prompt(screen: &str) -> bool {
    let Some(last) = screen.lines().rev().find(|line| !line.trim().is_empty()) else {
        return false;
    };
    let last = last.trim().to_lowercase();
    last.len() <= 200
        && last.ends_with(':')
        && ["password", "passphrase", "passcode", "pin"]
            .iter()
            .any(|word| last.contains(word))
}

/// One thing an agent did, for the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionRecord {
    pub tab: String,
    pub host: String,
    /// A line of terminal input, or a file operation with its paths.
    pub action: String,
    pub reason: String,
    pub under_approve_all: bool,
}

/// A file for each day, so that removing the old ones is deleting whole files. It holds what agents
/// typed, which could include a password at a prompt, so only this user can read it.
pub struct ActionLog {
    folder: std::path::PathBuf,
}

const LOG_PREFIX: &str = "agent-actions-";
const LOG_SUFFIX: &str = ".log";

/// The UTC date of a moment in seconds.
pub(crate) fn date_of(seconds: u64) -> (i64, u32, u32) {
    civil_from_days((seconds / 86_400) as i64)
}

pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = (i64::from(month) + 9) % 12;
    let of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

impl ActionLog {
    pub fn new(data_directory: &Path) -> Self {
        Self {
            folder: data_directory.join("agent-actions"),
        }
    }
    pub fn folder(&self) -> &Path {
        &self.folder
    }
    fn create_folder(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.folder)
            .map_err(|error| format!("Cannot create the action log folder: {error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.folder, std::fs::Permissions::from_mode(0o700))
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    /// `now` is seconds since 1970. Failing to record is an error to the caller, so that what runs
    /// under Approve All Future Requests never runs unrecorded.
    pub fn record(&self, now: u64, action: &ActionRecord) -> Result<(), String> {
        use std::io::Write;
        self.create_folder()?;
        let days = (now / 86_400) as i64;
        let (year, month, day) = civil_from_days(days);
        let path = self.folder.join(format!(
            "{LOG_PREFIX}{year:04}-{month:02}-{day:02}{LOG_SUFFIX}"
        ));
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&path)
            .map_err(|error| format!("Cannot write the action log: {error}"))?;
        let mut line = serde_json::to_value(action).map_err(|error| error.to_string())?;
        line["time"] = serde_json::json!(now);
        writeln!(file, "{line}").map_err(|error| format!("Cannot write the action log: {error}"))
    }
    /// The newest entries, newest first, at most `limit` of them and from at most the last 31 days.
    /// Lines that do not read as entries are skipped.
    pub fn recent(&self, limit: usize) -> Vec<serde_json::Value> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut days: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(LOG_PREFIX) && n.ends_with(LOG_SUFFIX))
            })
            .collect();
        days.sort();
        let mut found = Vec::new();
        for day in days.iter().rev().take(31) {
            let Ok(text) = std::fs::read_to_string(day) else {
                continue;
            };
            let mut lines: Vec<serde_json::Value> = text
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .filter(|entry| entry.is_object() && entry["time"].is_u64())
                .collect();
            lines.reverse();
            for entry in lines {
                if found.len() >= limit {
                    return found;
                }
                found.push(entry);
            }
        }
        found
    }
    /// Removes days older than the limit, and nothing but this log's own files. Returns how many.
    pub fn purge(&self, now: u64, keep_days: u32) -> usize {
        let today = (now / 86_400) as i64;
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(date) = name
                .to_str()
                .and_then(|n| n.strip_prefix(LOG_PREFIX))
                .and_then(|n| n.strip_suffix(LOG_SUFFIX))
            else {
                continue;
            };
            let parts: Vec<&str> = date.split('-').collect();
            let [Ok(year), Ok(month), Ok(day)] = [
                parts
                    .first()
                    .map_or(Err(()), |p| p.parse::<i64>().map_err(|_| ())),
                parts
                    .get(1)
                    .map_or(Err(()), |p| p.parse::<i64>().map_err(|_| ())),
                parts
                    .get(2)
                    .map_or(Err(()), |p| p.parse::<i64>().map_err(|_| ())),
            ] else {
                continue;
            };
            if parts.len() != 3 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
                continue;
            }
            if today - days_from_civil(year, month as u32, day as u32) > i64::from(keep_days)
                && std::fs::remove_file(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }
}
