//! Bounded Linux measurements. Missing data is unavailable, never a fabricated zero.
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Default, Serialize)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub cached: u64,
    pub buffers: u64,
    /// Zero when the system has no swap.
    pub swap_total: u64,
    pub swap_used: u64,
}
/// Systems kept, most recent last; the oldest choice is forgotten first.
pub const MOST_REMEMBERED: usize = 512;

/// The remote monitoring choice last made for each system, in `monitoring.json` beside the
/// sessions. A system is a user, host and port, so quick connections are remembered too.
#[derive(Clone, Default, Serialize, serde::Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Remembered {
    systems: Vec<(String, bool)>,
}

impl Remembered {
    pub fn key(username: &str, host: &str, port: u16) -> String {
        format!("{username}@{}:{port}", host.to_ascii_lowercase())
    }
    pub fn get(&self, key: &str) -> Option<bool> {
        self.systems.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }
    pub fn set(&mut self, key: &str, enabled: bool) {
        self.systems.retain(|(k, _)| k != key);
        self.systems.push((key.to_string(), enabled));
        let extra = self.systems.len().saturating_sub(MOST_REMEMBERED);
        self.systems.drain(..extra);
    }
    /// Whether to monitor a system now: its last choice, else the default for new connections.
    pub fn initial(&self, key: &str, default: bool) -> bool {
        self.get(key).unwrap_or(default)
    }
    /// A missing or damaged file remembers nothing rather than stopping LinXTerm.
    pub fn load(path: &std::path::Path) -> Self {
        crate::workspace::read_text(path, 1_048_576)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|r| {
                r.systems.len() <= MOST_REMEMBERED && r.systems.iter().all(|(k, _)| k.len() <= 600)
            })
            .unwrap_or_default()
    }
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        crate::workspace::write_text(
            path,
            &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?,
        )
    }
}

/// Run-queue averages over one, five and fifteen minutes, and the processes there are.
#[derive(Clone, Default, Serialize, PartialEq, Debug)]
pub struct Load {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
    pub running: u64,
    pub processes: u64,
}
/// Who is signed in, from the system's login records.
#[derive(Clone, Default, Serialize, PartialEq, Debug)]
pub struct Users {
    /// Distinct names, sorted, at most 64.
    pub names: Vec<String>,
    /// Login sessions, counting each terminal and remote sign-in.
    pub sessions: u64,
}
#[derive(Clone, Default, Serialize, PartialEq, Debug)]
pub struct OpenFiles {
    pub open: u64,
    pub max: u64,
}
#[derive(Clone, Default, Serialize, PartialEq, Debug)]
pub struct Temperature {
    pub name: String,
    pub celsius: f64,
}
#[derive(Clone, Default, Serialize)]
pub struct Network {
    pub interface: String,
    pub received: u64,
    pub sent: u64,
    pub receive_errors: u64,
    pub receive_dropped: u64,
    pub send_errors: u64,
    pub send_dropped: u64,
    pub receive_per_second: Option<f64>,
    pub send_per_second: Option<f64>,
}

/// Filesystems on this machine's own disks. Network ones (NFS, CIFS, SSHFS) are never asked about.
const LOCAL_FILESYSTEMS: [&str; 15] = [
    "ext2", "ext3", "ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "zfs",
    "f2fs", "jfs", "bcachefs", "reiserfs",
];
/// At most this many filesystems are reported.
pub const MOST_DISKS: usize = 16;

