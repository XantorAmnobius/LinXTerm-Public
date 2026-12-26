//! Where a server's disk space goes: `df` for the filesystem, `du` for the folders under a chosen
//! one on that filesystem only, and `find` for the largest files, run by the connected system
//! itself. A Windows server, whose paths start with a drive, measures it with PowerShell instead.
//! It only reads, a person starts it, it can be stopped, and what comes back is bounded.
use super::*;
use russh::ChannelMsg;

/// Folders a scan keeps, the largest first, and how deep below the chosen folder it looks.
pub const MOST_FOLDERS: usize = 4000;
pub const SCAN_DEPTH: u32 = 6;
/// Files listed as the largest.
pub const MOST_FILES: usize = 100;
/// What a scan may send back, and how long it may run.
const MOST_OUTPUT: usize = 4 * 1024 * 1024;
const LONGEST: Duration = Duration::from_secs(600);
/// Scans kept until fetched.
const MOST_KEPT: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Filesystem {
    pub name: String,
    pub mount: String,
    pub total_kib: u64,
    pub used_kib: u64,
    pub available_kib: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub path: String,
    pub kib: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LargeFile {
    pub path: String,
    pub bytes: u64,
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskScan {
    pub job_id: u64,
    pub root: String,
    pub filesystem: Filesystem,
    /// The largest folders first, the chosen folder among them.
    pub folders: Vec<Folder>,
    pub files: Vec<LargeFile>,
    /// Some folders could not be read, so their sizes are what could be.
    pub incomplete: bool,
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// du's exit status comes back as a line that sorts first, so that a folder it could not read is
/// known without writing anything on the server.
const STATUS_LINE: &str = "999999999999999999\tLXT-STATUS";

/// Run by `sh`, writing nothing. Each part ends with a line of its own.
pub fn script(path: &str) -> String {
    let p = quote(path);
    // The largest files, as bytes, a time and the path, separated by tabs: GNU find writes them
    // itself; BusyBox and the BSDs have no -printf, so their stat does, -c on BusyBox and GNU and -f
    // on the BSDs. Sizes over 2048 blocks of 512 bytes are over 1 MiB on every system.
    let files = format!(
        "if find / -maxdepth 0 -printf '' >/dev/null 2>&1; then find {p} -xdev -type f -size +2048 -printf '%s\\t%T@\\t%p\\n'; \
         elif stat -c '%s' / >/dev/null 2>&1; then find {p} -xdev -type f -size +2048 -exec stat -c '%s\t%Y\t%n' {{}} +; \
         else find {p} -xdev -type f -size +2048 -exec stat -f '%z\t%m\t%N' {{}} +; fi"
    );
    let inner = format!(
        "LC_ALL=C; export LC_ALL; df -kP -- {p} | tail -n 1; echo '--LXT--'; \
         {{ du -x -k -d {SCAN_DEPTH} -- {p} 2>/dev/null; printf '999999999999999999\\tLXT-STATUS %s\\n' $? >&2; }} 2>&1 | sort -rn | head -n {MOST_FOLDERS}; \
         echo '--LXT--'; \
         {{ {files}; }} 2>/dev/null | sort -rn | head -n {MOST_FILES}"
    );
    format!("sh -c {}", quote(&inner))
}

/// A Windows server's folder as its SFTP server shows it, `/C:/Users`, and as Windows names it,
/// `C:\\Users`; none for any other path.
pub fn windows_folder(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let bytes = rest.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    if bytes.len() > 2 && bytes[2] != b'/' {
        return None;
    }
    let mut windows = rest.replace('/', "\\");
    if windows.len() == 2 {
        windows.push('\\');
    }
    Some(windows)
}

/// The Windows scan, in PowerShell 5.1 or later, writing nothing and printing what [`script`]
/// prints, with paths as the SFTP server shows them. Folders are walked breadth first, each read
/// once; links, junctions and mounted volumes are not followed, as `du -x` would not. Sizes are of
/// the files' contents. Each path is cut where the folder's own path ends as Windows reports it
/// beside its contents, which may be longer than the path given: a short (8.3) name or a `.` in
/// it is written out in full.
pub fn windows_script(path: &str, windows: &str) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    format!(
        "$ErrorActionPreference='SilentlyContinue';$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
$r={r};$s={s};$v=New-Object IO.DriveInfo($r.Substring(0,1));\
$t=[uint64]($v.TotalSize/1024);$a=[uint64]($v.AvailableFreeSpace/1024);$u=$t-[uint64]($v.TotalFreeSpace/1024);\
\"$($v.Name.TrimEnd('\\')) $t $u $a $(if($t){{[int](100*$u/$t)}}else{{0}})% $($v.Name)\";'--LXT--';\
$p=New-Object Collections.Generic.List[string];$q=New-Object Collections.Generic.List[int];$l=New-Object Collections.Generic.List[int];$z=New-Object Collections.Generic.List[long];\
$f=New-Object Collections.Generic.List[object];$b=0;$k=-1;$p.Add($r);$q.Add(-1);$l.Add(0);$z.Add(0);$i=0;\
if(-not (Test-Path -LiteralPath $r -PathType Container)){{$b=1;$p.Clear()}};\
while($i -lt $p.Count){{$n=0;try{{$e=(New-Object IO.DirectoryInfo($p[$i])).GetFileSystemInfos()}}catch{{$b=1;$e=@()}};\
foreach($x in $e){{if($k -lt 0){{$k=$x.FullName.Substring(0,$x.FullName.Length-$x.Name.Length).TrimEnd('\\').Length}};if($x.Attributes -band 1024){{continue}};if($x -is [IO.DirectoryInfo]){{$p.Add($x.FullName);$q.Add($i);$l.Add($l[$i]+1);$z.Add(0)}}else{{$n+=$x.Length;if($x.Length -gt 1048576){{$f.Add($x)}}}}}};\
if($f.Count -gt 20000){{$g=@($f|Sort-Object Length -Descending|Select-Object -First {files});$f.Clear();$g|%{{$f.Add($_)}}}};$z[$i]+=$n;$i++}};\
for($j=$p.Count-1;$j -gt 0;$j--){{$z[$q[$j]]+=$z[$j]}};if($k -lt 0){{$k=$r.TrimEnd('\\').Length}};$o=$s.TrimEnd('/');\
\"999999999999999999`tLXT-STATUS $b\";\
@(0..($p.Count-1)|?{{$p.Count -and $l[$_] -le {depth}}}|Sort-Object {{$z[$_]}} -Descending|Select-Object -First {folders})|%{{\"$([uint64][math]::Ceiling($z[$_]/1024))`t$(if($_){{$o+$p[$_].Substring($k).Replace('\\','/')}}else{{$s}})\"}};'--LXT--';\
$f|Sort-Object Length -Descending|Select-Object -First {files}|%{{\"$($_.Length)`t$([long]($_.LastWriteTimeUtc-[datetime]'1970-01-01').TotalSeconds)`t$($o+$_.FullName.Substring($k).Replace('\\','/'))\"}}",
        r = quote(windows),
        s = quote(path),
        depth = SCAN_DEPTH,
        folders = MOST_FOLDERS,
        files = MOST_FILES,
    )
}

/// The command for a folder: PowerShell's on a Windows server, `sh`'s anywhere else.
pub fn command(path: &str) -> String {
    match windows_folder(path) {
        Some(windows) => {
            crate::monitoring_other::powershell_command(&windows_script(path, &windows))
        }
        None => script(path),
    }
}

/// Reads what the script printed.
pub fn parse(root: &str, text: &str) -> Result<(Filesystem, Vec<Folder>, Vec<LargeFile>, bool)> {
    let mut parts = text.splitn(3, "--LXT--");
    let df = parts.next().unwrap_or("").trim();
    let du = parts
        .next()
        .ok_or("The scan stopped before listing folders.")?;
    let files = parts.next().unwrap_or("");
    let mut incomplete = false;
    let fields: Vec<&str> = df.split_whitespace().collect();
    let filesystem = if fields.len() >= 6 {
        let number = |s: &str| s.parse::<u64>().unwrap_or(0);
        Filesystem {
            name: fields[0].into(),
            total_kib: number(fields[1]),
            used_kib: number(fields[2]),
            available_kib: number(fields[3]),
            mount: fields[5..].join(" "),
        }
    } else {
        Filesystem::default()
    };
    let mut folders = Vec::new();
    for line in du.lines() {
        if let Some(status) = line.strip_prefix(STATUS_LINE) {
            incomplete = status.trim() != "0";
            continue;
        }
        let Some((size, path)) = line.split_once('\t') else {
            continue;
        };
        let Ok(kib) = size.trim().parse::<u64>() else {
            continue;
        };
        if path.starts_with(root) || root == "/" {
            folders.push(Folder {
                path: path.to_string(),
                kib,
            });
        }
    }
    if folders.is_empty() {
        return Err(format!(
            "No sizes came back for {root}. The account may not be able to read it, or du is missing."
        ));
    }
    let mut large = Vec::new();
    for line in files.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(bytes), Some(when), Some(path)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Ok(bytes) = bytes.parse::<u64>() else {
            continue;
        };
        large.push(LargeFile {
            path: path.to_string(),
            bytes,
            modified: when.split('.').next().and_then(|s| s.parse().ok()),
        });
    }
    Ok((filesystem, folders, large, incomplete))
}

pub(super) async fn run(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
    path: &str,
) -> Result<()> {
    shared.update(|s| {
        s.job.message = format!("Measuring {path}…");
    });
    let mut channel = bounded(shared, handle.channel_open_session()).await?;
    bounded(shared, channel.exec(true, command(path))).await?;
    bounded(shared, channel.eof()).await?;
    let mut output = Vec::new();
    let started = std::time::Instant::now();
    let stopped = loop {
        tokio::select! { biased;
            _ = shared.cancelled() => break true,
            _ = tokio::time::sleep(LONGEST.saturating_sub(started.elapsed())) => {
                let _ = channel.close().await;
                return Err("The scan took more than ten minutes and was stopped. Measure a smaller folder.".into());
            }
            message = channel.wait() => match message {
                Some(ChannelMsg::Data { data }) => {
                    if output.len() + data.len() > MOST_OUTPUT {
                        let _ = channel.close().await;
                        return Err("The scan sent back too much. Measure a smaller folder.".into());
                    }
                    output.extend_from_slice(&data);
                }
                Some(ChannelMsg::Close) | None => break false,
                _ => {}
            },
        }
    };
    if stopped {
        let _ = channel.close().await;
        return Err("The scan was stopped.".into());
    }
    let text = String::from_utf8_lossy(&output);
    let (filesystem, folders, files, incomplete) = parse(path, &text)?;
    let mut inner = shared.inner.lock().unwrap();
    let job_id = inner.snapshot.job.id;
    if inner.disk_scans.len() >= MOST_KEPT {
        inner.disk_scans.remove(0);
    }
    inner.snapshot.job.message = format!("Measured {} folders.", folders.len());
    inner.disk_scans.push(Arc::new(DiskScan {
        job_id,
        root: path.to_string(),
        filesystem,
        folders,
        files,
        incomplete,
    }));
    Ok(())
}

/// An earlier scan of the same folder on the same system, for showing what grew.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earlier {
    /// Seconds since 1970.
    pub at: u64,
    pub folders: std::collections::BTreeMap<String, u64>,
}
/// Folders kept from each scan, and scans kept in all, so that the file stays small.
const REMEMBERED_FOLDERS: usize = 500;
const REMEMBERED_SCANS: usize = 30;
const REMEMBERED_FORMAT: &str = "linxterm-disk-scans";

