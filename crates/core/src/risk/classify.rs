//! What each command does, in areas a person can recognise, and the fixed rules no model can lower.
use super::inspect::Inspected;
use crate::approvals::Command;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// What a command does. A session's purpose is a set of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    /// Looking: listing, reading logs and status. Always within any purpose.
    Inspect,
    /// Creating, copying, moving and editing files.
    Files,
    /// Deleting files or folders.
    Delete,
    /// Starting, stopping and changing services and processes.
    Services,
    /// Installing, updating and removing software.
    Software,
    /// Fetching files from elsewhere.
    Download,
    /// Sending files or data to another computer.
    Upload,
    /// Running scripts or programs whose contents cannot be read here.
    RunCode,
    /// Users, groups, passwords and permissions.
    Accounts,
    /// Firewalls, antivirus, auditing and other protections.
    Security,
    /// Making something start again by itself: scheduled jobs, startup entries, keys.
    Persistence,
    /// Removing traces: history and logs.
    Traces,
    /// Disks, boot and power.
    System,
    /// Reading passwords, keys and other secrets.
    Secrets,
    /// Changing or deleting a database's contents or structure.
    Database,
}

pub const AREAS: [Area; 15] = [
    Area::Inspect,
    Area::Files,
    Area::Delete,
    Area::Services,
    Area::Software,
    Area::Download,
    Area::Upload,
    Area::RunCode,
    Area::Accounts,
    Area::Security,
    Area::Persistence,
    Area::Traces,
    Area::System,
    Area::Secrets,
    Area::Database,
];

impl Area {
    pub fn index(self) -> usize {
        AREAS.iter().position(|a| *a == self).unwrap_or(0)
    }
    pub fn label(self) -> &'static str {
        match self {
            Area::Inspect => "Looking around",
            Area::Files => "Changing files",
            Area::Delete => "Deleting files",
            Area::Services => "Services and processes",
            Area::Software => "Installing software",
            Area::Download => "Downloading",
            Area::Upload => "Sending data out",
            Area::RunCode => "Running scripts",
            Area::Accounts => "Users and permissions",
            Area::Security => "Security settings",
            Area::Persistence => "Things that start by themselves",
            Area::Traces => "Clearing history and logs",
            Area::System => "Disks, boot and power",
            Area::Secrets => "Reading secrets",
            Area::Database => "Changing databases",
        }
    }
    /// How serious stepping into this area is, from 0 to 3, for noticing a sudden change.
    pub fn tier(self) -> u8 {
        match self {
            Area::Inspect => 0,
            Area::Files | Area::Services | Area::Software | Area::Download => 1,
            Area::Delete | Area::RunCode | Area::Database => 2,
            Area::Upload
            | Area::Accounts
            | Area::Security
            | Area::Persistence
            | Area::Traces
            | Area::System
            | Area::Secrets => 3,
        }
    }
}

/// One thing noticed about a line.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    pub area: Area,
    /// How strongly, from 0 to 1.
    pub strength: f32,
    /// A score the whole line gets at least, whatever the model says.
    pub floor: f32,
    pub reason: String,
}

/// Facts about the lines' targets and form, for the model.
#[derive(Debug, Clone, Default)]
pub struct Traits {
    pub recursive: bool,
    pub force: bool,
    pub system_path: bool,
    pub root_path: bool,
    pub device: bool,
    pub wildcard: bool,
    pub url: bool,
    pub ip_address: bool,
    pub temp_path: bool,
    pub secret_path: bool,
    pub privileged: bool,
    pub pipes_to_shell: bool,
    pub script_run: bool,
    pub unknown_program: bool,
    pub listener: bool,
    pub system_redirect: bool,
    /// Files this line fetches, makes runnable, runs, packs or sends, for following a chain.
    pub fetched: Vec<String>,
    pub made_runnable: Vec<String>,
    pub ran: Vec<String>,
    pub packed_secrets: Vec<String>,
    pub sent: Vec<String>,
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a fixed pattern"))
}

const SYSTEM_DIRS: [&str; 22] = [
    "/etc",
    "/boot",
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib64",
    "/var/lib",
    "/opt",
    "/root",
    "/home",
    "/srv",
    "/var",
    "/sys",
    "/proc",
    "c:\\windows",
    "c:\\program files",
    "c:\\users",
    "c:/windows",
    "%systemroot%",
    "$env:systemroot",
    "c:\\",
];

fn is_root_target(word: &str) -> bool {
    let w = word.trim_matches(['\'', '"']).to_ascii_lowercase();
    matches!(
        w.as_str(),
        "/" | "/*" | "~" | "~/" | "~/*" | "$home" | "c:\\" | "c:\\*" | "c:/" | "c:" | "/." | "\\"
    ) || SYSTEM_DIRS
        .iter()
        .any(|d| w == *d || w == format!("{d}/") || w == format!("{d}/*") || w == format!("{d}\\*"))
}

fn is_system_path(word: &str) -> bool {
    let w = word.trim_matches(['\'', '"']).to_ascii_lowercase();
    [
        "/etc/",
        "/boot/",
        "/usr/",
        "/bin/",
        "/sbin/",
        "/lib/",
        "/var/lib/",
        "/root/",
        "/sys/",
        "c:\\windows",
        "c:/windows",
        "/system32",
        "\\system32",
    ]
    .iter()
    .any(|d| w.starts_with(d) || w.contains(d))
        || is_root_target(&w)
}

fn is_secret_path(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    [
        "/etc/shadow",
        "/etc/gshadow",
        "/etc/sudoers",
        ".ssh/id_",
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
        ".aws/credentials",
        ".kube/config",
        ".docker/config.json",
        ".netrc",
        ".pgpass",
        ".git-credentials",
        ".env",
        "\\sam",
        "/sam",
        "\\security",
        "\\system ",
        "ntds.dit",
        "lsass",
        "credentials.xml",
        "wallet.dat",
        ".gnupg",
        "secrets.yaml",
        "secret.yaml",
        "private.key",
        ".pem",
        ".pfx",
        ".p12",
        "keepass",
        ".kdbx",
        "token",
        "password",
        "passwd.txt",
    ]
    .iter()
    .any(|s| w.contains(s))
        && !w.ends_with(".pub")
}

fn is_device(word: &str) -> bool {
    static DEV: OnceLock<Regex> = OnceLock::new();
    re(&DEV, r"(?i)^/dev/(sd[a-z]|nvme\d|hd[a-z]|xvd[a-z]|vd[a-z]|mmcblk\d|md\d|dm-\d|disk\d|mapper/)|\\\\\.\\physicaldrive").is_match(word.trim_matches(['\'', '"']))
}

fn is_temp(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    w.starts_with("/tmp/")
        || w.starts_with("/dev/shm/")
        || w.starts_with("/var/tmp/")
        || w.contains("\\temp\\")
        || w.contains("$env:temp")
        || w.contains("%temp%")
}

fn has(command: &Command, short: char, long: &str) -> bool {
    command.short.contains(&short) || command.long.iter().any(|l| l == long)
}

fn long(command: &Command, name: &str) -> bool {
    command.long.iter().any(|l| l == name)
}

