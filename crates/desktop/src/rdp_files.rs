//! The file helper's channel for each RDP tab. The RDP engines report the channel's events here
//! from their own threads, and frames to send leave through one writer thread per tab, so an
//! engine is never called back while this side holds a lock.
use linxterm_files::link::{Endpoint, Link, Role};
use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Arc, LazyLock, Mutex,
};

extern "C" {
    /// Implemented by the tab's RDP engine; 0 when the frame was handed to the channel.
    fn linxterm_rdp_channel_write(tab: *const c_char, data: *const u8, length: usize) -> i32;
}

const OPENED: i32 = 1;
const DATA: i32 = 2;
const SENT: i32 = 3;
const CLOSED: i32 = 4;

struct Tab {
    /// Which connection of the tab this is: what an earlier one left to send is not sent on it.
    connection: u64,
    endpoint: Endpoint,
    /// The helper's newest session, until the file panel takes it.
    waiting: Option<Link>,
    /// Helper sessions seen on this channel, so the panel can tell a new one from the last.
    sessions: u64,
}

static TABS: LazyLock<Mutex<HashMap<String, Tab>>> = LazyLock::new(Default::default);
/// Why a tab's connection could not offer the helper, until it next connects.
static PROBLEMS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

pub fn set_problem(tab: &str, problem: Option<String>) {
    let mut problems = PROBLEMS.lock().unwrap();
    match problem {
        Some(problem) => problems.insert(tab.to_string(), problem),
        None => problems.remove(tab),
    };
}
pub fn problem(tab: &str) -> Option<String> {
    PROBLEMS.lock().unwrap().get(tab).cloned()
}

fn writer(tab: &str, connection: u64) -> linxterm_files::link::Sender {
    let (frames, outgoing) = mpsc::channel::<Vec<u8>>();
    let name = CString::new(tab).unwrap_or_default();
    let tab = tab.to_string();
    std::thread::Builder::new()
        .name("linxterm-rdp-files".into())
        .spawn(move || {
            for frame in outgoing {
                if TABS.lock().unwrap().get(&tab).map(|t| t.connection) != Some(connection) {
                    return;
                }
                // SAFETY: both pointers are into values that live for the call.
                let result = unsafe {
                    linxterm_rdp_channel_write(name.as_ptr(), frame.as_ptr(), frame.len())
                };
                // A lost frame would leave a request unanswered, so the session ends at once.
                if result != 0 {
                    eprintln!("LinXTerm file helper channel: write failed ({result})");
                    let mut tabs = TABS.lock().unwrap();
                    if let Some(state) = tabs.get_mut(&tab).filter(|t| t.connection == connection) {
                        state
                            .endpoint
                            .ended(&format!("The RDP channel refused data ({result})."));
                    }
                }
            }
        })
        .ok();
    Arc::new(move |frame| frames.send(frame).is_ok())
}

/// Called by the RDP engines: `OPENED` when the channel opens for a connection, `DATA` with
/// bytes from the helper, `SENT` with how many bytes the channel finished sending, and `CLOSED`
/// when the connection ends.
///
/// # Safety
/// `tab` is a NUL-terminated string and `data` points to `length` readable bytes, or is null
/// when `length` is zero.
#[no_mangle]
pub unsafe extern "C" fn linxterm_rdp_channel_event(
    tab: *const c_char,
    kind: i32,
    data: *const u8,
    length: usize,
) {
    if tab.is_null() {
        return;
    }
    let tab = CStr::from_ptr(tab).to_string_lossy().into_owned();
    let bytes = if data.is_null() || length == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(data, length)
    };
    let mut tabs = TABS.lock().unwrap();
    match kind {
        OPENED => {
            if let Some(mut old) = tabs.remove(&tab) {
                old.endpoint.ended("The RDP connection started again.");
            }
            static CONNECTIONS: AtomicU64 = AtomicU64::new(0);
            let connection = CONNECTIONS.fetch_add(1, Ordering::Relaxed);
            tabs.insert(
                tab.clone(),
                Tab {
                    connection,
                    endpoint: Endpoint::new(Role::Client, writer(&tab, connection)),
                    waiting: None,
                    sessions: 0,
                },
            );
        }
        DATA => {
            if let Some(state) = tabs.get_mut(&tab) {
                if let Some(link) = state.endpoint.received(bytes) {
                    state.waiting = Some(link);
                    state.sessions += 1;
                }
            }
        }
        SENT => {
            if let Some(state) = tabs.get(&tab) {
                state.endpoint.sent(length);
            }
        }
        CLOSED => {
            if let Some(mut state) = tabs.remove(&tab) {
                state.endpoint.ended("The RDP connection ended.");
            }
        }
        _ => {}
    }
}

/// `none` without a channel, `waiting` for the helper, `started` when it has said hello.
pub fn state(tab: &str) -> (&'static str, u64) {
    let tabs = TABS.lock().unwrap();
    match tabs.get(tab) {
        None => ("none", 0),
        Some(state) if state.waiting.as_ref().is_some_and(|l| !l.is_closed()) => {
            ("started", state.sessions)
        }
        Some(state) => ("waiting", state.sessions),
    }
}

/// Bytes the current session handed to the channel that it has not yet reported sent.
pub fn unsent(tab: &str) -> usize {
    TABS.lock()
        .unwrap()
        .get(tab)
        .and_then(|s| s.endpoint.current())
        .map_or(0, |l| l.unsent())
}

/// The helper session that has said hello, for the file panel to open.
pub fn take(tab: &str) -> Option<Link> {
    TABS.lock()
        .unwrap()
        .get_mut(tab)
        .and_then(|s| s.waiting.take())
        .filter(|l| !l.is_closed())
}

/// Where this LinXTerm keeps the helper it shares: with its own files.
pub fn helper_program() -> Option<std::path::PathBuf> {
    linxterm_core::mac_app::own_file("linxterm-files.exe")
}

/// LinXTerm's file share bridge for this computer: next to its own program.
pub fn share_bridge() -> Option<std::path::PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    Some(folder.join(format!("linxterm-smb{}", std::env::consts::EXE_SUFFIX)))
        .filter(|p| p.is_file())
}

/// A fresh folder holding only a copy of the helper, for this tab's connection. The remote
/// computer can change what is shared, so it never sees this LinXTerm's own files.
pub fn helper_folder(data: &std::path::Path, tab: &str) -> Result<std::path::PathBuf, String> {
    let program = helper_program()
        .ok_or("This LinXTerm has no file helper (linxterm-files.exe) to share.")?;
    let name: String = tab
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(64)
        .collect();
    let folder = data.join("rdp-helper").join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder)
            .map_err(|e| format!("Cannot renew the file helper's folder: {e}"))?;
    }
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("Cannot make the file helper's folder: {e}"))?;
    std::fs::copy(&program, folder.join("linxterm-files.exe"))
        .map_err(|e| format!("Cannot copy the file helper: {e}"))?;
    Ok(folder)
}