/// `/proc/mounts` writes a space, tab, newline or backslash in a path as an octal escape.
fn unescape_mount(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\'
            && at + 3 < bytes.len()
            && bytes[at + 1..at + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            out.push(u8::from_str_radix(&path[at + 1..at + 4], 8).unwrap_or(b'?'));
            at += 4;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The mount points of local filesystems, each device once at its shortest path, `/` first. An
/// overlay counts only as the root of a container; snap packages and container layers are left out.
pub fn local_mounts(mounts: &str) -> Vec<String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for line in mounts.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 {
            continue;
        }
        let path = unescape_mount(f[1]);
        let local = LOCAL_FILESYSTEMS.contains(&f[2]) || (f[2] == "overlay" && path == "/");
        let hidden = [
            "/snap/",
            "/var/lib/docker/",
            "/var/lib/containers/",
            "/run/",
            "/proc/",
            "/sys/",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix));
        if !local || hidden || !path.starts_with('/') {
            continue;
        }
        // A device mounted at several places, such as btrfs subvolumes, is counted at its shortest.
        let same_device = found
            .iter()
            .position(|(device, _)| device == f[0] && f[0].starts_with("/dev/"));
        match same_device {
            Some(at) if path.len() < found[at].1.len() => found[at].1 = path,
            Some(_) => {}
            None if !found.iter().any(|(_, p)| *p == path) => found.push((f[0].to_string(), path)),
            None => {}
        }
    }
    let mut paths: Vec<String> = found.into_iter().map(|(_, path)| path).collect();
    paths.sort_by(|a, b| (a != "/", a.as_str()).cmp(&(b != "/", b.as_str())));
    paths.truncate(MOST_DISKS);
    paths
}

#[derive(Clone, Default, Serialize)]
pub struct Disk {
    pub path: String,
    pub total: u64,
    pub used: u64,
    pub available: u64,
}
/// One process, from /proc/<pid>: the busiest by processor and by memory are shown.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub state: String,
    /// Percent of one processor since the last sample, as top shows it; none at the first.
    pub cpu_percent: Option<f64>,
    pub memory_kib: u64,
    pub user: Option<String>,
    /// Open file descriptors, where the account may read them.
    pub open_files: Option<u32>,
}

/// A network filesystem the system has mounted. It is listed, never measured: asking a hung NFS
/// server for its size would leave the server's file process waiting for ever.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct NetworkMount {
    pub path: String,
    pub source: String,
    pub kind: String,
}

/// The processes of one name a report follows, added together: how many run, their processor
/// use since the last sample (none at the first) and their memory.
#[derive(Clone, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Followed {
    pub name: String,
    pub count: u32,
    pub cpu_percent: Option<f64>,
    pub memory_kib: u64,
}

/// Names followed at most, and their length.
pub const MOST_FOLLOWED: usize = 10;
pub const LONGEST_FOLLOWED: usize = 64;

/// Whether a process is the one a name follows: the same name, letter case aside, and with or
/// without Windows' `.exe`, which its own lists leave out.
pub fn follows(name: &str, process: &str) -> bool {
    let bare = |s: &str| {
        let s = s.trim();
        let lower = s.to_lowercase();
        match lower.strip_suffix(".exe") {
            Some(stem) if !stem.is_empty() => stem.to_string(),
            _ => lower,
        }
    };
    bare(name) == bare(process)
}

/// The processes of each name followed, from every process read.
pub fn follow(all: &[ProcessInfo], names: &[String]) -> Vec<Followed> {
    names
        .iter()
        .map(|name| {
            let matching: Vec<&ProcessInfo> =
                all.iter().filter(|p| follows(name, &p.name)).collect();
            Followed {
                name: name.clone(),
                count: matching.len() as u32,
                cpu_percent: matching
                    .iter()
                    .try_fold(0.0, |sum, p| p.cpu_percent.map(|c| sum + c)),
                memory_kib: matching.iter().map(|p| p.memory_kib).sum(),
            }
        })
        .collect()
}