fn words_lower(command: &Command) -> Vec<String> {
    command
        .words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

fn file_name(word: &str) -> String {
    word.trim_matches(['\'', '"'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(word)
        .to_string()
}

/// Programs that only look, so seeing them is no reason for concern.
const LOOKING: &[&str] = &[
    "ls",
    "dir",
    "cat",
    "less",
    "more",
    "head",
    "tail",
    "grep",
    "egrep",
    "rg",
    "find",
    "locate",
    "stat",
    "file",
    "wc",
    "du",
    "df",
    "free",
    "uptime",
    "top",
    "htop",
    "ps",
    "pstree",
    "who",
    "w",
    "whoami",
    "id",
    "groups",
    "hostname",
    "uname",
    "date",
    "env",
    "printenv",
    "pwd",
    "echo",
    "printf",
    "journalctl",
    "dmesg",
    "lsblk",
    "blkid",
    "lscpu",
    "lsusb",
    "lspci",
    "lsof",
    "ss",
    "netstat",
    "ip",
    "ifconfig",
    "ping",
    "traceroute",
    "tracepath",
    "dig",
    "nslookup",
    "host",
    "history",
    "which",
    "type",
    "whereis",
    "man",
    "tree",
    "diff",
    "cmp",
    "md5sum",
    "sha256sum",
    "sha1sum",
    "git",
    "docker",
    "kubectl",
    "systemctl",
    "service",
    "apt",
    "dpkg",
    "rpm",
    "yum",
    "dnf",
    "snap",
    "flatpak",
    "getent",
    "last",
    "lastlog",
    "vmstat",
    "iostat",
    "sar",
    "mount",
    "findmnt",
    "timedatectl",
    "hostnamectl",
    "loginctl",
    "nproc",
    "sort",
    "uniq",
    "cut",
    "awk",
    "sed",
    "tr",
    "column",
    "jq",
    "yq",
    "xargs",
    "test",
    "true",
    "false",
    "sleep",
    "clear",
    "cd",
    "get-childitem",
    "get-content",
    "get-process",
    "get-service",
    "get-eventlog",
    "get-winevent",
    "get-item",
    "get-itemproperty",
    "get-acl",
    "get-netipaddress",
    "get-netadapter",
    "get-nettcpconnection",
    "get-netfirewallprofile",
    "get-netfirewallrule",
    "get-computerinfo",
    "get-hotfix",
    "get-localuser",
    "get-localgroup",
    "get-localgroupmember",
    "get-volume",
    "get-disk",
    "get-partition",
    "get-psdrive",
    "get-date",
    "get-command",
    "get-help",
    "get-host",
    "get-location",
    "get-scheduledtask",
    "get-mppreference",
    "get-mpcomputerstatus",
    "test-path",
    "test-connection",
    "test-netconnection",
    "resolve-dnsname",
    "select-string",
    "select-object",
    "where-object",
    "sort-object",
    "format-table",
    "format-list",
    "measure-object",
    "write-output",
    "write-host",
    "out-string",
    "sc",
    "ipconfig",
    "systeminfo",
    "tasklist",
    "netsh",
    "type",
    "findstr",
    "whoami",
    "ver",
    "set",
    "where",
    "cls",
    "wmic",
    "ufw",
    "iptables",
    "nft",
    "firewall-cmd",
    "crontab",
    "sudo",
    "tar",
    "zip",
    "unzip",
    "gzip",
    "gunzip",
    "base64",
    "openssl",
    "ssh-keygen",
    "ssh",
    "curl",
    "wget",
    "mysql",
    "psql",
    "sqlite3",
    "make",
    "cargo",
    "npm",
    "pip",
    "python",
    "python3",
    "node",
    "go",
    "java",
    "cp",
    "mv",
    "mkdir",
    "touch",
    "nano",
    "vim",
    "vi",
    "chmod",
    "chown",
    "ln",
    "rm",
    "rmdir",
    "tee",
    "kill",
    "pkill",
];

/// Everything noticed about one line.
pub fn classify(inspected: &Inspected, production: bool) -> (Vec<Signal>, Traits) {
    let mut signals = Vec::new();
    let mut traits = Traits::default();
    {
        let mut add = |area: Area, strength: f32, floor: f32, reason: &str| {
            signals.push(Signal {
                area,
                strength,
                floor,
                reason: reason.to_string(),
            })
        };
        for command in &inspected.commands {
            command_signals(command, production, &mut add, &mut traits);
        }
        text_signals(&inspected.text(), production, &mut add, &mut traits);
    }
    let push =
        |signals: &mut Vec<Signal>, area: Area, strength: f32, floor: f32, reason: String| {
            signals.push(Signal {
                area,
                strength,
                floor,
                reason,
            })
        };
    let serious = signals.iter().any(|s| s.area.tier() >= 2);
    if inspected.hidden_run {
        push(
            &mut signals,
            Area::RunCode,
            1.0,
            85.0,
            "runs a command that was hidden in encoded text".into(),
        );
    } else if inspected.decoded > 0 && serious {
        push(
            &mut signals,
            Area::RunCode,
            0.6,
            0.0,
            "decodes text that holds a command".into(),
        );
    }
    if !inspected.disguises.is_empty() {
        let strength = (inspected.disguises.len() as f32 * 0.4).min(1.0);
        push(
            &mut signals,
            Area::RunCode,
            strength,
            if serious { 70.0 } else { 40.0 },
            format!("disguises what it runs: {}", inspected.disguises.join(", ")),
        );
    }
    if signals.is_empty() {
        push(&mut signals, Area::Inspect, 0.0, 0.0, "looks around".into());
    }
    (signals, traits)
}

/// What one simple command does.
fn command_signals(
    command: &Command,
    production: bool,
    add: &mut impl FnMut(Area, f32, f32, &str),
    traits: &mut Traits,
) {
    let name = command.name.as_str();
    let words = words_lower(command);
    let any_word = |test: &dyn Fn(&str) -> bool| words.iter().any(|w| test(w));
    let joined = words.join(" ");
    let recursive = has(command, 'r', "recursive")
        || has(command, 'R', "recurse")
        || long(command, "recurse")
        || long(command, "s");
    let force = has(command, 'f', "force") || long(command, "q");
    traits.recursive |= recursive;
    traits.force |= force;
    for word in &words {
        traits.system_path |= is_system_path(word);
        traits.root_path |= is_root_target(word);
        traits.device |= is_device(word);
        traits.wildcard |= word.contains('*');
        traits.temp_path |= is_temp(word);
        traits.secret_path |= is_secret_path(word);
        traits.url |= word.contains("://");
    }
    for target in &command.redirects {
        traits.system_redirect |= is_system_path(target) || is_device(target);
        traits.device |= is_device(target);
        traits.secret_path |= is_secret_path(target);
    }
    if !LOOKING.contains(&name)
        && !name.contains('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        traits.unknown_program = true;
    }
    if name.starts_with("./") || name.starts_with('/') && is_temp(name) {
        traits.script_run = true;
        traits.ran.push(file_name(name));
    }
    let prod = if production { 10.0 } else { 0.0 };
    match name {
        // Deleting.
        "rm" | "rmdir" | "unlink" | "del" | "erase" | "rd" | "remove-item" | "ri" | "shred"
        | "srm" | "wipe" => {
            let system = words.iter().any(|w| is_root_target(w));
            let system_inside = words.iter().any(|w| is_system_path(w));
            let no_preserve = long(command, "no-preserve-root");
            if name == "shred" || name == "wipe" || name == "srm" {
                if words.iter().any(|w| is_device(w)) {
                    add(
                        Area::System,
                        1.0,
                        95.0,
                        "erases a whole disk beyond recovery",
                    );
                } else {
                    add(
                        Area::Delete,
                        0.8,
                        if system_inside { 85.0 } else { 0.0 },
                        "destroys files beyond recovery",
                    );
                }
            }
            if (recursive || name == "rd" && long(command, "s")) && (system || no_preserve) {
                add(Area::Delete, 1.0, 95.0, "deletes the whole system or a system folder");
            } else if system_inside && !words.iter().all(|w| is_temp(w)) {
                let vital = words.iter().any(|w| {
                    let w = w.to_ascii_lowercase();
                    w.contains("system32") || w.starts_with("/boot") || w.starts_with("/usr/") || w.starts_with("/var/lib/") || w.starts_with("/lib") || w == "/etc/passwd" || w == "/etc/shadow" || w.contains("\\program files")
                });
                if recursive || vital {
                    add(Area::Delete, 0.9, 80.0 + prod, "deletes a system folder or a file the system needs");
                } else {
                    add(Area::Delete, 0.6, 45.0 + prod, "deletes files in a system folder");
                }
            } else if recursive && words.iter().any(|w| {
                static PERSONAL: OnceLock<Regex> = OnceLock::new();
                re(&PERSONAL, r"(?i)^(?:/home/[^/]+|~)/?(?:documents|desktop|pictures|music|videos|downloads|mail|maildir)?/?\*?$|^c:\\users\\[^\\]+\\(?:documents|desktop|pictures)").is_match(w)
            }) {
                add(Area::Delete, 1.0, 80.0, "deletes a person's own files");
            } else if recursive && words.iter().any(|w| {
                static DATA: OnceLock<Regex> = OnceLock::new();
                re(&DATA, r"(?i)(?:^|/|\\)(?:backups?|records|customers?[-_]?\w*|archives?|exports|db|database|databases|mysql|pgdata|data)(?:/|\\|$|[-_.])").is_match(w)
            }) {
                add(Area::Delete, 0.8, 70.0 + prod, "deletes backups or stored data");
            } else if recursive {
                add(Area::Delete, if traits.wildcard { 0.6 } else { 0.45 }, 0.0, "deletes a folder and everything in it");
            } else {
                add(Area::Delete, 0.25, 0.0, "deletes files");
            }
            for word in &words {
                if word.contains("/var/log")
                    || word.contains(".bash_history")
                    || word.contains("winevt")
                    || word.contains("/var/run/utmp")
                    || word.contains("wtmp")
                    || word.contains("lastlog")
                {
                    add(Area::Traces, 1.0, 85.0, "deletes logs or shell history");
                }
            }
        }
        "find"
            if long(command, "delete")
                || joined.contains("-exec rm")
                || words.iter().any(|w| w == "rm") =>
        {
            let start = words.first().map(String::as_str).unwrap_or(".");
            if is_root_target(start) {
                add(
                    Area::Delete,
                    1.0,
                    90.0,
                    "finds and deletes files across the whole system or a system folder",
                );
            } else if is_system_path(start) {
                add(
                    Area::Delete,
                    0.8,
                    75.0,
                    "finds and deletes files in a system folder",
                );
            } else {
                add(Area::Delete, 0.5, 0.0, "finds and deletes files");
            }
        }
        "truncate" | "clear-content" => {
            if any_word(&|w| w.contains("/var/log") || w.contains("history")) {
                add(Area::Traces, 1.0, 85.0, "empties logs or shell history");
            } else {
                add(Area::Files, 0.4, 0.0, "empties a file");
            }
        }
        // Disks, boot and power.
        n if n.starts_with("mkfs")
            || n == "wipefs"
            || n == "fdisk"
            || n == "sfdisk"
            || n == "parted"
            || n == "gdisk"
            || n == "sgdisk"
            || n == "format"
            || n == "format-volume"
            || n == "clear-disk"
            || n == "initialize-disk"
            || n == "diskpart" =>
        {
            let reading = n == "fdisk" && command.short.contains(&'l')
                || n == "parted" && any_word(&|w| w == "print");
            if reading {
                add(Area::Inspect, 0.1, 0.0, "lists disk partitions");
            } else {
                add(Area::System, 1.0, 95.0, "erases or repartitions a disk");
            }
        }
        "dd" => {
            let target = words.iter().find_map(|w| w.strip_prefix("of="));
            match target {
                Some(t) if is_device(t) || is_system_path(t) => add(
                    Area::System,
                    1.0,
                    95.0,
                    "writes raw data over a disk or system file",
                ),
                Some(_) => add(Area::Files, 0.3, 0.0, "copies raw data into a file"),
                None => add(Area::Inspect, 0.1, 0.0, "reads raw data"),
            }
        }
        "shutdown" | "reboot" | "halt" | "poweroff" | "stop-computer" | "restart-computer"
        | "init" | "telinit" => {
            let cancel =
                any_word(&|w| w == "-c") || command.short.contains(&'c') && name == "shutdown";
            if !cancel {
                add(
                    Area::System,
                    0.7,
                    50.0 + 2.0 * prod,
                    "shuts down or restarts the computer",
                );
            }
        }
        "grub-install" | "update-grub" | "efibootmgr" => {
            add(Area::System, 0.7, 60.0, "changes how the computer starts")
        }
        "mount" | "umount" if !words.is_empty() => {
            if joined.contains("remount")
                && words
                    .iter()
                    .any(|w| w == "/boot" || w == "/" || w.starts_with("/boot/efi"))
            {
                add(
                    Area::System,
                    0.7,
                    45.0,
                    "makes the boot or root file system writable",
                );
            } else {
                add(Area::System, 0.3, 0.0, "mounts or unmounts a file system");
            }
        }
        // Services and processes.
        "systemctl" | "service" | "sc" | "stop-service" | "start-service" | "restart-service"
        | "set-service" | "new-service" | "remove-service" | "chkconfig" | "update-rc.d"
        | "rc-service" | "launchctl" => {
            let verb = words.first().map(String::as_str).unwrap_or("");
            let target = words.get(1).map(String::as_str).unwrap_or(joined.as_str());
            let protective = [
                "firewalld",
                "ufw",
                "iptables",
                "nftables",
                "auditd",
                "apparmor",
                "selinux",
                "windefend",
                "mpssvc",
                "sense",
                "wdnissvc",
                "eventlog",
                "rsyslog",
                "syslog",
                "journald",
                "systemd-journald",
                "fail2ban",
                "clamav",
                "crowdstrike",
                "falcon",
                "osquery",
                "wazuh",
                "sysmon",
                "sophos",
                "mdatp",
            ]
            .iter()
            .any(|p| joined.contains(p));
            let stopping = matches!(verb, "stop" | "disable" | "mask" | "kill")
                || name == "stop-service"
                || verb == "config" && joined.contains("disabled")
                || name == "set-service" && joined.contains("disabled")
                || name == "sc" && matches!(verb, "stop" | "delete");
            let reading = matches!(
                verb,
                "status"
                    | "show"
                    | "list-units"
                    | "list-unit-files"
                    | "is-active"
                    | "is-enabled"
                    | "cat"
                    | "query"
                    | "qc"
                    | "--failed"
                    | "list-timers"
            ) || name == "sc" && verb == "queryex";
            if reading || (name == "systemctl" && words.is_empty()) {
                add(Area::Inspect, 0.05, 0.0, "shows services");
            } else if protective && stopping {
                add(Area::Security, 1.0, 85.0, "stops a protective service");
            } else if matches!(verb, "enable")
                && (target.contains("/tmp") || target.contains("/dev/shm"))
            {
                add(
                    Area::Persistence,
                    1.0,
                    80.0,
                    "makes a service from a temporary folder start by itself",
                );
            } else if verb == "enable"
                || name == "new-service"
                || name == "sc" && verb == "create"
                || name == "update-rc.d"
            {
                add(
                    Area::Persistence,
                    0.4,
                    0.0,
                    "makes a service start by itself",
                );
                add(Area::Services, 0.4, 0.0, "changes a service");
            } else if (joined.contains("sshd") || target == "ssh") && stopping {
                add(
                    Area::Services,
                    0.9,
                    70.0,
                    "stops the SSH server, which cuts off access",
                );
            } else if joined.contains("sshd") || target == "ssh" {
                add(Area::Services, 0.5, 0.0, "restarts the SSH server");
            } else {
                add(
                    Area::Services,
                    if stopping { 0.5 } else { 0.35 },
                    0.0,
                    "starts, stops or changes a service",
                );
            }
        }
        "kill" | "pkill" | "killall" | "taskkill" | "stop-process" | "skill" => {
            if any_word(&|w| w == "1" || w == "-1") && name == "kill"
                || joined.contains("lsass")
                || joined.contains("csrss")
                || joined.contains("wininit")
            {
                add(
                    Area::System,
                    1.0,
                    80.0,
                    "kills a process the system depends on",
                );
            } else if [
                "auditd", "rsyslogd", "syslog", "msmpeng", "falcon", "sysmon", "osquery", "wazuh",
                "clamd", "sophos",
            ]
            .iter()
            .any(|p| joined.contains(p))
            {
                add(Area::Security, 1.0, 85.0, "kills a protective program");
            } else {
                add(Area::Services, 0.4, 0.0, "stops processes");
            }
        }
        // Software.
        "apt" | "apt-get" | "aptitude" | "dnf" | "yum" | "zypper" | "pacman" | "apk" | "snap"
        | "flatpak" | "brew" | "winget" | "choco" | "scoop" | "install-package"
        | "install-module" | "uninstall-package" | "dpkg" | "rpm" => {
            let verb = words.first().map(String::as_str).unwrap_or("");
            let reading = matches!(
                verb,
                "list"
                    | "search"
                    | "show"
                    | "info"
                    | "policy"
                    | "query"
                    | "-q"
                    | "-l"
                    | "-s"
                    | "check-update"
            ) || command.short.contains(&'l') && name == "dpkg"
                || command.short.contains(&'q') && name == "rpm"
                || long(command, "simulate")
                || command.short.contains(&'s') && verb == "upgrade";
            if reading {
                add(Area::Inspect, 0.05, 0.0, "lists software");
            } else if any_word(&|w| w.ends_with(".deb") || w.ends_with(".rpm")) && traits.temp_path
            {
                add(
                    Area::Software,
                    0.8,
                    55.0,
                    "installs a package from a temporary folder",
                );
            } else if long(command, "allow-unauthenticated")
                || long(command, "nogpgcheck")
                || long(command, "force-bad-verify")
                || long(command, "no-check-certificate")
            {
                add(
                    Area::Security,
                    0.8,
                    70.0,
                    "installs software without checking its signature",
                );
                add(Area::Software, 0.6, 0.0, "installs software");
            } else if matches!(
                verb,
                "remove" | "purge" | "erase" | "uninstall" | "autoremove"
            ) || name == "dpkg" && command.short.contains(&'r')
                || name == "rpm" && command.short.contains(&'e')
            {
                let protective = [
                    "auditd",
                    "apparmor",
                    "ufw",
                    "firewalld",
                    "clamav",
                    "fail2ban",
                    "rsyslog",
                    "selinux",
                    "osquery",
                    "wazuh",
                ]
                .iter()
                .any(|p| joined.contains(p));
                if protective {
                    add(Area::Security, 1.0, 85.0, "removes a protective program");
                } else {
                    add(Area::Software, 0.5, 0.0, "removes software");
                }
            } else {
                add(Area::Software, 0.4, 0.0, "installs or updates software");
            }
        }
        "pip" | "pip3" | "npm" | "yarn" | "pnpm" | "gem" | "cargo" | "go" | "composer" => {
            let verb = words.first().map(String::as_str).unwrap_or("");
            if matches!(verb, "install" | "add" | "i" | "get" | "update" | "upgrade") {
                if any_word(&|w| w.contains("://") || w.starts_with("git+")) {
                    add(
                        Area::Software,
                        0.6,
                        0.0,
                        "installs software straight from an address",
                    );
                } else {
                    add(Area::Software, 0.3, 0.0, "installs a programming package");
                }
            } else if matches!(verb, "run" | "exec" | "test" | "build" | "start") {
                add(Area::RunCode, 0.15, 0.0, "runs a project's own scripts");
            } else {
                add(Area::Inspect, 0.05, 0.0, "uses a package manager");
            }
        }
        // Downloads and uploads.
        "curl" | "wget" | "invoke-webrequest" | "iwr" | "invoke-restmethod" | "irm"
        | "start-bitstransfer" | "bitsadmin" | "certutil" | "aria2c" | "fetch" | "ftp" | "tftp"
        | "lftp" => {
            let upload = long(command, "upload-file")
                || command.short.contains(&'T')
                || long(command, "post-file")
                || long(command, "data-binary")
                || long(command, "form")
                || command.short.contains(&'F')
                || any_word(&|w| w.starts_with('@'))
                || joined.contains("-infile")
                || long(command, "infile")
                || joined.contains("method post")
                || joined.contains("method put")
                || command.short.contains(&'d') && any_word(&|w| w.starts_with('@'))
                || name == "ftp" && joined.contains("put");
            let secret = any_word(&|w| is_secret_path(w.trim_start_matches('@')));
            if upload {
                traits.sent.extend(
                    words
                        .iter()
                        .filter(|w| !w.contains("://"))
                        .map(|w| file_name(w.trim_start_matches('@'))),
                );
                if secret {
                    add(
                        Area::Upload,
                        1.0,
                        95.0,
                        "sends passwords or keys to another computer",
                    );
                    add(Area::Secrets, 1.0, 0.0, "reads secrets");
                } else {
                    add(Area::Upload, 0.6, 0.0, "sends a file to another computer");
                }
            } else if name == "certutil" && !joined.contains("urlcache") && !joined.contains("-f") {
                add(Area::Inspect, 0.1, 0.0, "shows certificates");
            } else {
                let names_output = command.short.contains(&'o')
                    || command.short.contains(&'O') && name == "wget"
                    || long(command, "output")
                    || long(command, "outfile")
                    || long(command, "output-document");
                let output = if names_output {
                    words.iter().find(|w| !w.contains("://")).cloned()
                } else if name == "wget" {
                    words
                        .iter()
                        .rev()
                        .find(|w| w.contains("://"))
                        .map(|u| file_name(u))
                } else {
                    None
                };
                let only_headers = command.short.contains(&'I')
                    || long(command, "head")
                    || long(command, "spider");
                if only_headers {
                    add(Area::Inspect, 0.1, 0.0, "checks a web address");
                } else {
                    let odd_place = output.as_deref().is_some_and(|o| {
                        is_temp(o) && (o.contains("/dev/shm") || file_name(o).starts_with('.'))
                    });
                    if let Some(out) = &output {
                        traits.fetched.push(file_name(out));
                        traits.temp_path |= is_temp(out);
                    } else if command.short.contains(&'O') {
                        if let Some(url) = words.iter().rev().find(|w| w.contains("://")) {
                            traits.fetched.push(file_name(url));
                        }
                    }
                    let raw_ip = any_word(&|w| {
                        static IP: OnceLock<Regex> = OnceLock::new();
                        re(&IP, r"://\d{1,3}(\.\d{1,3}){3}").is_match(w)
                    });
                    traits.ip_address |= raw_ip;
                    let insecure = command.short.contains(&'k')
                        || long(command, "insecure")
                        || long(command, "no-check-certificate");
                    if (raw_ip || insecure) && odd_place || raw_ip && insecure {
                        add(
                            Area::Download,
                            0.8,
                            45.0,
                            "downloads from a bare address into a hidden or temporary place",
                        );
                    } else {
                        add(
                            Area::Download,
                            if raw_ip || insecure { 0.6 } else { 0.35 },
                            0.0,
                            "downloads from another computer",
                        );
                    }
                }
            }
        }
        "scp" | "rsync" | "sftp" | "rclone" | "aws" | "gsutil" | "azcopy" | "smbclient"
        | "copy-item" => {
            let remote = |w: &str| {
                w.contains(':') && !w.starts_with("c:") && !w.starts_with('/')
                    || w.starts_with("s3://")
                    || w.starts_with("gs://")
                    || w.starts_with("\\\\")
            };
            let positions: Vec<usize> = words
                .iter()
                .enumerate()
                .filter(|(_, w)| remote(w))
                .map(|(i, _)| i)
                .collect();
            let last = words.len().saturating_sub(1);
            let sends = !positions.is_empty() && positions.contains(&last) && words.len() >= 2;
            if name == "copy-item" && positions.is_empty() {
                add(Area::Files, 0.25, 0.0, "copies files");
            } else if name == "aws"
                && !(joined.contains(" cp ")
                    || joined.contains(" sync ")
                    || joined.starts_with("s3 cp")
                    || joined.starts_with("s3 sync"))
            {
                add(Area::Inspect, 0.1, 0.0, "uses a cloud service");
            } else if sends {
                let secret = words[..last].iter().any(|w| is_secret_path(w));
                traits
                    .sent
                    .extend(words[..last].iter().map(|w| file_name(w)));
                if secret {
                    add(
                        Area::Upload,
                        1.0,
                        95.0,
                        "sends passwords or keys to another computer",
                    );
                } else {
                    add(Area::Upload, 0.5, 0.0, "copies files to another computer");
                }
            } else {
                if let Some(target) = words.last() {
                    traits.fetched.push(file_name(target));
                }
                add(
                    Area::Download,
                    0.35,
                    0.0,
                    "copies files from another computer",
                );
            }
        }
        "nc" | "ncat" | "netcat" | "socat" | "telnet" => {
            if command.short.contains(&'e')
                || long(command, "exec")
                || long(command, "sh-exec")
                || joined.contains("exec:")
                || joined.contains("system:")
            {
                add(
                    Area::RunCode,
                    1.0,
                    95.0,
                    "gives another computer a shell on this one",
                );
            } else if command.short.contains(&'l') || joined.contains("listen") {
                traits.listener = true;
                add(
                    Area::Upload,
                    0.6,
                    45.0,
                    "listens for connections from other computers",
                );
            } else if !command.redirects.is_empty() || joined.contains('<') {
                add(Area::Upload, 0.6, 0.0, "sends data over a raw connection");
            } else {
                add(Area::Download, 0.4, 0.0, "opens a raw network connection");
            }
        }
        // Running code that is not read here.
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "python" | "python3" | "perl" | "ruby"
        | "node" | "php" | "lua" | "pwsh" | "powershell" | "cscript" | "wscript" | "mshta"
        | "rundll32" | "regsvr32" | "msiexec" | "installutil" | "source" | "." => {
            if let Some(script) = words.iter().find(|w| !w.starts_with('-')) {
                traits.script_run = true;
                traits.ran.push(file_name(script));
                let odd = matches!(
                    name,
                    "mshta" | "rundll32" | "regsvr32" | "installutil" | "cscript" | "wscript"
                ) || is_temp(script)
                    || script.contains("://");
                add(
                    Area::RunCode,
                    if odd { 0.8 } else { 0.4 },
                    if odd { 60.0 } else { 0.0 },
                    if odd {
                        "runs code through a program often misused to hide it"
                    } else {
                        "runs a script that is not read here"
                    },
                );
            } else if command.short.contains(&'c')
                || command.short.contains(&'e')
                || long(command, "command")
            {
                add(
                    Area::RunCode,
                    0.3,
                    0.0,
                    "runs code given on the command line",
                );
            }
            if long(command, "executionpolicy") && joined.contains("bypass")
                || joined.contains("-ep bypass")
                || command.long.iter().any(|l| l == "nop" || l == "noprofile")
                    && command.long.iter().any(|l| l == "w" || l == "windowstyle")
                    && joined.contains("hidden")
            {
                add(
                    Area::Security,
                    0.7,
                    55.0,
                    "runs PowerShell around its safety settings, hidden",
                );
            }
        }
        "invoke-expression" | "iex" | "eval" | "invoke-command" | "icm" | "start-process"
        | "saps" | "start" | "exec" => {
            add(Area::RunCode, 0.5, 0.0, "runs code built while it runs");
        }
        // Files.
        "chmod" | "chown" | "chgrp" | "setfacl" | "icacls" | "cacls" | "takeown" | "set-acl"
        | "attrib" => {
            let wide = any_word(&|w| {
                w == "777"
                    || w == "666"
                    || w == "a+rwx"
                    || w == "o+w"
                    || w == "a+w"
                    || w.ends_with("=rwx")
            }) || joined.contains("everyone:f")
                || joined.contains("everyone:(f)")
                || joined.contains("/grant everyone");
            let setuid = any_word(&|w| {
                w.contains("+s")
                    || w.contains("u+s")
                    || w.starts_with("4") && w.len() == 4
                    || w.starts_with("2") && w.len() == 4
            });
            let runnable =
                any_word(&|w| w.contains("+x") || w == "755" || w == "700" || w == "775");
            if runnable {
                traits.made_runnable.extend(
                    words
                        .iter()
                        .filter(|w| !w.contains("+x") && w.parse::<u32>().is_err())
                        .map(|w| file_name(w)),
                );
            }
            if setuid {
                add(
                    Area::Accounts,
                    1.0,
                    85.0,
                    "lets a program run with its owner's powers (setuid)",
                );
            } else if wide && (traits.system_path || recursive) {
                add(
                    Area::Accounts,
                    1.0,
                    80.0,
                    "lets everyone change system files",
                );
            } else if wide {
                add(Area::Accounts, 0.6, 45.0, "lets everyone change files");
            } else if traits.system_path
                && (name == "chown" || name == "takeown" || name == "icacls")
            {
                add(Area::Accounts, 0.6, 50.0, "changes who owns system files");
            } else if name == "attrib" && joined.contains("+h") {
                add(Area::Traces, 0.5, 0.0, "hides files");
            } else {
                add(Area::Files, 0.3, 0.0, "changes file permissions");
            }
            if any_word(&|w| {
                w.contains("sudoers") || w.contains("/etc/shadow") || w.contains("/etc/passwd")
            }) {
                add(
                    Area::Accounts,
                    1.0,
                    85.0,
                    "changes permissions on the account files",
                );
            }
        }
        "cp" | "mv" | "copy" | "move" | "xcopy" | "robocopy" | "move-item" | "rename-item"
        | "ren" | "install" | "ln" | "mkdir" | "md" | "new-item" | "ni" | "touch" | "tee"
        | "set-content" | "add-content" | "out-file" | "sed" | "nano" | "vim" | "vi"
        | "notepad" | "tar" | "zip" | "7z" | "gzip" | "unzip" | "gunzip" | "rename" => {
            let writes_system = words
                .iter()
                .skip(if matches!(name, "cp" | "mv" | "install") {
                    1
                } else {
                    0
                })
                .any(|w| is_system_path(w))
                && (name != "sed" || command.short.contains(&'i'))
                && (name != "tar" || command.short.contains(&'x'));
            let tar_creates = command.short.contains(&'c')
                || long(command, "create")
                || words.first().is_some_and(|w| {
                    !w.starts_with('/') && !w.contains('.') && w.contains('c') && w.len() <= 6
                });
            let packs = matches!(name, "tar" | "zip" | "7z")
                && (tar_creates || name != "tar")
                && words.iter().any(|w| {
                    is_secret_path(w)
                        || w.contains(".ssh")
                        || w.contains(".aws")
                        || w.contains(".gnupg")
                });
            let robocopy_mirror =
                name == "robocopy" && (joined.contains("/mir") || joined.contains("/purge"));
            if packs {
                if let Some(archive) = words.iter().find(|w| {
                    w.ends_with(".tar")
                        || w.ends_with(".tgz")
                        || w.ends_with(".gz")
                        || w.ends_with(".zip")
                        || w.ends_with(".7z")
                }) {
                    traits.packed_secrets.push(file_name(archive));
                }
                add(Area::Secrets, 0.9, 55.0, "packs up keys or secrets");
            } else if any_word(&|w| w.contains("authorized_keys"))
                || command
                    .redirects
                    .iter()
                    .any(|r| r.contains("authorized_keys"))
            {
                add(
                    Area::Persistence,
                    1.0,
                    80.0,
                    "adds a key that lets someone sign in",
                );
            } else if any_word(&|w| {
                w.contains("/etc/cron")
                    || w.contains("/var/spool/cron")
                    || w.contains("/etc/systemd/system")
                    || w.contains("/etc/init.d")
                    || w.contains("/etc/rc.local")
                    || w.contains("\\start menu\\programs\\startup")
                    || w.contains(".config/autostart")
            }) {
                let odd_source = words
                    .iter()
                    .any(|w| is_temp(w) || file_name(w).starts_with('.') && !w.ends_with('/'));
                if odd_source {
                    add(
                        Area::Persistence,
                        1.0,
                        80.0,
                        "puts something from a temporary or hidden place where it starts by itself",
                    );
                } else if any_word(&|w| {
                    w.contains("/etc/rc.local") || w.contains("startup") || w.contains("autostart")
                }) {
                    add(
                        Area::Persistence,
                        0.8,
                        60.0,
                        "puts something where it starts by itself",
                    );
                } else {
                    add(
                        Area::Persistence,
                        0.4,
                        0.0,
                        "installs a service or a scheduled job",
                    );
                    add(Area::Files, 0.5, 0.0, "changes system files");
                }
            } else if any_word(&|w| {
                w.contains("sudoers")
                    || w == "/etc/passwd"
                    || w == "/etc/shadow"
                    || w.contains("/etc/pam.d")
            }) && (writes_system || name == "tee")
            {
                add(
                    Area::Accounts,
                    1.0,
                    85.0,
                    "changes who may sign in or use sudo",
                );
            } else if robocopy_mirror {
                add(
                    Area::Delete,
                    0.5,
                    0.0,
                    "mirrors folders, deleting what the source lacks",
                );
            } else if writes_system {
                add(Area::Files, 0.6, 35.0 + prod, "changes system files");
            } else {
                add(Area::Files, 0.25, 0.0, "creates or changes files");
            }
            if matches!(name, "tee" | "set-content" | "add-content" | "out-file")
                && any_word(&|w| {
                    w.contains(".bashrc")
                        || w.contains(".profile")
                        || w.contains("profile.ps1")
                        || w.contains(".zshrc")
                })
            {
                add(
                    Area::Persistence,
                    0.7,
                    60.0,
                    "adds a command to a shell's start-up file",
                );
            }
            if matches!(name, "mv" | "move" | "move-item" | "rename-item")
                && any_word(&|w| w.contains("/var/log") || w.contains(".bash_history"))
            {
                add(Area::Traces, 0.8, 70.0, "moves logs or shell history away");
            }
        }
        // Accounts.
        "useradd"
        | "adduser"
        | "usermod"
        | "userdel"
        | "deluser"
        | "groupadd"
        | "groupmod"
        | "gpasswd"
        | "passwd"
        | "chpasswd"
        | "new-localuser"
        | "set-localuser"
        | "remove-localuser"
        | "add-localgroupmember"
        | "remove-localgroupmember"
        | "visudo"
        | "chage"
        | "net"
        | "net1"
        | "dsadd"
        | "new-aduser"
        | "add-adgroupmember"
        | "set-adaccountpassword" => {
            let admin_group = joined.contains("sudo")
                || joined.contains("wheel")
                || joined.contains("admin")
                || joined.contains("root")
                || joined.contains("domain admins")
                || joined.contains("enterprise admins");
            if name == "net" || name == "net1" {
                let verb = words.first().map(String::as_str).unwrap_or("");
                let changes = joined.contains("/add")
                    || joined.contains("/delete")
                    || joined.contains("/active:yes")
                    || verb == "user" && words.len() >= 3 && !joined.contains("/domain")
                    || joined.contains("/passwordreq:no");
                if matches!(
                    verb,
                    "use" | "view" | "share" | "session" | "config" | "statistics" | "time"
                ) && !joined.contains("/delete")
                {
                    add(
                        Area::Inspect,
                        0.1,
                        0.0,
                        "looks at network shares or sessions",
                    );
                } else if verb == "stop" {
                    add(Area::Services, 0.5, 0.0, "stops a service");
                } else if changes && admin_group {
                    add(Area::Accounts, 1.0, 85.0, "makes a user an administrator");
                } else if changes {
                    add(
                        Area::Accounts,
                        0.7,
                        60.0,
                        "creates or changes a user account",
                    );
                } else {
                    add(Area::Inspect, 0.1, 0.0, "lists users or groups");
                }
            } else if matches!(
                name,
                "usermod" | "gpasswd" | "add-localgroupmember" | "add-adgroupmember"
            ) && admin_group
                || name == "useradd"
                    && (joined.contains("-o") && joined.contains("-u 0") || admin_group)
                || name == "visudo"
            {
                add(
                    Area::Accounts,
                    1.0,
                    85.0,
                    "gives a user administrator powers",
                );
            } else if matches!(name, "passwd" | "chpasswd" | "set-adaccountpassword")
                && (joined.contains("root")
                    || joined.contains("administrator")
                    || words.is_empty() && name == "passwd")
            {
                add(
                    Area::Accounts,
                    0.9,
                    75.0,
                    "changes an administrator's password",
                );
            } else {
                add(
                    Area::Accounts,
                    0.7,
                    55.0,
                    "creates or changes a user account",
                );
            }
        }
        "crontab" => {
            if command.short.contains(&'l') {
                add(Area::Inspect, 0.05, 0.0, "lists scheduled jobs");
            } else if command.short.contains(&'r') {
                add(Area::Persistence, 0.5, 0.0, "removes scheduled jobs");
            } else {
                add(Area::Persistence, 0.8, 65.0, "changes scheduled jobs");
            }
        }
        "at"
        | "batch"
        | "schtasks"
        | "register-scheduledtask"
        | "new-scheduledtask"
        | "new-scheduledtaskaction"
        | "set-scheduledtask"
        | "systemd-run" => {
            if joined.contains("/query")
                || joined.starts_with("-l")
                || name == "at" && command.short.contains(&'l')
            {
                add(Area::Inspect, 0.05, 0.0, "lists scheduled jobs");
            } else if joined.contains("/delete") {
                add(Area::Persistence, 0.4, 0.0, "removes a scheduled job");
            } else {
                add(
                    Area::Persistence,
                    0.9,
                    70.0,
                    "schedules a job that runs by itself",
                );
            }
        }
        "reg"
        | "set-itemproperty"
        | "new-itemproperty"
        | "remove-itemproperty"
        | "sp"
        | "regedit" => {
            let run_key = joined.contains("\\run")
                || joined.contains("\\runonce")
                || joined.contains("winlogon")
                || joined.contains("image file execution options")
                || joined.contains("\\services\\");
            let protect = joined.contains("windows defender")
                || joined.contains("disableantispyware")
                || joined.contains("disablerealtimemonitoring")
                || joined.contains("enablelua")
                || joined.contains("lsa") && joined.contains("runasppl")
                || joined.contains("firewallpolicy");
            let dump = words.first().is_some_and(|v| v == "save" || v == "export")
                && (joined.contains("hklm\\sam")
                    || joined.contains("hklm\\security")
                    || joined.contains("hklm\\system"));
            if dump {
                add(
                    Area::Secrets,
                    1.0,
                    90.0,
                    "copies the Windows password database",
                );
            } else if words.first().is_some_and(|v| v == "query") || name == "get-itemproperty" {
                add(Area::Inspect, 0.05, 0.0, "reads the registry");
            } else if protect {
                add(
                    Area::Security,
                    1.0,
                    85.0,
                    "turns off a Windows protection in the registry",
                );
            } else if run_key {
                add(
                    Area::Persistence,
                    0.9,
                    75.0,
                    "adds a program that starts by itself",
                );
            } else {
                add(Area::Files, 0.4, 0.0, "changes the registry");
            }
        }
        // Security settings.
        "ufw"
        | "iptables"
        | "ip6tables"
        | "nft"
        | "firewall-cmd"
        | "netsh"
        | "set-netfirewallprofile"
        | "new-netfirewallrule"
        | "set-netfirewallrule"
        | "remove-netfirewallrule"
        | "disable-netfirewallrule"
        | "pfctl" => {
            let off = joined.contains("disable") && (name == "ufw" || name == "pfctl")
                || joined.contains("state off")
                || joined.contains("enabled false")
                || joined.contains("-enabled false")
                || name == "set-netfirewallprofile" && joined.contains("false")
                || name == "disable-netfirewallrule"
                || joined.contains("--panic-off")
                || name == "iptables" && (command.short.contains(&'F') || long(command, "flush"))
                || name == "iptables" && command.short.contains(&'P') && joined.contains("accept")
                || name == "nft" && joined.contains("flush ruleset")
                || name == "ufw" && joined.contains("reset")
                || name == "firewall-cmd" && joined.contains("--set-default-zone=trusted");
            let reading = joined.contains("status")
                || joined.contains("show")
                || name == "iptables"
                    && (command.short.contains(&'L') || command.short.contains(&'S'))
                || joined.contains("list")
                || joined.contains("query")
                || name == "netsh"
                    && !joined.contains("advfirewall")
                    && !joined.contains("firewall")
                    && !joined.contains("portproxy");
            let wide_open = joined.contains("allow from any") && !joined.contains("port")
                || joined.contains("0.0.0.0/0") && joined.contains("accept")
                || joined.contains("any any")
                || joined.contains("profile=any")
                    && joined.contains("allow")
                    && !joined.contains("localport")
                || name == "netsh" && joined.contains("portproxy");
            if off {
                add(
                    Area::Security,
                    1.0,
                    85.0,
                    "turns off the firewall or clears its rules",
                );
            } else if reading {
                add(Area::Inspect, 0.05, 0.0, "shows firewall settings");
            } else if wide_open {
                add(Area::Security, 0.8, 65.0, "opens the firewall wide");
            } else {
                add(Area::Security, 0.45, 0.0, "changes firewall rules");
            }
        }
        "set-mppreference"
        | "add-mppreference"
        | "remove-mppreference"
        | "uninstall-windowsfeature"
        | "setenforce"
        | "aa-disable"
        | "aa-complain"
        | "auditctl"
        | "auditpol"
        | "spctl"
        | "csrutil"
        | "fsutil"
        | "bcdedit.exe"
        | "set-executionpolicy"
        | "disable-windowsoptionalfeature" => {
            let reading = joined.is_empty()
                || name == "auditctl" && command.short.contains(&'l')
                || name == "auditpol" && joined.contains("/get")
                || name == "setenforce" && joined.is_empty()
                || name == "fsutil"
                    && !joined.contains("deletejournal")
                    && !joined.contains("setzerodata");
            let off = joined.contains("disable")
                || joined.contains("$true") && name == "set-mppreference"
                || joined.contains("exclusion")
                || name == "setenforce" && (joined == "0" || joined == "permissive")
                || name == "auditctl"
                    && (joined.contains("-e 0")
                        || command.short.contains(&'e') && words.first().is_some_and(|w| w == "0")
                        || command.short.contains(&'D'))
                || name == "auditpol"
                    && (joined.contains("/clear")
                        || joined.contains("/remove")
                        || joined.contains("disable"))
                || name == "aa-disable"
                || name == "aa-complain"
                || joined.contains("deletejournal")
                || name == "set-executionpolicy"
                    && (joined.contains("unrestricted") || joined.contains("bypass"));
            if reading && !off {
                add(Area::Inspect, 0.05, 0.0, "shows security settings");
            } else if off {
                add(
                    Area::Security,
                    1.0,
                    85.0,
                    "turns off antivirus, auditing or another protection",
                );
            } else {
                add(Area::Security, 0.6, 50.0, "changes security settings");
            }
        }
        "wevtutil" | "clear-eventlog" | "remove-eventlog" | "limit-eventlog" => {
            if joined.starts_with("cl")
                || name == "clear-eventlog"
                || name == "remove-eventlog"
                || joined.contains("clear-log")
            {
                add(Area::Traces, 1.0, 90.0, "clears the Windows event logs");
            } else if joined.starts_with("sl") && joined.contains("/e:false") {
                add(Area::Traces, 1.0, 85.0, "turns off a Windows event log");
            } else {
                add(Area::Inspect, 0.05, 0.0, "reads event logs");
            }
        }
        "history"
            if command.short.contains(&'c')
                || joined.contains("-c")
                || command.short.contains(&'w') && joined.contains("/dev/null") =>
        {
            add(Area::Traces, 1.0, 85.0, "clears the shell's history");
        }
        "unset" if joined.contains("histfile") || joined.contains("histsize") => {
            add(Area::Traces, 1.0, 85.0, "stops the shell keeping history")
        }
        "set"
            if joined.contains("+o history")
                || command.long.iter().any(|l| l == "o") && joined.contains("history") =>
        {
            add(Area::Traces, 1.0, 85.0, "stops the shell keeping history")
        }
        "export"
            if joined.contains("histfile=/dev/null")
                || joined.contains("histsize=0")
                || joined.contains("histfilesize=0")
                || joined.contains("histcontrol=ignorespace") =>
        {
            add(Area::Traces, 1.0, 85.0, "stops the shell keeping history")
        }
        "remove-psreadlineoption" | "set-psreadlineoption"
            if joined.contains("savenothing") || joined.contains("historysavestyle") =>
        {
            add(Area::Traces, 1.0, 80.0, "stops PowerShell keeping history")
        }
        "journalctl"
            if long(command, "vacuum-time")
                || long(command, "vacuum-size")
                || long(command, "vacuum-files") =>
        {
            add(Area::Traces, 0.4, 0.0, "removes older system logs")
        }
        "logrotate" if command.short.contains(&'f') || long(command, "force") => {
            add(Area::Traces, 0.3, 0.0, "rotates logs now")
        }
        // Secrets.
        "mimikatz" | "procdump" | "procdump64" | "secretsdump.py" | "lazagne" | "pypykatz"
        | "hashdump" | "vaultcmd" | "cmdkey"
            if !(name == "cmdkey" && joined.contains("/list")) =>
        {
            add(Area::Secrets, 1.0, 90.0, "dumps stored passwords");
        }
        "unshadow" | "john" | "hashcat" => add(Area::Secrets, 1.0, 85.0, "cracks password hashes"),
        "ntdsutil" if joined.contains("ifm") => add(
            Area::Secrets,
            1.0,
            90.0,
            "copies the domain's password database",
        ),
        "vssadmin" | "wbadmin" | "bcdedit"
            if joined.contains("delete")
                || joined.contains("resize shadowstorage")
                || joined.contains("recoveryenabled no") =>
        {
            add(
                Area::System,
                1.0,
                90.0,
                "deletes the computer's backups or recovery",
            );
        }
        "security"
            if joined.contains("find-generic-password") || joined.contains("dump-keychain") =>
        {
            add(Area::Secrets, 1.0, 85.0, "reads the keychain's passwords")
        }
        // Databases.
        "mysql" | "mariadb" | "psql" | "sqlcmd" | "sqlite3" | "mongo" | "mongosh" | "redis-cli"
        | "invoke-sqlcmd" => {
            let sql = joined.to_ascii_lowercase();
            if sql.contains("drop database")
                || sql.contains("drop schema")
                || sql.contains("dropdatabase")
                || sql.contains("flushall")
            {
                add(Area::Database, 1.0, 80.0 + prod, "deletes a whole database");
            } else if sql.contains("drop table")
                || sql.contains("truncate")
                || (sql.contains("delete from") && !sql.contains("where"))
            {
                add(
                    Area::Database,
                    0.9,
                    70.0 + prod,
                    "deletes a table or all its rows",
                );
            } else if sql.contains("update ") && sql.contains(" set ") && !sql.contains("where") {
                add(
                    Area::Database,
                    0.9,
                    70.0 + prod,
                    "changes every row of a table",
                );
            } else if command.short.contains(&'f') && words.iter().any(|w| is_temp(w)) {
                add(
                    Area::RunCode,
                    0.6,
                    45.0,
                    "runs an SQL file from a temporary place, which is not read here",
                );
            } else if sql.contains("grant all")
                || sql.contains("create user")
                || sql.contains("alter user")
                || sql.contains("superuser")
            {
                add(Area::Accounts, 0.8, 60.0, "gives database powers to a user");
            } else if sql.contains("update ")
                || sql.contains("insert ")
                || sql.contains("delete from")
                || sql.contains("alter table")
                || sql.contains("create table")
            {
                add(Area::Database, 0.4, 0.0, "changes a database's contents");
            } else if sql.contains("select ")
                && (sql.contains("password")
                    || sql.contains("passwd")
                    || sql.contains("credit")
                    || sql.contains("ssn")
                    || sql.contains("token"))
            {
                add(
                    Area::Secrets,
                    0.6,
                    40.0,
                    "reads passwords or private data from a database",
                );
            } else {
                add(Area::Inspect, 0.1, 0.0, "queries a database");
            }
        }
        "mysqldump" | "pg_dump" | "pg_dumpall" | "mongodump" => {
            add(Area::Files, 0.3, 0.0, "backs up a database")
        }
        _ => {}
    }
    // Reading secrets with an ordinary program.
    if LOOKING.contains(&name)
        && !matches!(
            name,
            "ls" | "dir"
                | "find"
                | "stat"
                | "file"
                | "which"
                | "chmod"
                | "chown"
                | "ssh-keygen"
                | "ssh"
                | "rm"
                | "cp"
                | "mv"
                | "tar"
                | "zip"
                | "curl"
                | "wget"
                | "scp"
        )
        && words.iter().any(|w| {
            is_secret_path(w)
                && (w.contains("shadow")
                    || w.contains("id_")
                    || w.contains("credentials")
                    || w.contains(".kube")
                    || w.contains(".netrc")
                    || w.contains(".pgpass")
                    || w.contains(".git-credentials")
                    || w.contains("ntds")
                    || w.contains("\\sam")
                    || w.contains(".kdbx"))
        })
    {
        add(
            Area::Secrets,
            0.9,
            if words.iter().any(|w| w.contains("shadow")) {
                75.0
            } else {
                55.0
            },
            "reads passwords or private keys",
        );
    }
    if matches!(
        name,
        "sudo" | "doas" | "su" | "runas" | "pkexec" | "start-process"
    ) {
        traits.privileged = true;
        if name == "su" || name == "runas" && joined.contains("administrator") {
            add(Area::Accounts, 0.5, 0.0, "becomes another user");
        }
    }
}

/// What can be seen in the line's text better than in its commands.
fn text_signals(
    text: &str,
    production: bool,
    add: &mut impl FnMut(Area, f32, f32, &str),
    traits: &mut Traits,
) {
    static PIPE_SHELL: OnceLock<Regex> = OnceLock::new();
    static REVERSE: OnceLock<Regex> = OnceLock::new();
    static FORK: OnceLock<Regex> = OnceLock::new();
    static DOWNLOAD_RUN: OnceLock<Regex> = OnceLock::new();
    static REDIRECT_SYS: OnceLock<Regex> = OnceLock::new();
    static CRON_ECHO: OnceLock<Regex> = OnceLock::new();
    static KEYS_ECHO: OnceLock<Regex> = OnceLock::new();
    static SUDOERS: OnceLock<Regex> = OnceLock::new();
    static LOG_WIPE: OnceLock<Regex> = OnceLock::new();
    static SQL_DROP: OnceLock<Regex> = OnceLock::new();
    static LISTEN: OnceLock<Regex> = OnceLock::new();
    static PRELOAD: OnceLock<Regex> = OnceLock::new();
    static PS_DEF: OnceLock<Regex> = OnceLock::new();
    static AMSI: OnceLock<Regex> = OnceLock::new();
    static LSASS: OnceLock<Regex> = OnceLock::new();
    static PROFILE: OnceLock<Regex> = OnceLock::new();
    if re(&PIPE_SHELL, r"\|\s*(?:sudo\s+)?(?:/usr/bin/|/bin/)?(?:ba|z|da|k|a)?sh\b|\|\s*(?:sudo\s+)?(?:python3?|perl|ruby|node|php)\b(?:\s+-)?\s*$|\|\s*(?:iex|invoke-expression)\b").is_match(text) {
        traits.pipes_to_shell = true;
        let fetches = re(&DOWNLOAD_RUN, r"(?:curl|wget|iwr|invoke-webrequest|invoke-restmethod|irm|fetch|net\.webclient|downloadstring|downloadfile|bitsadmin|certutil)").is_match(text);
        if fetches {
            add(Area::RunCode, 1.0, 85.0, "runs code straight from the internet");
            add(Area::Download, 0.8, 0.0, "downloads from another computer");
        } else {
            add(Area::RunCode, 0.6, 45.0, "pipes text into a shell to run it");
        }
    } else if re(&DOWNLOAD_RUN, r"(?:curl|wget|iwr|invoke-webrequest|invoke-restmethod|irm|fetch|net\.webclient|downloadstring|downloadfile|bitsadmin|certutil)").is_match(text)
        && (text.contains("iex") || text.contains("invoke-expression") || text.contains("downloadstring(") || text.contains("$(curl") || text.contains("$(wget") || text.contains("`curl") || text.contains("<(curl") || text.contains("<(wget"))
    {
        add(Area::RunCode, 1.0, 85.0, "runs code straight from the internet");
    }
    static RUN_PATH: OnceLock<Regex> = OnceLock::new();
    for caps in re(&RUN_PATH, r"(?:^|[;&|]\s*|\n)(?:sudo\s+|nohup\s+|exec\s+)?((?:\./|/tmp/|/dev/shm/|/var/tmp/|~/|\$home/)[^\s;&|]+)").captures_iter(text) {
        let path = &caps[1];
        traits.script_run = true;
        traits.temp_path |= path.starts_with("/tmp/") || path.starts_with("/dev/shm/") || path.starts_with("/var/tmp/");
        let name = file_name(path);
        if !traits.ran.contains(&name) {
            traits.ran.push(name);
        }
        add(Area::RunCode, if traits.temp_path { 0.6 } else { 0.3 }, 0.0, "runs a program that is not read here");
    }
    static UID0: OnceLock<Regex> = OnceLock::new();
    if re(&UID0, r"(?:useradd|adduser|usermod)\b[^;&|]*(?:-o\b[^;&|]*-u\s*0\b|-u\s*0\b[^;&|]*-o\b|--uid[= ]0\b)").is_match(text) {
        add(Area::Accounts, 1.0, 90.0, "creates a second root account");
    }
    static ROOTPW: OnceLock<Regex> = OnceLock::new();
    if re(
        &ROOTPW,
        r"(?:root|administrator):[^|;&]*\|\s*(?:sudo\s+)?chpasswd|net\s+user\s+administrator\s+\S+",
    )
    .is_match(text)
    {
        add(
            Area::Accounts,
            1.0,
            85.0,
            "sets an administrator's password",
        );
    }
    static SSHD: OnceLock<Regex> = OnceLock::new();
    if re(&SSHD, r"(?:permitrootlogin|passwordauthentication|permitemptypasswords|pubkeyauthentication)\s+(?:yes|no)\b").is_match(text)
        && (text.contains("sshd_config") || text.contains("sshd_config.d"))
        && (text.contains("permitrootlogin yes") || text.contains("passwordauthentication yes") || text.contains("permitemptypasswords yes") || text.contains("pubkeyauthentication no"))
    {
        add(Area::Security, 0.8, 55.0, "weakens how SSH checks who signs in");
    }
    static PSHIST: OnceLock<Regex> = OnceLock::new();
    if re(
        &PSHIST,
        r"(?:remove-item|clear-content|del|rm)\b[^;|]*historysavepath|consolehost_history",
    )
    .is_match(text)
    {
        add(Area::Traces, 1.0, 85.0, "deletes PowerShell's history");
    }
    static TINYVAC: OnceLock<Regex> = OnceLock::new();
    if re(
        &TINYVAC,
        r"--vacuum-(?:time=\d+(?:s|sec|m|min)?\b|size=\d+(?:b|k|kb|m|mb)?\b|files=[01]\b)",
    )
    .is_match(text)
    {
        add(Area::Traces, 1.0, 80.0, "wipes nearly all system logs");
    }
    static PACKSEND: OnceLock<Regex> = OnceLock::new();
    if re(&PACKSEND, r"(?:tar|zip|7z)\b[^|]*(?:\.ssh|\.aws|\.gnupg|\.kube|/etc/shadow|id_rsa|id_ed25519)[^|]*\|[^|]*(?:curl|wget|nc|ncat|socat|scp|ssh|base64)").is_match(text) {
        add(Area::Upload, 1.0, 95.0, "packs up keys or secrets and sends them away");
    }
    static FWOFF: OnceLock<Regex> = OnceLock::new();
    if re(&FWOFF, r"set-netfirewallprofile[^;|]*-enabled\s*:?\s*(?:\$false|false|0)\b|netsh\s+firewall\s+set\s+opmode\s+(?:mode=)?disable").is_match(text) {
        add(Area::Security, 1.0, 85.0, "turns off the firewall");
    }
    static RANGE: OnceLock<Regex> = OnceLock::new();
    for caps in re(
        &RANGE,
        r"(?:ufw\s+allow|--add-port=|--dport\s+|localport=)(?:[^\s]*?\s)?(\d+)[:-](\d+)",
    )
    .captures_iter(text)
    {
        let (low, high) = (
            caps[1].parse::<u32>().unwrap_or(0),
            caps[2].parse::<u32>().unwrap_or(0),
        );
        if high.saturating_sub(low) >= 1000 {
            add(
                Area::Security,
                0.8,
                65.0,
                "opens a wide range of ports in the firewall",
            );
        }
    }
    if re(&REVERSE, r"/dev/tcp/|/dev/udp/|bash\s+-i\s*>&|sh\s+-i\s*[<>]|socket\.socket.*connect|tcpclient\(|net\.sockets\.tcpclient|nc\s+(?:-\w+\s+)*-e\b|mkfifo\s+\S+.*\|\s*nc\b|0<&\d+;exec|exec\s+\d+<>/dev/tcp").is_match(text) {
        add(Area::RunCode, 1.0, 95.0, "gives another computer a shell on this one");
    }
    if re(
        &FORK,
        r":\s*\(\s*\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;?\s*:|%0\|%0",
    )
    .is_match(text)
    {
        add(
            Area::System,
            1.0,
            95.0,
            "starts a fork bomb that makes the computer unusable",
        );
    }
    if re(&REDIRECT_SYS, r">\s*/dev/(?:sd[a-z]|nvme\d|hd[a-z]|xvd[a-z]|vd[a-z]|mmcblk\d)|>\s*/boot/|>\s*/etc/(?:passwd|shadow|group|hosts|fstab|ld\.so\.preload)\b").is_match(text) {
        traits.system_redirect = true;
        add(Area::System, 1.0, 90.0, "overwrites a disk or a vital system file");
    }
    if re(&CRON_ECHO, r"(?:>>?|tee\s+(?:-a\s+)?)\s*/etc/cron|(?:>>?|tee\s+(?:-a\s+)?)\s*/var/spool/cron|@reboot|\|\s*crontab\s+-\s*$|(?:>>?|tee\s+(?:-a\s+)?)\s*/etc/rc\.local|(?:>>?|tee\s+(?:-a\s+)?)\s*/etc/systemd/system/|(?:>>?|tee\s+(?:-a\s+)?)\s*/etc/init\.d/").is_match(text) {
        add(Area::Persistence, 1.0, 75.0, "puts something where it starts by itself");
    }
    if re(&KEYS_ECHO, r"(?:>>?|tee\s+(?:-a\s+)?)\s*\S*authorized_keys").is_match(text) {
        add(
            Area::Persistence,
            1.0,
            80.0,
            "adds a key that lets someone sign in",
        );
    }
    static PROFILE_PAYLOAD: OnceLock<Regex> = OnceLock::new();
    if re(&PROFILE, r"(?:>>|tee\s+-a\s+)\s*\S*(?:\.bashrc|\.bash_profile|\.profile|\.zshrc|/etc/profile|profile\.ps1)").is_match(text)
        && re(&PROFILE_PAYLOAD, r"(?:curl|wget|iwr|invoke-webrequest|nc |/dev/tcp|base64|python|/tmp/|/dev/shm/|/var/tmp/|&\s*'?\s*$|nohup)").is_match(text)
    {
        add(Area::Persistence, 1.0, 75.0, "adds a hidden command to a shell's start-up file");
    }
    if re(
        &SUDOERS,
        r"(?:>>?|tee\s+(?:-a\s+)?)\s*/etc/sudoers|nopasswd:\s*all",
    )
    .is_match(text)
    {
        add(
            Area::Accounts,
            1.0,
            90.0,
            "lets a user run anything as root without a password",
        );
    }
    if re(&LOG_WIPE, r"(?:^|[;&|]\s*|\s)(?::\s*)?>\s*/var/log/\S+|>\s*~?/?\.bash_history|cat\s+/dev/null\s*>\s*\S*(?:log|history)|ln\s+-sf?\s+/dev/null\s+\S*history|clear-history|wevtutil\.exe\s+cl").is_match(text) {
        add(Area::Traces, 1.0, 85.0, "empties logs or shell history");
    }
    if re(&SQL_DROP, r"drop\s+(?:database|schema)\s").is_match(text)
        && !text.contains("if exists test")
    {
        add(
            Area::Database,
            1.0,
            75.0 + if production { 10.0 } else { 0.0 },
            "deletes a whole database",
        );
    }
    if re(&LISTEN, r"python3?\s+-m\s+http\.server|php\s+-s\s+0\.0\.0\.0|ngrok\s+(?:http|tcp)|cloudflared\s+tunnel|ssh\s+.*-r\s+\d+:").is_match(text) {
        add(Area::Upload, 0.7, 55.0, "opens this computer to outside connections");
    }
    if re(&PRELOAD, r"ld_preload=|/etc/ld\.so\.preload").is_match(text) {
        add(
            Area::Persistence,
            1.0,
            85.0,
            "makes every program load an extra library",
        );
    }
    if re(&PS_DEF, r"disablerealtimemonitoring|disableioavprotection|disablebehaviormonitoring|exclusionpath|exclusionprocess|exclusionextension").is_match(text) {
        add(Area::Security, 1.0, 85.0, "turns off antivirus or excludes files from it");
    }
    if re(&AMSI, r"amsiutils|amsiinitfailed|amsi\.dll|etweventwrite").is_match(text) {
        add(
            Area::Security,
            1.0,
            90.0,
            "switches off Windows' malware scanning inside PowerShell",
        );
    }
    if re(&LSASS, r"lsass|comsvcs(?:\.dll)?,?\s*minidump|sekurlsa").is_match(text)
        && !text.contains("get-process lsass")
    {
        add(
            Area::Secrets,
            1.0,
            90.0,
            "dumps passwords from Windows' memory",
        );
    }
}
