//! The small approval window an agent's adapter opens when it is not attached to the LinXTerm window
//!. The adapter and that window talk over the window program's standard input and
//! output only: one line of JSON per message, with no address, token or file an agent could find.
//! Only clicks in that window make an answer; nothing here lets an agent answer.
use serde::{Deserialize, Serialize};

/// How long a request waits for a person before it is refused.
pub const WAIT_MS: u64 = 10 * 60 * 1000;
/// The longest line either side reads; a longer one ends the conversation.
pub const MOST_LINE_BYTES: usize = 128 * 1024;
const MOST_FIELD_CHARS: usize = 64 * 1024;
const MOST_NAME_CHARS: usize = 80;
const ASKED_START: usize = 12_000;
const ASKED_END: usize = 4_000;

/// From the adapter to the window: something waiting for a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub id: u64,
    /// What the agent's program calls itself, as reported, not proven.
    pub agent: String,
    pub tab: String,
    pub host: String,
    pub action: String,
    pub reason: String,
    /// Near a Block rule or held by the risk meter: approving everything does not cover it.
    pub near_block: bool,
    /// How long it waits before it is refused.
    pub wait_ms: u64,
}

/// From the window to the adapter: a person's answer to one request, or, with `stop_all` and no
/// request, the person ending Approve all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub id: u64,
    pub allow: bool,
    /// Approve everything from this agent, from now until it stops (not what is near a Block rule).
    #[serde(default)]
    pub approve_all: bool,
    /// Stop approving everything: what would ask asks again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_all: bool,
}

fn clean(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(most)
        .collect()
}

/// Characters that show nothing or turn the text around them, so that what is read is not what runs.
fn hides(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}'
        | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// What an agent asks to run, as a person reads it before answering. Its lines stay lines. A control
/// character, or one that hides or reorders text, is written as its code. One too long to show loses
/// its middle and says so at the top, never its end.
pub fn asked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.replace("\r\n", "\n");
    while characters.ends_with('\n') {
        characters.pop();
    }
    for c in characters.chars() {
        if c == '\n' || c == '\t' || !(c.is_control() || hides(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("<U+{:04X}>", c as u32));
        }
    }
    let count = out.chars().count();
    if count <= ASKED_START + ASKED_END {
        return out;
    }
    let left_out = count - ASKED_START - ASKED_END;
    let start: String = out.chars().take(ASKED_START).collect();
    let end: String = out.chars().skip(count - ASKED_END).collect();
    format!("[Too long to show: {left_out} of its {count} characters are left out in the middle. Deny it if you need to see them all.]\n{start}\n[… {left_out} characters left out …]\n{end}")
}

impl Request {
    /// A request with every field kept to a size the window shows, and control characters taken out.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u64,
        agent: &str,
        tab: &str,
        host: &str,
        action: &str,
        reason: &str,
        near_block: bool,
        wait_ms: u64,
    ) -> Self {
        let agent = clean(agent, MOST_NAME_CHARS).replace(['\n', '\t'], " ");
        Self {
            id,
            agent: if agent.trim().is_empty() {
                "An agent".into()
            } else {
                agent
            },
            tab: clean(tab, MOST_NAME_CHARS * 2).replace(['\n', '\t'], " "),
            host: clean(host, MOST_NAME_CHARS * 4).replace(['\n', '\t'], " "),
            action: asked(action),
            reason: clean(reason, MOST_FIELD_CHARS / 8),
            near_block,
            wait_ms,
        }
    }
    pub fn line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        line.push('\n');
        line
    }
    pub fn read(line: &str) -> Result<Self, String> {
        if line.len() > MOST_LINE_BYTES {
            return Err("A request is too long.".into());
        }
        let request: Self = serde_json::from_str(line.trim_end())
            .map_err(|error| format!("A request could not be read: {error}"))?;
        if request.id == 0 || request.wait_ms == 0 || request.wait_ms > WAIT_MS {
            return Err("A request is not valid.".into());
        }
        Ok(request)
    }
}

impl Answer {
    pub fn line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        line.push('\n');
        line
    }
    pub fn read(line: &str) -> Result<Self, String> {
        if line.len() > 1024 {
            return Err("An answer is too long.".into());
        }
        let answer: Self = serde_json::from_str(line.trim_end())
            .map_err(|error| format!("An answer could not be read: {error}"))?;
        let valid = if answer.stop_all {
            answer.id == 0 && !answer.allow && !answer.approve_all
        } else {
            answer.id != 0 && (answer.allow || !answer.approve_all)
        };
        if !valid {
            return Err("An answer is not valid.".into());
        }
        Ok(answer)
    }
}

/// Whether a screen reader says it is running. On Windows, the system flag that
/// NVDA, JAWS and Narrator set. On Linux, an Orca process: the accessibility bus is on in
/// ordinary GNOME and KDE sessions without one, so Qt's link to it says nothing. Elsewhere this
/// is not known, and the answer is no.
pub fn screen_reader_running() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETSCREENREADER,
        };
        let mut on: i32 = 0;
        // SAFETY: SPI_GETSCREENREADER writes one BOOL to the pointer it is given.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&mut on as *mut i32).cast(), 0)
        };
        ok != 0 && on != 0
    }
    #[cfg(target_os = "linux")]
    {
        orca_running(std::path::Path::new("/proc"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

/// An Orca process among `proc`'s: its name, or a Python started on its script.
#[cfg(target_os = "linux")]
fn orca_running(proc: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let dir = entry.path();
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            return false;
        }
        if std::fs::read_to_string(dir.join("comm")).is_ok_and(|name| name.trim() == "orca") {
            return true;
        }
        std::fs::read(dir.join("cmdline")).is_ok_and(|line| {
            line.split(|b| *b == 0)
                .take(2)
                .any(|arg| arg == b"orca" || arg.ends_with(b"/orca"))
        })
    })
}

/// Whether this process has a desktop a window can be shown on. Without one (an SSH login, a
/// service, a Linux session with no display), nothing can ask a person.
pub fn desktop_available() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        let mut session = 0u32;
        // Session 0 holds services and OpenSSH logins, which have no desktop a person sees.
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) != 0 && session != 0 }
    }
    #[cfg(target_os = "macos")]
    {
        // Security.framework's own answer for this login: SSH and background services have no screen.
        #[link(name = "Security", kind = "framework")]
        extern "C" {
            fn SessionGetInfo(session: u32, id: *mut u32, attributes: *mut u32) -> i32;
        }
        const CALLER: u32 = u32::MAX;
        const HAS_GRAPHIC_ACCESS: u32 = 0x10;
        let (mut id, mut attributes) = (0, 0);
        // SAFETY: both places are this function's own and stay for the whole call.
        let known = unsafe { SessionGetInfo(CALLER, &mut id, &mut attributes) == 0 };
        known && attributes & HAS_GRAPHIC_ACCESS != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    }
}
