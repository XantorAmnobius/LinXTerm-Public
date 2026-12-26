//! What a crash leaves in a trace: a Rust panic's message and where, and for a crash
//! in native code (Qt, FreeRDP, a driver) the exception or signal and the module it happened in,
//! by name and offset. Nothing of the program's memory is written: a crash dump would hold what the
//! person was doing. The native handlers write with what is safe at that moment, into the trace
//! file already open, and then let the crash go on as it would have.
use std::sync::atomic::{AtomicI64, Ordering};

/// The open trace file's handle or descriptor, or -1.
pub(super) static FILE: AtomicI64 = AtomicI64::new(-1);

/// Records panics into the trace, then lets the usual report follow.
pub fn install_panic_hook() {
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if super::enabled() {
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            // Where in LinXTerm's source, without the folders it was built in.
            let place = info.location().map(|l| {
                let file: Vec<&str> = l.file().rsplit(['/', '\\']).take(2).collect();
                format!(
                    "{}:{}",
                    file.into_iter().rev().collect::<Vec<_>>().join("/"),
                    l.line()
                )
            });
            let frames: Vec<String> = std::backtrace::Backtrace::force_capture()
                .to_string()
                .lines()
                .filter(|l| !l.trim_start().starts_with("at "))
                .take(40)
                .map(|l| l.trim().to_string())
                .collect();
            super::try_event(
                "crash",
                "panic",
                serde_json::json!({"message":message,"place":place,
                    "thread":std::thread::current().name().unwrap_or("unnamed"),"frames":frames}),
            );
        }
        earlier(info);
    }));
}

/// Writes a line without allocating, as a crashing process can.
struct Line {
    bytes: [u8; 512],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            bytes: [0; 512],
            len: 0,
        }
    }
    fn text(&mut self, text: &[u8]) {
        for &b in text {
            if self.len < self.bytes.len() - 2 {
                // Only plain characters, so the line stays valid JSON.
                self.bytes[self.len] = if b == b'"' || b == b'\\' || !(0x20..0x7f).contains(&b) {
                    b'?'
                } else {
                    b
                };
                self.len += 1;
            }
        }
    }
    fn raw(&mut self, text: &[u8]) {
        for &b in text {
            if self.len < self.bytes.len() - 2 {
                self.bytes[self.len] = b;
                self.len += 1;
            }
        }
    }
    fn hex(&mut self, value: u64) {
        let mut digits = [0u8; 16];
        let mut n = value;
        let mut count = 0;
        loop {
            digits[count] = b"0123456789abcdef"[(n & 0xf) as usize];
            n >>= 4;
            count += 1;
            if n == 0 {
                break;
            }
        }
        self.raw(b"0x");
        while count > 0 {
            count -= 1;
            self.raw(&digits[count..count + 1]);
        }
    }
    fn finish(&mut self) -> &[u8] {
        self.raw(b"}\n");
        &self.bytes[..self.len]
    }
}

/// The module's file name only: its folder could name the person.
fn file_name(path: &[u8]) -> &[u8] {
    let start = path
        .iter()
        .rposition(|&b| b == b'/' || b == b'\\')
        .map_or(0, |i| i + 1);
    &path[start..]
}

#[cfg(windows)]
mod native {
    use super::{file_name, Line, FILE};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::WriteFile;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameA, GetModuleHandleExA, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    static mut EARLIER: LPTOP_LEVEL_EXCEPTION_FILTER = None;

    unsafe extern "system" fn on_exception(info: *const EXCEPTION_POINTERS) -> i32 {
        let handle = FILE.load(Ordering::SeqCst);
        if handle >= 0 && !info.is_null() && !(*info).ExceptionRecord.is_null() {
            let record = &*(*info).ExceptionRecord;
            let address = record.ExceptionAddress as usize;
            let mut line = Line::new();
            line.raw(b"{\"c\":\"crash\",\"e\":\"exception\",\"p\":\"");
            line.raw(super::super::process_name().as_bytes());
            line.raw(b"\",\"f\":{\"code\":\"");
            line.hex(u64::from(record.ExceptionCode as u32));
            line.raw(b"\"");
            let mut module = std::ptr::null_mut();
            if GetModuleHandleExA(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                address as *const u8,
                &mut module,
            ) != 0
            {
                let mut path = [0u8; 520];
                let len = GetModuleFileNameA(module, path.as_mut_ptr(), path.len() as u32) as usize;
                line.raw(b",\"module\":\"");
                line.text(file_name(&path[..len.min(path.len())]));
                line.raw(b"\",\"offset\":\"");
                line.hex(address.wrapping_sub(module as usize) as u64);
                line.raw(b"\"");
            }
            line.raw(b"}");
            let bytes = line.finish();
            let mut written = 0;
            WriteFile(
                handle as HANDLE,
                bytes.as_ptr(),
                bytes.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            );
        }
        match std::ptr::addr_of!(EARLIER).read() {
            Some(earlier) => earlier(info),
            // Let Windows go on as it would have.
            None => 0,
        }
    }