/// Hands back the last scan remembered under `key` and remembers this one in its place.
pub fn remember(path: &std::path::Path, key: &str, scan: &DiskScan, now: u64) -> Option<Earlier> {
    let mut all: std::collections::BTreeMap<String, Earlier> = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter(|v| v["format"] == REMEMBERED_FORMAT)
        .and_then(|v| serde_json::from_value(v["scans"].clone()).ok())
        .unwrap_or_default();
    let previous = all.remove(key);
    all.insert(
        key.to_string(),
        Earlier {
            at: now,
            folders: scan
                .folders
                .iter()
                .take(REMEMBERED_FOLDERS)
                .map(|f| (f.path.clone(), f.kib))
                .collect(),
        },
    );
    while all.len() > REMEMBERED_SCANS {
        let oldest = all
            .iter()
            .min_by_key(|(_, e)| e.at)
            .map(|(k, _)| k.clone())
            .unwrap_or_default();
        all.remove(&oldest);
    }
    let text = serde_json::json!({"format":REMEMBERED_FORMAT,"scans":all}).to_string();
    let staged = path.with_extension("json.part");
    if std::fs::write(&staged, text).is_ok() {
        let _ = std::fs::rename(&staged, path);
    }
    previous
}

impl SftpConnection {
    /// The scan a finished `disk_usage` job made, while it is kept.
    pub fn disk_scan(&self, job: u64) -> Option<Arc<DiskScan>> {
        let inner = self.shared.inner.lock().unwrap();
        inner.disk_scans.iter().find(|s| s.job_id == job).cloned()
    }
    pub fn release_disk_scan(&self, job: u64) {
        self.shared
            .inner
            .lock()
            .unwrap()
            .disk_scans
            .retain(|s| s.job_id != job);
    }
}
