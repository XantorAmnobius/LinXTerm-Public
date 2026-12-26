//! `linxterm-files.exe`: run on the remote computer, inside an RDP session from LinXTerm, to let
//! LinXTerm's file panel reach this user's files, type text there, and read and use the controls of
//! its windows by name (see `controls`). It opens no network port, installs nothing and
//! writes nothing of its own; it ends when LinXTerm closes the file session or the RDP connection.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("The LinXTerm file helper runs on the Windows computer you reach with RDP.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    if let Err(message) = windows::run() {
        windows::tell(&message);
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod windows {
    use linxterm_files::link::{Endpoint, Role};
    use linxterm_files::server::Files;
    use std::sync::{mpsc, Arc, Mutex};
    use windows_sys::Win32::Foundation::{
        GetLastError, ERROR_IO_PENDING, ERROR_MORE_DATA, HANDLE, WAIT_FAILED, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSConnectState, WTSDisconnected, WTSFreeMemory, WTSQuerySessionInformationW,
        WTSVirtualChannelClose, WTSVirtualChannelOpen, WTSVirtualChannelQuery,
        WTSVirtualFileHandle, WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SESSION,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects,
    };
    use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};

    struct Channel(HANDLE);
    unsafe impl Send for Channel {}
    unsafe impl Sync for Channel {}

    pub fn tell(message: &str) {
        let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
        let title: Vec<u16> = "LinXTerm file helper".encode_utf16().chain([0]).collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING,
            )
        };
    }

    /// Only when LINXTERM_FILES_HELPER_LOG names a file: the latest events, by size, kept in
    /// memory and written out once a second, so that logging cannot slow the channel.
    static EVENTS: Mutex<std::collections::VecDeque<String>> =
        Mutex::new(std::collections::VecDeque::new());
    fn log(text: &str) {
        if std::env::var_os("LINXTERM_FILES_HELPER_LOG").is_none() {
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let mut events = EVENTS.lock().unwrap();
        events.push_back(format!("{stamp} {text}"));
        if events.len() > 200 {
            events.pop_front();
        }
    }
    fn write_log() {
        if let Some(path) = std::env::var_os("LINXTERM_FILES_HELPER_LOG") {
            let text: String = EVENTS
                .lock()
                .unwrap()
                .iter()
                .map(|e| {
                    format!(
                        "{e}
"
                    )
                })
                .collect();
            let _ = std::fs::write(path, text);
        }
    }

    /// The channel's file handle, for overlapped I/O. It belongs to the channel, which closes it.
    fn file_handle(channel: HANDLE) -> Result<HANDLE, String> {
        let mut buffer: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut length = 0u32;
        let ok = unsafe {
            WTSVirtualChannelQuery(channel, WTSVirtualFileHandle, &mut buffer, &mut length)
        };
        if ok == 0 || buffer.is_null() || (length as usize) < std::mem::size_of::<HANDLE>() {
            return Err(format!(
                "LinXTerm's file channel could not be used: {}",
                std::io::Error::last_os_error()
            ));
        }
        let file = unsafe { *(buffer as *const HANDLE) };
        unsafe { WTSFreeMemory(buffer) };
        Ok(file)
    }

    fn event(manual: bool) -> Result<HANDLE, String> {
        let event = unsafe { CreateEventW(std::ptr::null(), manual as i32, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(event)
    }

    /// How long this session may have no client before the helper ends.
    const UNATTENDED_SECONDS: u32 = 10;

    /// Whether a client is connected to this session. A channel opened with WTSVirtualChannelOpen
    /// stays open while its session has none, so a LinXTerm that went away without saying so (it
    /// stopped, or its connection was lost) would otherwise leave the helper waiting for ever.
    fn client_connected() -> bool {
        let mut buffer: *mut u16 = std::ptr::null_mut();
        let mut size = 0u32;
        let ok = unsafe {
            WTSQuerySessionInformationW(
                std::ptr::null_mut(),
                WTS_CURRENT_SESSION,
                WTSConnectState,
                &mut buffer,
                &mut size,
            )
        };
        if ok == 0 || buffer.is_null() {
            // Not known: keep serving rather than end a working helper.
            return true;
        }
        let state = if size as usize >= std::mem::size_of::<WTS_CONNECTSTATE_CLASS>() {
            unsafe { *(buffer as *const WTS_CONNECTSTATE_CLASS) }
        } else {
            0
        };
        unsafe { WTSFreeMemory(buffer.cast()) };
        state != WTSDisconnected
    }

    /// One read always waits on the channel and is never cancelled: WTSVirtualChannelRead with a
    /// timeout cancels its read when the time is up, and a request arriving just then was lost.
    /// Writes go out beside the waiting read, which the overlapped handle allows.
    fn io(
        file: &Channel,
        wake: &Channel,
        outgoing: &mpsc::Receiver<Vec<u8>>,
        endpoint: &Mutex<Endpoint>,
    ) -> Result<(), String> {
        let failed = |what: &str| format!("{what} failed: {}", std::io::Error::last_os_error());
        let mut buffer = vec![0u8; 64 * 1024];
        let read_event = Channel(event(true)?);
        let write_event = Channel(event(true)?);
        let mut reading: OVERLAPPED = unsafe { std::mem::zeroed() };
        reading.hEvent = read_event.0;
        let mut pending = false;
        let mut unattended = 0u32;
        loop {
            if !pending {
                // Done or waiting, the read completes through its event.
                let ok = unsafe {
                    ReadFile(
                        file.0,
                        buffer.as_mut_ptr(),
                        buffer.len() as u32,
                        std::ptr::null_mut(),
                        &mut reading,
                    )
                };
                if ok == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
                    return Err(failed("read"));
                }
                pending = true;
            }
            let handles = [read_event.0, wake.0];
            let woke = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 1000) };
            if woke == WAIT_OBJECT_0 {
                let mut read = 0u32;
                let ok = unsafe { GetOverlappedResult(file.0, &reading, &mut read, 0) };
                // A message larger than the buffer arrives in more than one read.
                if ok == 0 && unsafe { GetLastError() } != ERROR_MORE_DATA {
                    return Err(failed("read"));
                }
                pending = false;
                unsafe { ResetEvent(read_event.0) };
                if read > 0 {
                    log(&format!("read {read}"));
                    let _ = endpoint.lock().unwrap().received(&buffer[..read as usize]);
                }
            } else if woke == WAIT_FAILED {
                return Err(failed("wait"));
            } else if woke == WAIT_TIMEOUT {
                unattended = if client_connected() {
                    0
                } else {
                    unattended + 1
                };
                if unattended >= UNATTENDED_SECONDS {
                    return Err("this session has had no client for 10 seconds".into());
                }
            }
            while let Ok(frame) = outgoing.try_recv() {
                let mut writing: OVERLAPPED = unsafe { std::mem::zeroed() };
                writing.hEvent = write_event.0;
                let mut written = 0u32;
                let ok = unsafe {
                    WriteFile(
                        file.0,
                        frame.as_ptr(),
                        frame.len() as u32,
                        std::ptr::null_mut(),
                        &mut writing,
                    )
                };
                if ok == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
                    return Err(failed("write"));
                }
                if unsafe { GetOverlappedResult(file.0, &writing, &mut written, 1) } == 0 {
                    return Err(failed("write"));
                }
                unsafe { ResetEvent(write_event.0) };
                log(&format!("wrote {written} of {}", frame.len()));
                endpoint.lock().unwrap().sent(frame.len());
            }
        }
    }

    pub fn run() -> Result<(), String> {
        // The places of the remote desktop's controls are told in its real pixels, as a screenshot
        // has them, whatever the scale of its screens.
        // SAFETY: a process-wide setting, made before anything asks for a window or a size.
        unsafe {
            windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }
        std::panic::set_hook(Box::new(|info| {
            log(&format!("panic: {info}"));
            write_log();
        }));
        if std::env::var_os("LINXTERM_FILES_HELPER_LOG").is_some() {
            std::thread::spawn(|| loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                write_log();
            });
        }
        let name = format!("{}\0", linxterm_files::CHANNEL);
        let handle = unsafe {
            WTSVirtualChannelOpen(std::ptr::null_mut(), WTS_CURRENT_SESSION, name.as_ptr())
        };
        if handle.is_null() {
            return Err("LinXTerm's file channel is not part of this remote session.\n\nRun this from a LinXTerm RDP tab whose file panel is turned on, in the folder LinXTerm shares for it.".into());
        }
        let channel = Arc::new(Channel(handle));
        let file = Channel(file_handle(handle)?);
        // Set when a frame is waiting to be written, so the I/O thread stops waiting for data.
        let wake = Arc::new(Channel(event(false)?));
        let (frames, outgoing) = mpsc::channel::<Vec<u8>>();
        let endpoint = Arc::new(Mutex::new(Endpoint::new(Role::Helper, {
            let wake = wake.clone();
            Arc::new(move |frame| {
                let queued = frames.send(frame).is_ok();
                unsafe { SetEvent(wake.0) };
                queued
            })
        })));
        let link = endpoint.lock().unwrap().start();
        {
            let endpoint = endpoint.clone();
            std::thread::spawn(move || {
                if let Err(reason) = io(&file, &wake, &outgoing, &endpoint) {
                    log(&reason);
                    endpoint.lock().unwrap().ended("The RDP connection ended.");
                }
            });
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        runtime.block_on(async {
            russh_sftp::server::run(link.stream(), Files::for_user()).await;
            link.ended().await;
        });
        log(&format!("ended: {}", link.reason().unwrap_or_default()));
        write_log();
        unsafe { WTSVirtualChannelClose(channel.0) };
        Ok(())
    }
}
