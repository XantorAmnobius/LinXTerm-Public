//! Read-only collection on the session's existing SFTP channel. No terminal input.
use super::*;
use crate::monitoring::{self, Baseline, Disk, Sample};
use crate::monitoring_other::{self as other, System};
use russh_sftp::protocol::OpenFlags;

async fn text(raw: &RawSftpSession, shared: &Shared, path: &str) -> Result<String> {
    String::from_utf8(contents(raw, shared, path).await?).map_err(|_| "Metric is not UTF-8.".into())
}

async fn contents(raw: &RawSftpSession, shared: &Shared, path: &str) -> Result<Vec<u8>> {
    let handle = bounded(
        shared,
        raw.open(path, OpenFlags::READ, FileAttributes::empty()),
    )
    .await?
    .handle;
    let result = async {
        let mut bytes = Vec::new();
        loop {
            let data = tokio::select! {
                _=shared.cancelled()=>return Err("Collection cancelled.".into()),
                data=raw.read(handle.clone(),bytes.len() as u64,8192)=>data,
            };
            match data {
                Ok(data) if !data.data.is_empty() => {
                    if bytes.len() + data.data.len() > 65536 {
                        return Err("Metric exceeds 64 KiB.".into());
                    }
                    bytes.extend_from_slice(&data.data);
                }
                Ok(_) => break,
                Err(russh_sftp::client::error::Error::Status(s))
                    if s.status_code == StatusCode::Eof =>
                {
                    break
                }
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(bytes)
    }
    .await;
    let _ = tokio::time::timeout(Duration::from_millis(200), raw.close(handle.clone())).await;
    result
}

/// What a fixed command prints on the connected system, bounded in size; the caller bounds the time.
async fn output(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
    command: &str,
) -> Result<String> {
    let mut channel = bounded(shared, handle.channel_open_session()).await?;
    bounded(shared, channel.exec(true, command)).await?;
    let _ = channel.eof().await;
    let mut bytes = Vec::new();
    loop {
        tokio::select! {
            _ = shared.cancelled() => {
                let _ = channel.close().await;
                return Err("Collection cancelled.".into());
            }
            message = channel.wait() => match message {
                Some(russh::ChannelMsg::Data { data }) => {
                    if bytes.len() + data.len() > 512 * 1024 {
                        let _ = channel.close().await;
                        return Err("The system sent back too much.".into());
                    }
                    bytes.extend_from_slice(&data);
                }
                Some(russh::ChannelMsg::Close) | None => break,
                _ => {}
            },
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Asked once of a system that has no /proc: a BSD names itself, and Windows answers its own
/// sample command.
pub(super) async fn identify(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
) -> System {
    if let Ok(name) = output(handle, shared, other::IDENTIFY).await {
        if other::bsd_named(&name) {
            return System::Bsd;
        }
        if !name.trim().is_empty() {
            // Another system with a Bourne shell: left as /proc showed it.
            return System::Other;
        }
    }
    match output(handle, shared, &other::windows_command(false)).await {
        Ok(text) if other::windows_sample(&text, 0).is_some() => System::Windows,
        _ => System::Other,
    }
}

/// What a sample by command keeps from the one before: each process's processor time, and when.
#[derive(Default)]
pub(super) struct ByCommand {
    times: std::collections::BTreeMap<u32, u64>,
    at: Option<std::time::Instant>,
}

/// One sample of a BSD or of Windows, by its one read-only command.
pub(super) async fn collect_by_command(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
    baseline: &mut Baseline,
    state: &mut ByCommand,
    system: System,
    processes: bool,
) -> Result<Sample> {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let now = std::time::Instant::now();
    match system {
        System::Bsd => {
            let wanted = processes || !baseline.follow.is_empty();
            let text = output(handle, shared, &other::bsd_command(wanted)).await?;
            let (mut sample, cpu) = other::bsd_sample_following(&text, unix, &baseline.follow);
            sample.cpu_percent = baseline.rates(cpu, &mut sample.network, now);
            if !processes {
                sample.processes.clear();
            }
            Ok(sample)
        }
        System::Windows => {
            let wanted = processes || !baseline.follow.is_empty();
            let text = output(handle, shared, &other::windows_command(wanted)).await?;
            let mut sample = windows(&text, unix, now, baseline, state)?;
            if !processes {
                sample.processes.clear();
            }
            Ok(sample)
        }
        _ => Err("This system is read through /proc.".into()),
    }
}

/// A Windows sample from its JSON, with the rates since the one before.
fn windows(
    text: &str,
    unix: u64,
    now: std::time::Instant,
    baseline: &mut Baseline,
    state: &mut ByCommand,
) -> Result<Sample> {
    let (mut sample, cpu, times) =
        other::windows_sample(text, unix).ok_or("The system did not answer.")?;
    sample.cpu_percent = baseline.rates(cpu, &mut sample.network, now);
    let seconds = state.at.map(|at| now.duration_since(at).as_secs_f64());
    other::windows_processes(&mut sample, &times, &state.times, seconds, &baseline.follow);
    state.times = times;
    state.at = Some(now);
    Ok(sample)
}

/// One sample of the Windows computer behind an RDP tab, from the file helper running there.
pub(super) async fn collect_helper(
    raw: &RawSftpSession,
    shared: &Shared,
    baseline: &mut Baseline,
    state: &mut ByCommand,
    processes: bool,
) -> Result<Sample> {
    let request = if processes || !baseline.follow.is_empty() {
        r#"{"processes":true}"#
    } else {
        "{}"
    };
    let mut data = (request.len() as u32).to_be_bytes().to_vec();
    data.extend_from_slice(request.as_bytes());
    let text = match bounded(
        shared,
        raw.extended(linxterm_files::MONITOR_EXTENSION, data),
    )
    .await?
    {
        russh_sftp::protocol::Packet::ExtendedReply(reply) => reply
            .data
            .get(4..)
            .and_then(|bytes| String::from_utf8(bytes.to_vec()).ok())
            .ok_or("The file helper answered oddly.")?,
        russh_sftp::protocol::Packet::Status(s) => return Err(s.error_message),
        _ => return Err("The file helper answered oddly.".into()),
    };
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut sample = windows(&text, unix, std::time::Instant::now(), baseline, state)?;
    if !processes {
        sample.processes.clear();
    }
    Ok(sample)
}

pub(super) async fn collect(
    raw: &RawSftpSession,
    shared: &Shared,
    baseline: &mut Baseline,
    statvfs: bool,
    processes: bool,
) -> Sample {
    let mut sample = Sample {
        sampled_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        ..Default::default()
    };
    let stat = text(raw, shared, "/proc/stat").await.ok();
    let cpu = stat.as_deref().and_then(monitoring::cpu);
    sample.cores = stat.as_deref().and_then(monitoring::cores);
    if cpu.is_none() {
        sample
            .errors
            .push("CPU unavailable (Linux /proc required).".into());
    }
    sample.memory = text(raw, shared, "/proc/meminfo")
        .await
        .ok()
        .and_then(|t| monitoring::memory(&t));
    if sample.memory.is_none() {
        sample.errors.push("RAM unavailable.".into());
    }
    match text(raw, shared, "/proc/net/dev")
        .await
        .ok()
        .and_then(|t| monitoring::network(&t))
    {
        Some(n) => sample.network = n,
        None => sample.errors.push("Network unavailable.".into()),
    }
    sample.uptime_seconds = text(raw, shared, "/proc/uptime")
        .await
        .ok()
        .and_then(|t| monitoring::uptime(&t));
    if sample.uptime_seconds.is_none() {
        sample.errors.push("Uptime unavailable.".into());
    }
    sample.hostname = text(raw, shared, "/proc/sys/kernel/hostname")
        .await
        .ok()
        .map(|t| {
            t.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(256)
                .collect()
        })
        .filter(|s: &String| !s.is_empty());
    sample.load = text(raw, shared, "/proc/loadavg")
        .await
        .ok()
        .and_then(|t| monitoring::load(&t));
    if sample.load.is_none() {
        sample.errors.push("Load unavailable.".into());
    }
    sample.os_name = text(raw, shared, "/etc/os-release")
        .await
        .ok()
        .and_then(|t| monitoring::os_name(&t));
    sample.kernel = text(raw, shared, "/proc/sys/kernel/osrelease")
        .await
        .ok()
        .and_then(|t| monitoring::plain(&t, 128));
    sample.open_files = text(raw, shared, "/proc/sys/fs/file-nr")
        .await
        .ok()
        .and_then(|t| monitoring::open_files(&t));
    // Login records are binary; systems without them simply show no users.
    sample.users = match contents(raw, shared, "/run/utmp").await {
        Ok(bytes) => Some(bytes),
        Err(_) => contents(raw, shared, "/var/run/utmp").await.ok(),
    }
    .and_then(|bytes| monitoring::users(&bytes));
    // The kernel numbers its thermal zones from zero; the first missing one ends the list.
    for zone in 0..8 {
        let folder = format!("/sys/class/thermal/thermal_zone{zone}");
        let Some(celsius) = text(raw, shared, &format!("{folder}/temp"))
            .await
            .ok()
            .and_then(|t| monitoring::temperature(&t))
        else {
            break;
        };
        let name = text(raw, shared, &format!("{folder}/type"))
            .await
            .ok()
            .and_then(|t| monitoring::plain(&t, 64))
            .unwrap_or_else(|| format!("zone {zone}"));
        sample
            .temperatures
            .push(monitoring::Temperature { name, celsius });
    }
    // Every local filesystem, never a network one: a statvfs on a hung NFS mount would wait. The
    // network ones are listed instead.
    let mounts = text(raw, shared, "/proc/mounts").await.unwrap_or_default();
    sample.network_mounts = monitoring::network_mounts(&mounts);
    if statvfs {
        for path in monitoring::local_mounts(&mounts) {
            if let Ok(d) = bounded(shared, raw.statvfs(&path)).await {
                if let (Some(total), Some(used), Some(available)) = (
                    d.blocks.checked_mul(d.fragment_size),
                    d.blocks
                        .checked_sub(d.blocks_free)
                        .and_then(|v| v.checked_mul(d.fragment_size)),
                    d.blocks_avail.checked_mul(d.fragment_size),
                ) {
                    sample.disks.push(Disk {
                        path,
                        total,
                        used,
                        available,
                    });
                }
            }
        }
    }
    if sample.disks.is_empty() {
        sample.errors.push(
            "Disk unavailable (local filesystems and the statvfs extension required).".into(),
        );
    }
    sample.cpu_percent = baseline.rates(cpu, &mut sample.network, std::time::Instant::now());
    if processes || !baseline.follow.is_empty() {
        let (shown, followed) = top_processes(
            raw,
            shared,
            baseline,
            cpu.map(|c| c.0),
            sample.cores.unwrap_or(1),
            processes,
        )
        .await;
        sample.processes = shown;
        sample.followed = followed;
    }
    sample
}

/// Processes to read at most, and to show from each ranking.
const MOST_PROCESSES: usize = 600;
const SHOWN_PROCESSES: usize = 15;

/// The busiest processes: every /proc/<pid>/stat up to the limit, then the owner and open files of
/// those shown.
async fn top_processes(
    raw: &RawSftpSession,
    shared: &Shared,
    baseline: &mut Baseline,
    total: Option<u64>,
    cores: u32,
    shown: bool,
) -> (Vec<monitoring::ProcessInfo>, Vec<monitoring::Followed>) {
    let Ok(handle) = bounded(shared, raw.opendir("/proc".to_string()))
        .await
        .map(|h| h.handle)
    else {
        return (Vec::new(), Vec::new());
    };
    let mut pids = Vec::new();
    while pids.len() < MOST_PROCESSES {
        let page =
            tokio::select! {_=shared.cancelled()=>break, page=raw.readdir(handle.clone())=>page};
        match page {
            Ok(page) if !page.files.is_empty() => {
                pids.extend(
                    page.files
                        .iter()
                        .filter_map(|f| f.filename.parse::<u32>().ok()),
                );
            }
            _ => break,
        }
    }
    let _ = tokio::time::timeout(Duration::from_millis(200), raw.close(handle)).await;
    pids.truncate(MOST_PROCESSES);
    let mut stats = Vec::new();
    for pid in pids {
        if let Some((name, state, ticks, rss)) = text(raw, shared, &format!("/proc/{pid}/stat"))
            .await
            .ok()
            .as_deref()
            .and_then(monitoring::process_stat)
        {
            stats.push((pid, name, state, ticks, rss));
        }
    }
    // Pages are 4 KiB on the systems LinXTerm reads this way.
    let (mut chosen, followed) = baseline.processes(stats, total, cores, 4, SHOWN_PROCESSES);
    // Only a window showing them needs each one's owner and open files.
    if !shown {
        return (Vec::new(), followed);
    }
    let names = text(raw, shared, "/etc/passwd")
        .await
        .map(|t| monitoring::account_names(&t))
        .unwrap_or_default();
    for process in &mut chosen {
        process.user = text(raw, shared, &format!("/proc/{}/status", process.pid))
            .await
            .ok()
            .as_deref()
            .and_then(monitoring::process_uid)
            .map(|uid| names.get(&uid).cloned().unwrap_or_else(|| uid.to_string()));
        process.open_files = count(raw, shared, &format!("/proc/{}/fd", process.pid)).await;
    }
    (chosen, followed)
}

/// Entries in a folder, without "." and "..", or none where it cannot be read.
async fn count(raw: &RawSftpSession, shared: &Shared, path: &str) -> Option<u32> {
    let handle = bounded(shared, raw.opendir(path.to_string()))
        .await
        .ok()?
        .handle;
    let mut entries = 0u32;
    for _ in 0..64 {
        match raw.readdir(handle.clone()).await {
            Ok(page) if !page.files.is_empty() => {
                entries += page
                    .files
                    .iter()
                    .filter(|f| f.filename != "." && f.filename != "..")
                    .count() as u32;
            }
            _ => break,
        }
    }
    let _ = tokio::time::timeout(Duration::from_millis(200), raw.close(handle)).await;
    Some(entries)
}