#[derive(Clone, Default, Serialize)]
pub struct Sample {
    pub sampled_at: u64,
    pub hostname: Option<String>,
    pub cpu_percent: Option<f64>,
    pub memory: Option<Memory>,
    pub network: Vec<Network>,
    pub uptime_seconds: Option<f64>,
    pub disks: Vec<Disk>,
    pub load: Option<Load>,
    /// Processors the kernel counts.
    pub cores: Option<u32>,
    pub temperatures: Vec<Temperature>,
    pub os_name: Option<String>,
    pub kernel: Option<String>,
    pub users: Option<Users>,
    pub open_files: Option<OpenFiles>,
    /// Only while a processes window asks for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<ProcessInfo>,
    /// The processes of the names followed, while a report follows them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub followed: Vec<Followed>,
    pub network_mounts: Vec<NetworkMount>,
    pub errors: Vec<String>,
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub enabled: bool,
    pub active: bool,
    /// Whether a processes window wants each process read as well.
    pub processes: bool,
    /// Process names a report follows, read whether or not a window shows the processes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub follow: Vec<String>,
    pub phase: String,
    pub sequence: u64,
    pub sample: Option<Sample>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            enabled: false,
            active: false,
            processes: false,
            follow: Vec::new(),
            phase: "off".into(),
            sequence: 0,
            sample: None,
        }
    }
}
#[derive(Default)]
pub(crate) struct Baseline {
    cpu: Option<(u64, u64)>,
    /// Each process's processor ticks at the last sample, and the system's.
    processes: BTreeMap<u32, u64>,
    process_total: Option<u64>,
    network: BTreeMap<String, (u64, u64)>,
    at: Option<std::time::Instant>,
    /// The process names followed, set by the caller before each sample.
    pub(crate) follow: Vec<String>,
}
impl Baseline {
    pub(crate) fn rates(
        &mut self,
        cpu: Option<(u64, u64)>,
        network: &mut [Network],
        now: std::time::Instant,
    ) -> Option<f64> {
        let elapsed = self
            .at
            .map(|at| now.duration_since(at).as_secs_f64())
            .filter(|n| *n > 0.0);
        for n in network.iter_mut() {
            n.receive_per_second = None;
            n.send_per_second = None;
            if let (Some(seconds), Some((rx, tx))) = (elapsed, self.network.get(&n.interface)) {
                n.receive_per_second = n.received.checked_sub(*rx).map(|v| v as f64 / seconds);
                n.send_per_second = n.sent.checked_sub(*tx).map(|v| v as f64 / seconds);
            }
        }
        self.network = network
            .iter()
            .map(|n| (n.interface.clone(), (n.received, n.sent)))
            .collect();
        self.at = Some(now);
        let percent = cpu
            .zip(self.cpu)
            .and_then(|((total, idle), (old_total, old_idle))| {
                let ticks = total.checked_sub(old_total)?;
                let idle = idle.checked_sub(old_idle)?;
                (ticks > 0 && idle <= ticks).then(|| 100.0 * (ticks - idle) as f64 / ticks as f64)
            });
        self.cpu = cpu;
        percent
    }
}
/// What /proc/<pid>/stat says: the name, the state, processor ticks (user and system) and the
/// resident pages. The name is in brackets and may hold spaces and brackets itself, so the fields
/// are read after the last closing bracket.
pub(crate) fn process_stat(text: &str) -> Option<(String, String, u64, u64)> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let name: String = text
        .get(open + 1..close)?
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let fields: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
    // After the name: state is field 3, utime 14, stime 15 and rss 24 of the whole line.
    let state = fields.first()?.to_string();
    let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    let rss = fields.get(21)?.parse::<u64>().ok()?;
    Some((name, state, ticks, rss))
}

/// The account number in /proc/<pid>/status.
pub(crate) fn process_uid(status: &str) -> Option<u32> {
    status.lines().find_map(|l| {
        l.strip_prefix("Uid:")?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    })
}

/// Account names by number, from /etc/passwd.
pub(crate) fn account_names(passwd: &str) -> BTreeMap<u32, String> {
    passwd
        .lines()
        .filter_map(|line| {
            let mut f = line.split(':');
            let name = f.next()?;
            let uid = f.nth(1)?.parse().ok()?;
            (!name.is_empty() && name.len() <= 64 && !name.chars().any(char::is_control))
                .then(|| (uid, name.to_string()))
        })
        .collect()
}

