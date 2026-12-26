//! Starts a browser session in a browser installed on this computer, when the session asks for one.
//! The core finds the browser and gives its arguments; this starts it from that argument array.
use linxterm_core::outside_browser::{self, Here};
use linxterm_core::{Session, Settings};
use std::path::Path;
use std::process::{Command, Stdio};

/// Starts the session's browser and returns its name, for the window to say where the page went.
pub fn open(session: &Session, data_dir: &Path) -> Result<&'static str, String> {
    let Settings::Browser {
        url,
        keep_signins,
        open_in: Some(kind),
        usual_profile,
        proxy,
        ..
    } = &session.settings
    else {
        return Err("This session opens in LinXTerm's own browser.".into());
    };
    let here = Here::this_computer();
    let program = outside_browser::find(*kind, &here).ok_or_else(|| {
        format!(
            "{} was not found on this computer. Install it, or choose another browser for {} in its settings.",
            kind.name(),
            session.name
        )
    })?;
    let profile = (!usual_profile).then(|| outside_browser::own_profile(*kind, data_dir, &here));
    let mut plan = outside_browser::plan(*kind, program, url, *keep_signins, profile)?;
    if let Some(profile) = &plan.profile {
        std::fs::create_dir_all(profile).map_err(|e| {
            format!(
                "Could not make the {} profile at {}: {e}",
                plan.browser,
                profile.display()
            )
        })?;
    }
    // A proxy: Firefox's settings in LinXTerm's profile for it, or the Chromium option before the
    // address. Without one, settings a proxy left in that Firefox profile go.
    if let Some(profile) = plan.profile.clone() {
        let (options, prefs) = match proxy {
            Some(proxy) => outside_browser::proxy_setup(*kind, proxy),
            None => (Vec::new(), None),
        };
        if kind.firefox_like() {
            let user = profile.join("user.js");
            match prefs {
                Some(prefs) => std::fs::write(&user, prefs)
                    .map_err(|e| format!("Could not set the proxy in {}: {e}", user.display()))?,
                None => {
                    let _ = std::fs::remove_file(&user);
                }
            }
        }
        let at = plan
            .arguments
            .iter()
            .position(|a| a == "--")
            .unwrap_or(plan.arguments.len());
        for (offset, option) in options.into_iter().enumerate() {
            plan.arguments.insert(at + offset, option);
        }
    } else if proxy.is_some() {
        return Err("A proxy needs LinXTerm's own profile for the browser.".into());
    }
    keep_handles_to_ourselves();
    let mut command = Command::new(&plan.program);
    command
        .args(&plan.arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", plan.browser))?;
    // The browser runs on by itself; this only collects its exit, so that it leaves nothing behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(plan.browser)
}

/// On Windows a started program inherits every handle marked inheritable, and LinXTerm's own input and
/// output are, when it was started with them redirected. A browser holding them would keep whatever
/// reads LinXTerm's output waiting until the browser closes, so they are kept back.
#[cfg(windows)]
fn keep_handles_to_ourselves() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> isize;
        fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE and STD_ERROR_HANDLE: -10, -11 and -12.
    for which in [-10i32, -11, -12] {
        // SAFETY: both calls take plain values; an absent or invalid handle is skipped or refused.
        unsafe {
            let handle = GetStdHandle(which as u32);
            if handle != 0 && handle != -1 {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(not(windows))]
fn keep_handles_to_ourselves() {}