    pub fn install() {
        unsafe {
            let earlier = SetUnhandledExceptionFilter(Some(on_exception));
            std::ptr::addr_of_mut!(EARLIER).write(earlier);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native {
    use super::{file_name, Line, FILE};
    use std::sync::atomic::Ordering;

    const SIGNALS: [libc::c_int; 5] = [
        libc::SIGSEGV,
        libc::SIGBUS,
        libc::SIGILL,
        libc::SIGFPE,
        libc::SIGABRT,
    ];
    static mut EARLIER: [Option<libc::sigaction>; 5] = [None; 5];

    extern "C" fn on_signal(
        signal: libc::c_int,
        info: *mut libc::siginfo_t,
        context: *mut libc::c_void,
    ) {
        let fd = FILE.load(Ordering::SeqCst);
        unsafe {
            if fd >= 0 {
                let mut line = Line::new();
                line.raw(b"{\"c\":\"crash\",\"e\":\"signal\",\"p\":\"");
                line.raw(super::super::process_name().as_bytes());
                line.raw(b"\",\"f\":{\"signal\":\"");
                line.hex(signal as u64);
                line.raw(b"\"");
                #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
                let at = if context.is_null() {
                    0usize
                } else {
                    (*(context as *const libc::ucontext_t)).uc_mcontext.gregs
                        [libc::REG_RIP as usize] as usize
                };
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                let at = {
                    let context = context as *const libc::ucontext_t;
                    if context.is_null() || (*context).uc_mcontext.is_null() {
                        0usize
                    } else {
                        (*(*context).uc_mcontext).__ss.__pc as usize
                    }
                };
                #[cfg(not(any(
                    all(target_os = "linux", target_arch = "x86_64"),
                    all(target_os = "macos", target_arch = "aarch64")
                )))]
                let at = {
                    let _ = context;
                    if info.is_null() {
                        0usize
                    } else {
                        (*info).si_addr() as usize
                    }
                };
                let _ = info;
                let mut found: libc::Dl_info = std::mem::zeroed();
                if at != 0
                    && libc::dladdr(at as *const libc::c_void, &mut found) != 0
                    && !found.dli_fname.is_null()
                {
                    let mut own = [0u8; 512];
                    let mut name = std::ffi::CStr::from_ptr(found.dli_fname).to_bytes();
                    // On Linux the program itself has no name of its own here: it is /proc/self/exe.
                    if name.is_empty() {
                        let len = libc::readlink(
                            c"/proc/self/exe".as_ptr(),
                            own.as_mut_ptr().cast(),
                            own.len(),
                        );
                        if len > 0 {
                            name = &own[..len as usize];
                        }
                    }
                    line.raw(b",\"module\":\"");
                    line.text(file_name(name));
                    line.raw(b"\",\"offset\":\"");
                    line.hex(at.wrapping_sub(found.dli_fbase as usize) as u64);
                    line.raw(b"\"");
                }
                line.raw(b"}");
                let bytes = line.finish();
                libc::write(fd as libc::c_int, bytes.as_ptr().cast(), bytes.len());
            }
            // The earlier handler, or the system's, takes the signal again as it returns.
            if let Some(i) = SIGNALS.iter().position(|&s| s == signal) {
                let earlier = std::ptr::addr_of!(EARLIER[i]).read();
                match earlier {
                    Some(action) => {
                        libc::sigaction(signal, &action, std::ptr::null_mut());
                    }
                    None => {
                        libc::signal(signal, libc::SIG_DFL);
                    }
                }
            }
            if signal == libc::SIGABRT || signal == libc::SIGFPE {
                libc::raise(signal);
            }
        }
    }

    pub fn install() {
        unsafe {
            for (i, &signal) in SIGNALS.iter().enumerate() {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as *const () as usize;
                action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut action.sa_mask);
                let mut earlier: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, &action, &mut earlier) == 0 {
                    std::ptr::addr_of_mut!(EARLIER[i]).write(Some(earlier));
                }
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    pub fn install() {}
}

/// For LinXTerm's own crash check: Windows shows no error box, which would wait for a person.
pub fn without_error_box() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
        };
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    }
}

/// Native crashes are written into the trace once one is recording.
pub fn install_crash_handler() {
    native::install();
}

pub(super) fn set_file(file: Option<&std::fs::File>) {
    let value = match file {
        #[cfg(windows)]
        Some(file) => {
            use std::os::windows::io::AsRawHandle;
            file.as_raw_handle() as i64
        }
        #[cfg(unix)]
        Some(file) => {
            use std::os::unix::io::AsRawFd;
            i64::from(file.as_raw_fd())
        }
        #[cfg(not(any(windows, unix)))]
        Some(_) => -1,
        None => -1,
    };
    FILE.store(value, Ordering::SeqCst);
}