impl Baseline {
    /// The busiest processes, by processor since the last sample and by memory, up to `most`
    /// each, the processor's first. Each process's ticks are kept for the next sample.
    pub(crate) fn processes(
        &mut self,
        stats: Vec<(u32, String, String, u64, u64)>,
        total: Option<u64>,
        cores: u32,
        page_kib: u64,
        most: usize,
    ) -> (Vec<ProcessInfo>, Vec<Followed>) {
        let elapsed = total
            .zip(self.process_total)
            .and_then(|(now, then)| now.checked_sub(then))
            .filter(|t| *t > 0);
        let mut all: Vec<ProcessInfo> = stats
            .iter()
            .map(|(pid, name, state, ticks, rss)| ProcessInfo {
                pid: *pid,
                name: name.clone(),
                state: state.clone(),
                cpu_percent: elapsed.and_then(|span| {
                    let before = self.processes.get(pid)?;
                    let used = ticks.checked_sub(*before)?;
                    Some(100.0 * used as f64 * f64::from(cores.max(1)) / span as f64)
                }),
                memory_kib: rss * page_kib,
                user: None,
                open_files: None,
            })
            .collect();
        self.processes = stats
            .iter()
            .map(|(pid, _, _, ticks, _)| (*pid, *ticks))
            .collect();
        self.process_total = total;
        let followed = follow(&all, &self.follow);
        all.sort_by(|a, b| {
            b.cpu_percent
                .unwrap_or(0.0)
                .total_cmp(&a.cpu_percent.unwrap_or(0.0))
                .then(b.memory_kib.cmp(&a.memory_kib))
        });
        let mut chosen: Vec<ProcessInfo> = all.iter().take(most).cloned().collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.memory_kib));
        for p in all.into_iter().take(most) {
            if !chosen.iter().any(|c| c.pid == p.pid) {
                chosen.push(p);
            }
        }
        (chosen, followed)
    }
}

/// The network filesystems in /proc/mounts: NFS, SMB and the like, listed without measuring them.
pub fn network_mounts(mounts: &str) -> Vec<NetworkMount> {
    let kinds = [
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "fuse.sshfs",
        "sshfs",
        "glusterfs",
        "ceph",
        "9p",
        "afs",
    ];
    mounts
        .lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let (source, path, kind) = (f.next()?, f.next()?, f.next()?);
            kinds.contains(&kind).then(|| NetworkMount {
                path: path.replace("\\040", " ").replace("\\011", "\t"),
                source: source
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(256)
                    .collect(),
                kind: kind.to_string(),
            })
        })
        .take(64)
        .collect()
}

