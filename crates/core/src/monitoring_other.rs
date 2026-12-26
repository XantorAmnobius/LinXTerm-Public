//! Measurements of systems without Linux's /proc: the BSDs, and Windows reached by SSH.
//!
//! Linux is read through SFTP, file by file. These systems have no such files, so one fixed,
//! read-only command is run for each sample and what it prints is read here. Nothing the person or
//! the server supplies goes into the command. Missing data is unavailable, never a made-up zero.
use crate::monitoring::{Disk, Load, Memory, Network, ProcessInfo, Sample, Users, MOST_DISKS};
use std::collections::BTreeMap;

/// What kind of system a connection reached, as far as monitoring goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Read through /proc, or not yet asked.
    Proc,
    Bsd,
    Windows,
    /// Asked, and neither: monitoring stays as /proc left it.
    Other,
}

/// Asked once of a system without /proc. A Bourne shell answers with the kernel's name; Windows'
/// own shells do not know the command.
pub const IDENTIFY: &str = "uname -s";

/// From what [`IDENTIFY`] printed.
pub fn bsd_named(output: &str) -> bool {
    matches!(
        output.trim(),
        "FreeBSD" | "OpenBSD" | "NetBSD" | "DragonFly" | "Darwin"
    )
}

/// Processes shown from each ranking, by processor and by memory.
const SHOWN_PROCESSES: usize = 15;
/// Network interfaces kept.
const MOST_INTERFACES: usize = 32;

/// The command for one BSD sample. Each part is under a line naming it, so a part a system lacks
/// leaves the others readable. The processes are asked for only while a window shows them.
pub fn bsd_command(processes: bool) -> String {
    let mut script = String::from(
        "echo @@host; hostname; \
         echo @@os; uname -sr; \
         echo @@sysctl; sysctl hw.ncpu hw.physmem hw.pagesize vm.stats.vm.v_free_count vm.stats.vm.v_inactive_count vm.stats.vm.v_cache_count vm.loadavg kern.boottime 2>/dev/null; \
         echo @@cpu; sysctl -n kern.cp_time 2>/dev/null; \
         echo @@now; date +%s; \
         echo @@swap; swapinfo -k 2>/dev/null; \
         echo @@net; netstat -ibn 2>/dev/null; \
         echo @@disk; df -kP -l 2>/dev/null || df -kP 2>/dev/null; \
         echo @@users; who 2>/dev/null; ",
    );
    if processes {
        script.push_str("echo @@procs; ps -ax -o pid= -o user= -o state= -o pcpu= -o rss= -o comm= 2>/dev/null; ");
    }
    script.push_str("echo @@end");
    script
}

