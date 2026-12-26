//! Windows only: ties this process's ConPTY console hosts to its lifetime.
//!
//! A process ending while a pseudo console is starting or closing can leave a headless
//! `conhost.exe` with no owner, spinning a CPU core until something kills it. Closing a terminal
//! waits for the console, but that cannot help on a crash or an abrupt exit. Only the console
//! hosts join the job: programs started from a terminal are not affected, so a window opened
//! from a shell still outlives LinXTerm.

/// Call after creating a pseudo console. Failure leaves today's behavior, so it is not an error.
#[cfg(windows)]
pub(crate) fn contain_console_hosts() {
    use std::{mem::size_of, ptr::null, sync::OnceLock};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Threading::{GetCurrentProcessId, OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
        },
    };
    // Deliberately never closed and not inheritable: Windows closes it when this process ends,
    // however it ends, and no child can keep the job alive.
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return 0;
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if set == 0 {
            CloseHandle(job);
            return 0;
        }
        job as usize
    });
    if job == 0 {
        return;
    }
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return;
        }
        let this_process = GetCurrentProcessId();
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            if entry.th32ParentProcessID == this_process && is_console_host(&entry.szExeFile) {
                let host = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_TERMINATE,
                    0,
                    entry.th32ProcessID,
                );
                if !host.is_null() {
                    // Assigning a host that is already in this job again is harmless.
                    AssignProcessToJobObject(job as _, host);
                    CloseHandle(host);
                }
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
}
#[cfg(not(windows))]
pub(crate) fn contain_console_hosts() {}

#[cfg(windows)]
fn is_console_host(name: &[u16]) -> bool {
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("conhost.exe")
}