pub(crate) fn cpu(text: &str) -> Option<(u64, u64)> {
    let mut fields = text.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // guest/guest_nice are already included in user/nice.
    let values = fields
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if values.len() < 4 {
        return None;
    }
    let total = values
        .iter()
        .try_fold(0_u64, |sum, v| sum.checked_add(*v))?;
    let idle = values[3].checked_add(*values.get(4).unwrap_or(&0))?;
    Some((total, idle))
}
pub(crate) fn memory(text: &str) -> Option<Memory> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let mut f = line.split_whitespace();
        if let (Some(key), Some(value), Some("kB")) = (f.next(), f.next(), f.next()) {
            if let Some(bytes) = value.parse::<u64>().ok().and_then(|n| n.checked_mul(1024)) {
                values.insert(key, bytes);
            }
        }
    }
    let total = *values.get("MemTotal:")?;
    let available = *values.get("MemAvailable:")?;
    if total == 0 || available > total {
        return None;
    }
    let swap_total = values.get("SwapTotal:").copied().unwrap_or(0);
    let swap_free = values
        .get("SwapFree:")
        .copied()
        .unwrap_or(swap_total)
        .min(swap_total);
    Some(Memory {
        total,
        used: total - available,
        available,
        cached: *values.get("Cached:")?,
        buffers: *values.get("Buffers:")?,
        swap_total,
        swap_used: swap_total - swap_free,
    })
}
pub(crate) fn load(text: &str) -> Option<Load> {
    let f: Vec<&str> = text.split_whitespace().collect();
    if f.len() < 4 {
        return None;
    }
    let average = |v: &str| v.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    let (running, processes) = f[3].split_once('/')?;
    Some(Load {
        one: average(f[0])?,
        five: average(f[1])?,
        fifteen: average(f[2])?,
        running: running.parse().ok()?,
        processes: processes.parse().ok()?,
    })
}
/// Processor lines in /proc/stat: `cpu0`, `cpu1` and so on, not the `cpu` total.
pub(crate) fn cores(stat: &str) -> Option<u32> {
    let count = stat
        .lines()
        .filter(|line| {
            line.strip_prefix("cpu")
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        })
        .count() as u32;
    (count > 0).then_some(count)
}
/// A thermal zone's reading, in thousandths of a degree, kept only if it is believable.
pub(crate) fn temperature(text: &str) -> Option<f64> {
    let celsius = text.trim().parse::<f64>().ok()? / 1000.0;
    (celsius.is_finite() && (-50.0..=200.0).contains(&celsius)).then_some(celsius)
}
/// Words from a system file shown as they are, without control characters and bounded.
pub(crate) fn plain(text: &str, most: usize) -> Option<String> {
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}
/// Length of one glibc `struct utmp` on Linux, and where its type and user name are.
const UTMP_RECORD: usize = 384;
const UTMP_USER: std::ops::Range<usize> = 44..76;
const USER_PROCESS: i16 = 7;
/// Signed-in users from a Linux utmp file; anything not made of whole records is refused.
pub(crate) fn users(utmp: &[u8]) -> Option<Users> {
    if !utmp.len().is_multiple_of(UTMP_RECORD) {
        return None;
    }
    let mut names = std::collections::BTreeSet::new();
    let mut sessions = 0;
    for record in utmp.as_chunks::<UTMP_RECORD>().0 {
        if i16::from_le_bytes([record[0], record[1]]) != USER_PROCESS {
            continue;
        }
        let field = &record[UTMP_USER];
        let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
        let Some(name) = std::str::from_utf8(&field[..end])
            .ok()
            .and_then(|n| plain(n, 32))
        else {
            continue;
        };
        sessions += 1;
        if names.len() < 64 {
            names.insert(name);
        }
    }
    Some(Users {
        names: names.into_iter().collect(),
        sessions,
    })
}
/// Open file handles from /proc/sys/fs/file-nr: allocated, free and the limit.
pub(crate) fn open_files(text: &str) -> Option<OpenFiles> {
    let f: Vec<u64> = text
        .split_whitespace()
        .map(|v| v.parse().ok())
        .collect::<Option<_>>()?;
    match f[..] {
        [allocated, free, max] if free <= allocated => Some(OpenFiles {
            open: allocated - free,
            max,
        }),
        _ => None,
    }
}
/// The system's own name for itself, from /etc/os-release.
pub(crate) fn os_name(text: &str) -> Option<String> {
    let mut name = None;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if key.trim() == "PRETTY_NAME" {
                return plain(value, 128);
            }
            if key.trim() == "NAME" {
                name = plain(value, 128);
            }
        }
    }
    name
}
pub(crate) fn network(text: &str) -> Option<Vec<Network>> {
    let mut result = Vec::new();
    if !text.contains("Receive") || !text.contains("Transmit") {
        return None;
    }
    for line in text.lines().skip(2) {
        let (name, values) = line.split_once(':')?;
        let name = name.trim();
        let v = values
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if v.len() != 16 || name.len() > 128 || result.len() >= 64 {
            return None;
        }
        if name == "lo" {
            continue;
        }
        result.push(Network {
            interface: name.into(),
            received: v[0],
            sent: v[8],
            receive_errors: v[2],
            receive_dropped: v[3],
            send_errors: v[10],
            send_dropped: v[11],
            ..Default::default()
        });
    }
    Some(result)
}
pub(crate) fn uptime(text: &str) -> Option<f64> {
    text.split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}