fn clean(text: &str, most: usize) -> Option<String> {
    let kept: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect();
    (!kept.is_empty()).then_some(kept)
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// Filesystems that are not disks, by the name df gives them.
fn pseudo(filesystem: &str) -> bool {
    matches!(
        filesystem,
        "devfs"
            | "tmpfs"
            | "procfs"
            | "fdescfs"
            | "linprocfs"
            | "linsysfs"
            | "kernfs"
            | "ptyfs"
            | "mfs"
            | "map"
            | "none"
    ) || filesystem.starts_with("map ")
}

/// One BSD sample from what [`bsd_command`] printed, and the processor's total and idle ticks for
/// the caller's rate. The network rates and the processor percent are the caller's to fill in.
pub fn bsd_sample(output: &str, now: u64) -> (Sample, Option<(u64, u64)>) {
    bsd_sample_following(output, now, &[])
}

/// As [`bsd_sample`], adding up the processes of each name followed.
pub fn bsd_sample_following(
    output: &str,
    now: u64,
    follow: &[String],
) -> (Sample, Option<(u64, u64)>) {
    let mut parts: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = "";
    for line in output.lines() {
        match line.strip_prefix("@@") {
            Some(name) => current = name.trim(),
            None => parts.entry(current).or_default().push(line),
        }
    }
    let part = |name: &str| parts.get(name).map(Vec::as_slice).unwrap_or(&[]);
    let mut sample = Sample {
        sampled_at: now,
        ..Default::default()
    };
    if !parts.contains_key("") && !output.contains("@@end") {
        sample.errors.push("The system did not answer.".into());
    }
    sample.hostname = part("host").first().and_then(|l| clean(l, 256));
    let os = part("os").first().and_then(|l| clean(l, 128));
    sample.kernel = os.clone();
    sample.os_name = os;
    // "name: value" lines; a name this system lacks is simply not there.
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for line in part("sysctl") {
        if let Some((name, value)) = line.split_once(": ").or_else(|| line.split_once('=')) {
            values.insert(name.trim(), value.trim());
        }
    }
    let number = |name: &str| values.get(name).and_then(|v| v.parse::<u64>().ok());
    sample.cores = number("hw.ncpu").and_then(|n| u32::try_from(n).ok());
    let cpu = part("cpu").first().map(|l| numbers(l)).and_then(|ticks| {
        // The states end with idle on every BSD: user, nice, system, (spin,) interrupt, idle.
        let idle = *ticks.last()?;
        (ticks.len() >= 4).then(|| (ticks.iter().sum::<u64>(), idle))
    });
    if cpu.is_none() {
        sample.errors.push("CPU unavailable.".into());
    }
    if let (Some(total), Some(page)) = (number("hw.physmem"), number("hw.pagesize")) {
        let pages = |name: &str| number(name).unwrap_or(0).saturating_mul(page);
        let free = pages("vm.stats.vm.v_free_count");
        let cached = pages("vm.stats.vm.v_inactive_count") + pages("vm.stats.vm.v_cache_count");
        // Without the page counts (OpenBSD, NetBSD) only the size is known.
        if values.contains_key("vm.stats.vm.v_free_count") {
            let available = (free + cached).min(total);
            let mut memory = Memory {
                total,
                used: total - available,
                available,
                cached,
                ..Memory::default()
            };
            // swapinfo: a heading, then a line for each device, then a total when there are several.
            if let Some(fields) = part("swap")
                .iter()
                .rev()
                .map(|l| l.split_whitespace().collect::<Vec<_>>())
                .find(|f| f.len() >= 3 && f[1].parse::<u64>().is_ok())
            {
                memory.swap_total = fields[1].parse::<u64>().unwrap_or(0).saturating_mul(1024);
                memory.swap_used = fields[2].parse::<u64>().unwrap_or(0).saturating_mul(1024);
            }
            sample.memory = Some(memory);
        }
    }
    if sample.memory.is_none() {
        sample.errors.push("RAM unavailable.".into());
    }
    // "{ 0.25 0.19 0.12 }"
    if let Some(load) = values.get("vm.loadavg") {
        let averages: Vec<f64> = load
            .split_whitespace()
            .filter_map(|p| p.replace(',', ".").parse().ok())
            .collect();
        if averages.len() >= 3 {
            sample.load = Some(Load {
                one: averages[0],
                five: averages[1],
                fifteen: averages[2],
                ..Load::default()
            });
        }
    }
    if sample.load.is_none() {
        sample.errors.push("Load unavailable.".into());
    }
    // "{ sec = 1731000000, usec = 123456 } Fri Nov ...", against the system's own clock.
    let booted = values
        .get("kern.boottime")
        .and_then(|v| numbers(v).first().copied());
    let clock = part("now")
        .first()
        .and_then(|l| l.trim().parse::<u64>().ok());
    sample.uptime_seconds = booted
        .zip(clock)
        .and_then(|(booted, clock)| clock.checked_sub(booted))
        .map(|seconds| seconds as f64);
    if sample.uptime_seconds.is_none() {
        sample.errors.push("Uptime unavailable.".into());
    }
    // netstat -ibn: the row for an interface's link level carries its counters. An interface
    // without an address has one column fewer, so the counters are counted from the right:
    // Ipkts Ierrs Idrop Ibytes Opkts Oerrs Obytes Coll.
    for line in part("net") {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 11 || !fields.get(2).is_some_and(|n| n.starts_with("<Link")) {
            continue;
        }
        let name = fields[0].trim_end_matches('*');
        if name.starts_with("lo") || sample.network.iter().any(|n| n.interface == name) {
            continue;
        }
        let from_end = |back: usize| fields[fields.len() - back].parse::<u64>().ok();
        if let (Some(received), Some(sent)) = (from_end(5), from_end(2)) {
            if sample.network.len() < MOST_INTERFACES {
                sample.network.push(Network {
                    interface: name.chars().take(64).collect(),
                    received,
                    sent,
                    receive_errors: from_end(7).unwrap_or(0),
                    receive_dropped: from_end(6).unwrap_or(0),
                    send_errors: from_end(3).unwrap_or(0),
                    ..Network::default()
                });
            }
        }
    }
    if sample.network.is_empty() {
        sample.errors.push("Network unavailable.".into());
    }
    // df -kP: Filesystem 1024-blocks Used Available Capacity Mounted on
    for line in part("disk").iter().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 6 || pseudo(fields[0]) {
            continue;
        }
        let kib = |index: usize| {
            fields[index]
                .parse::<u64>()
                .ok()
                .map(|n| n.saturating_mul(1024))
        };
        if let (Some(total), Some(used), Some(available)) = (kib(1), kib(2), kib(3)) {
            if total > 0 && sample.disks.len() < MOST_DISKS {
                sample.disks.push(Disk {
                    path: fields[5..].join(" ").chars().take(512).collect(),
                    total,
                    used,
                    available,
                });
            }
        }
    }
    if sample.disks.is_empty() {
        sample.errors.push("Disk unavailable.".into());
    }
    let mut names: Vec<String> = Vec::new();
    let mut sessions = 0;
    for line in part("users") {
        if let Some(name) = line.split_whitespace().next().and_then(|n| clean(n, 64)) {
            sessions += 1;
            if !names.contains(&name) && names.len() < 64 {
                names.push(name);
            }
        }
    }
    if parts.contains_key("users") {
        names.sort();
        sample.users = Some(Users { names, sessions });
    }
    // pid user state %cpu rss(KiB) command
    let mut all: Vec<ProcessInfo> = part("procs")
        .iter()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 6 {
                return None;
            }
            // The kernel's idle threads are not work: FreeBSD shows them as a process using
            // every idle processor.
            if fields[5] == "idle" && fields[1] == "root" {
                return None;
            }
            Some(ProcessInfo {
                pid: fields[0].parse().ok()?,
                user: clean(fields[1], 64),
                state: fields[2].chars().take(8).collect(),
                cpu_percent: fields[3].replace(',', ".").parse().ok(),
                memory_kib: fields[4].parse().ok()?,
                name: clean(&fields[5..].join(" "), 128)?,
                open_files: None,
            })
        })
        .take(4000)
        .collect();
    sample.followed = super::monitoring::follow(&all, follow);
    sample.processes = busiest(&mut all);
    (sample, cpu)
}

