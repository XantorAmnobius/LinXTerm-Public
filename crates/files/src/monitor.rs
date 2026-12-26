//! What the remote computer is doing, for LinXTerm's monitoring strip in an RDP tab: processor,
//! memory, disks, network and, when asked, processes. Read with Windows' own calls, by the user
//! the helper runs as; nothing is started or changed.
//!
//! The answer is one JSON object, with the names LinXTerm's reader for Windows expects.

/// One sample, as JSON text.
#[cfg(windows)]
pub fn sample(processes: bool) -> String {
    windows::sample(processes).to_string()
}

#[cfg(not(windows))]
pub fn sample(_: bool) -> String {
    "{}".into()
}

#[cfg(windows)]
mod windows {
    use serde_json::{json, Value};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::SystemInformation::{
        GetSystemInfo, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const DRIVE_FIXED: u32 = 3;
    /// Processes read at most.
    const MOST_PROCESSES: usize = 2000;

    fn time(value: &FILETIME) -> u64 {
        (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime)
    }

    fn wide(text: &[u16]) -> String {
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..end])
    }

    /// Windows' name and version from where Windows keeps them, since the calls for a version
    /// answer for the program's manifest, not for the system.
    fn system() -> (Option<String>, Option<String>) {
        let read = |name: &str| -> Option<String> {
            use std::os::windows::process::CommandExt;
            let output = std::process::Command::new("reg")
                // Without a console window of its own flashing up on the desktop.
                .creation_flags(0x0800_0000)
                .args([
                    "query",
                    r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                    "/v",
                    name,
                ])
                .output()
                .ok()?;
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            let line = text.lines().find(|l| l.trim_start().starts_with(name))?;
            line.split("REG_SZ")
                .nth(1)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let build = read("CurrentBuild");
        let name = read("ProductName").map(|name| {
            // Windows 11 still calls itself Windows 10 there.
            match build.as_deref().and_then(|b| b.parse::<u32>().ok()) {
                Some(number) if number >= 22000 => name.replace("Windows 10", "Windows 11"),
                _ => name,
            }
        });
        (name, build.map(|b| format!("10.0.{b}")))
    }

    pub fn sample(processes: bool) -> Value {
        let mut told = json!({});
        told["host"] = json!(std::env::var("COMPUTERNAME").unwrap_or_default());
        // Asked once: the name of the system does not change while the helper runs.
        static SYSTEM: std::sync::OnceLock<(Option<String>, Option<String>)> =
            std::sync::OnceLock::new();
        let (os, kernel) = SYSTEM.get_or_init(system);
        told["os"] = json!(os);
        told["kernel"] = json!(kernel);
        // SAFETY: plain reads into values of this function; each call is given a value of the
        // size it documents.
        unsafe {
            let mut info: SYSTEM_INFO = std::mem::zeroed();
            GetSystemInfo(&mut info);
            told["cores"] = json!(info.dwNumberOfProcessors);
            let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) =
                (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                // The kernel's time counts the idle time in.
                told["clock"] = json!(time(&kernel) + time(&user));
                told["idle"] = json!(time(&idle));
            }
            let mut memory: MEMORYSTATUSEX = std::mem::zeroed();
            memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut memory) != 0 {
                told["total"] = json!(memory.ullTotalPhys);
                told["free"] = json!(memory.ullAvailPhys);
                // The commit limit is the memory and the page files together.
                let pages = memory.ullTotalPageFile.saturating_sub(memory.ullTotalPhys);
                let committed = memory
                    .ullTotalPageFile
                    .saturating_sub(memory.ullAvailPageFile);
                let in_memory = memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys);
                told["swap_total"] = json!(pages);
                told["swap_used"] = json!(committed.saturating_sub(in_memory).min(pages));
            }
            told["uptime"] = json!(GetTickCount64() as f64 / 1000.0);
            let mut disks = Vec::new();
            let drives = GetLogicalDrives();
            for letter in 0..26u32 {
                if drives & (1 << letter) == 0 {
                    continue;
                }
                let root: Vec<u16> = format!("{}:\\", (b'A' + letter as u8) as char)
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                if GetDriveTypeW(root.as_ptr()) != DRIVE_FIXED {
                    continue;
                }
                let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
                if GetDiskFreeSpaceExW(root.as_ptr(), &mut available, &mut total, &mut free) != 0 {
                    disks.push(json!({"path":format!("{}:", (b'A' + letter as u8) as char),"total":total,"free":available}));
                }
            }
            told["disks"] = json!(disks);
            let mut network = Vec::new();
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table) == 0 && !table.is_null() {
                let rows = std::slice::from_raw_parts(
                    (*table).Table.as_ptr(),
                    (*table).NumEntries as usize,
                );
                for row in rows {
                    // Real adapters that are up: not the loopback, and not the filter and
                    // scheduler layers Windows lists over each of them with the same counters.
                    let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                    if !hardware || row.OperStatus != 1 || row.Type == 24 {
                        continue;
                    }
                    network.push(json!({"name":wide(&row.Alias),"rx":row.InOctets,"tx":row.OutOctets,
                        "rxe":row.InErrors,"rxd":row.InDiscards,"txe":row.OutErrors,"txd":row.OutDiscards}));
                }
                FreeMibTable(table.cast());
            }
            told["net"] = json!(network);
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut count = 0u32;
            let mut list = Vec::new();
            if snapshot != INVALID_HANDLE_VALUE {
                let mut entry: PROCESSENTRY32W = std::mem::zeroed();
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                let mut more = Process32FirstW(snapshot, &mut entry) != 0;
                while more {
                    count += 1;
                    if processes && list.len() < MOST_PROCESSES && entry.th32ProcessID != 0 {
                        let handle =
                            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                        if !handle.is_null() {
                            let (mut made, mut ended, mut kernel, mut user): (
                                FILETIME,
                                FILETIME,
                                FILETIME,
                                FILETIME,
                            ) = (
                                std::mem::zeroed(),
                                std::mem::zeroed(),
                                std::mem::zeroed(),
                                std::mem::zeroed(),
                            );
                            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                            counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                            let timed = GetProcessTimes(
                                handle,
                                &mut made,
                                &mut ended,
                                &mut kernel,
                                &mut user,
                            ) != 0;
                            let sized =
                                K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) != 0;
                            CloseHandle(handle);
                            if timed && sized {
                                list.push(json!({"pid":entry.th32ProcessID,"name":wide(&entry.szExeFile),
                                    "ms":(time(&kernel) + time(&user)) / 10_000,"kib":counters.WorkingSetSize as u64 / 1024}));
                            }
                        }
                    }
                    more = Process32NextW(snapshot, &mut entry) != 0;
                }
                CloseHandle(snapshot);
            }
            told["count"] = json!(count);
            told["procs"] = json!(list);
        }
        told["users"] = json!([std::env::var("USERNAME").unwrap_or_default()]);
        told
    }
}