/// The busiest by processor, then the largest by memory, without a process told twice.
fn busiest(all: &mut [ProcessInfo]) -> Vec<ProcessInfo> {
    let mut shown: Vec<ProcessInfo> = Vec::new();
    all.sort_by(|a, b| {
        b.cpu_percent
            .unwrap_or(0.0)
            .total_cmp(&a.cpu_percent.unwrap_or(0.0))
    });
    shown.extend(all.iter().take(SHOWN_PROCESSES).cloned());
    all.sort_by_key(|p| std::cmp::Reverse(p.memory_kib));
    for process in all.iter().take(SHOWN_PROCESSES) {
        if !shown.iter().any(|p| p.pid == process.pid) {
            shown.push(process.clone());
        }
    }
    shown
}

/// The PowerShell for one Windows sample: it only reads, and prints one line of JSON.
fn windows_script(processes: bool) -> String {
    format!(
        "$ErrorActionPreference='SilentlyContinue';$ProgressPreference='SilentlyContinue';\
$o=Get-CimInstance Win32_OperatingSystem;$c=Get-CimInstance Win32_ComputerSystem;\
$p=Get-CimInstance Win32_PerfRawData_PerfOS_Processor -Filter \"Name='_Total'\";\
$d=@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3'|%{{@{{path=$_.DeviceID;total=[uint64]$_.Size;free=[uint64]$_.FreeSpace}}}});\
$n=@(Get-CimInstance Win32_PerfRawData_Tcpip_NetworkInterface|%{{@{{name=$_.Name;rx=[uint64]$_.BytesReceivedPersec;tx=[uint64]$_.BytesSentPersec;rxe=[uint64]$_.PacketsReceivedErrors;rxd=[uint64]$_.PacketsReceivedDiscarded;txe=[uint64]$_.PacketsOutboundErrors;txd=[uint64]$_.PacketsOutboundDiscarded}}}});\
$s=Get-CimInstance Win32_PageFileUsage|Measure-Object -Sum AllocatedBaseSize,CurrentUsage;\
$u=@(Get-CimInstance Win32_LoggedOnUser|%{{$_.Antecedent.Name}}|Sort-Object -Unique);\
$q=@({});\
@{{host=$env:COMPUTERNAME;os=$o.Caption;kernel=$o.Version;cores=[int]$c.NumberOfLogicalProcessors;\
idle=[uint64]$p.PercentProcessorTime;clock=[uint64]$p.Timestamp_Sys100NS;\
total=[uint64]$o.TotalVisibleMemorySize*1024;free=[uint64]$o.FreePhysicalMemory*1024;\
swap_total=[uint64]($s|?{{$_.Property -eq 'AllocatedBaseSize'}}).Sum*1048576;swap_used=[uint64]($s|?{{$_.Property -eq 'CurrentUsage'}}).Sum*1048576;\
uptime=[double]((Get-Date)-$o.LastBootUpTime).TotalSeconds;count=[int]$o.NumberOfProcesses;\
disks=$d;net=$n;users=$u;procs=$q}}|ConvertTo-Json -Depth 4 -Compress",
        if processes {
            "Get-Process|%{@{pid=$_.Id;name=$_.ProcessName;ms=[uint64]$_.TotalProcessorTime.TotalMilliseconds;kib=[uint64]($_.WorkingSet64/1024)}}"
        } else {
            ""
        }
    )
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// The command for one Windows sample: the script as PowerShell takes it encoded, so that neither
/// cmd nor PowerShell as the server's shell reads anything of it as its own syntax.
pub fn windows_command(processes: bool) -> String {
    powershell_command(&windows_script(processes))
}

/// A PowerShell script as a command the server's own shell passes on unread, cmd or PowerShell.
pub(crate) fn powershell_command(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!(
        "powershell.exe -NoLogo -NoProfile -NonInteractive -EncodedCommand {}",
        base64(&utf16)
    )
}

/// A Windows sample, the processor's clock and idle time, and each process's processor time.
pub type WindowsSample = (Sample, Option<(u64, u64)>, BTreeMap<u32, u64>);

/// One Windows sample from the JSON [`windows_command`] printed; the processor's time is given as
/// the clock and the idle time, both in 100 ns, for the caller's rate. Each process carries its
/// processor time so far in `cpu_percent`'s place: the caller turns it into a rate.
pub fn windows_sample(output: &str, now: u64) -> Option<WindowsSample> {
    let start = output.find('{')?;
    let told: serde_json::Value = serde_json::from_str(output.get(start..)?.trim()).ok()?;
    let text = |key: &str, most: usize| told[key].as_str().and_then(|t| clean(t, most));
    let number =
        |value: &serde_json::Value| value.as_u64().or_else(|| value.as_f64().map(|n| n as u64));
    let mut sample = Sample {
        sampled_at: now,
        hostname: text("host", 256),
        os_name: text("os", 128),
        kernel: text("kernel", 128),
        cores: number(&told["cores"])
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0),
        uptime_seconds: told["uptime"].as_f64().filter(|n| *n >= 0.0),
        ..Default::default()
    };
    // The raw counter counts the idle time up, against the clock beside it.
    let cpu = number(&told["clock"])
        .zip(number(&told["idle"]))
        .filter(|(clock, _)| *clock > 0);
    if cpu.is_none() {
        sample.errors.push("CPU unavailable.".into());
    }
    match (number(&told["total"]), number(&told["free"])) {
        (Some(total), Some(free)) if total > 0 => {
            let available = free.min(total);
            sample.memory = Some(Memory {
                total,
                used: total - available,
                available,
                swap_total: number(&told["swap_total"]).unwrap_or(0),
                swap_used: number(&told["swap_used"]).unwrap_or(0),
                ..Memory::default()
            });
        }
        _ => sample.errors.push("RAM unavailable.".into()),
    }
    if sample.uptime_seconds.is_none() {
        sample.errors.push("Uptime unavailable.".into());
    }
    let list = |key: &str| -> Vec<serde_json::Value> {
        match &told[key] {
            serde_json::Value::Array(items) => items.clone(),
            serde_json::Value::Null => Vec::new(),
            // PowerShell writes a list of one as the one.
            single => vec![single.clone()],
        }
    };
    for disk in list("disks").iter().take(MOST_DISKS) {
        if let (Some(path), Some(total), Some(free)) = (
            disk["path"].as_str().and_then(|p| clean(p, 64)),
            number(&disk["total"]),
            number(&disk["free"]),
        ) {
            if total > 0 {
                sample.disks.push(Disk {
                    path,
                    total,
                    used: total.saturating_sub(free),
                    available: free.min(total),
                });
            }
        }
    }
    if sample.disks.is_empty() {
        sample.errors.push("Disk unavailable.".into());
    }
    for interface in list("net").iter().take(MOST_INTERFACES) {
        if let (Some(name), Some(received), Some(sent)) = (
            interface["name"].as_str().and_then(|n| clean(n, 64)),
            number(&interface["rx"]),
            number(&interface["tx"]),
        ) {
            sample.network.push(Network {
                interface: name,
                received,
                sent,
                receive_errors: number(&interface["rxe"]).unwrap_or(0),
                receive_dropped: number(&interface["rxd"]).unwrap_or(0),
                send_errors: number(&interface["txe"]).unwrap_or(0),
                send_dropped: number(&interface["txd"]).unwrap_or(0),
                ..Network::default()
            });
        }
    }
    if sample.network.is_empty() {
        sample.errors.push("Network unavailable.".into());
    }
    let mut names: Vec<String> = list("users")
        .iter()
        .filter_map(|n| n.as_str().and_then(|n| clean(n, 64)))
        .take(64)
        .collect();
    names.sort();
    names.dedup();
    if !names.is_empty() {
        sample.users = Some(Users {
            sessions: names.len() as u64,
            names,
        });
    }
    // Windows has no run queue averages; the number of processes is still told.
    if let Some(count) = number(&told["count"]) {
        sample.load = Some(Load {
            processes: count,
            ..Load::default()
        });
    }
    let mut times = BTreeMap::new();
    for process in list("procs").iter().take(4000) {
        if let (Some(pid), Some(name), Some(kib)) = (
            number(&process["pid"]).and_then(|p| u32::try_from(p).ok()),
            process["name"].as_str().and_then(|n| clean(n, 128)),
            number(&process["kib"]),
        ) {
            times.insert(pid, number(&process["ms"]).unwrap_or(0));
            sample.processes.push(ProcessInfo {
                pid,
                name,
                state: String::new(),
                cpu_percent: None,
                memory_kib: kib,
                user: None,
                open_files: None,
            });
        }
    }
    Some((sample, cpu, times))
}

/// Gives each process its share of one processor since the last sample, from its processor time
/// so far in milliseconds, and keeps the busiest.
pub fn windows_processes(
    sample: &mut Sample,
    times: &BTreeMap<u32, u64>,
    before: &BTreeMap<u32, u64>,
    seconds: Option<f64>,
    follow: &[String],
) {
    for process in sample.processes.iter_mut() {
        process.cpu_percent = seconds.filter(|s| *s > 0.0).and_then(|seconds| {
            let spent = times
                .get(&process.pid)?
                .checked_sub(*before.get(&process.pid)?)?;
            Some(spent as f64 / 10.0 / seconds)
        });
    }
    let mut all = std::mem::take(&mut sample.processes);
    sample.followed = super::monitoring::follow(&all, follow);
    sample.processes = busiest(&mut all);
}
