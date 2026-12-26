//! Desktop notifications: a short title and text the system shows outside the window, for alerts
//! that should reach a person who is working in another program. On Windows, LinXTerm's icon in
//! the notification area shows them as a Windows notification; on Linux, the desktop's
//! notification service over D-Bus. Nothing leaves this computer.

/// Shows a notification. The text is plain; it is cut to what the system shows.
pub fn notify(title: &str, body: &str) -> Result<(), String> {
    let title: String = title.chars().filter(|c| !c.is_control()).take(63).collect();
    let body: String = body
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(250)
        .collect();
    platform::notify(&title, &body)
}

/// Text as a desktop that reads markup shows it unchanged.
#[cfg(target_os = "linux")]
fn without_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(windows)]
mod platform {
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, LoadIconW, IDI_APPLICATION, WS_POPUP,
    };

    /// The hidden window the icon belongs to, made once and kept while LinXTerm runs.
    static ICON: Mutex<Option<isize>> = Mutex::new(None);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
    fn copy(into: &mut [u16], text: &str) {
        let text: Vec<u16> = text.encode_utf16().take(into.len() - 1).collect();
        into[..text.len()].copy_from_slice(&text);
        into[text.len()] = 0;
    }

    pub fn notify(title: &str, body: &str) -> Result<(), String> {
        let mut icon = ICON.lock().unwrap();
        // SAFETY: plain Win32 calls with buffers that outlive them; the window is only a holder for
        // the notification icon and is never shown.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let first = icon.is_none();
            if first {
                let class = wide("STATIC");
                let name = wide("LinXTerm notifications");
                let window = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    name.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    module,
                    std::ptr::null(),
                );
                if window.is_null() {
                    return Err("Windows did not make a window for the notification icon.".into());
                }
                *icon = Some(window as isize);
            }
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = icon.unwrap() as HWND;
            data.uID = 1;
            data.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
            // LinXTerm's own icon (resource 101), or Windows' application icon.
            let own = LoadIconW(module, 101 as *const u16);
            data.hIcon = if own.is_null() {
                LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
            } else {
                own
            };
            copy(&mut data.szTip, "LinXTerm");
            copy(&mut data.szInfoTitle, title);
            copy(&mut data.szInfo, body);
            data.dwInfoFlags = NIIF_USER;
            let shown = if first {
                Shell_NotifyIconW(NIM_ADD, &data)
            } else {
                Shell_NotifyIconW(NIM_MODIFY, &data)
            };
            if shown == 0 {
                return Err("Windows did not show the notification.".into());
            }
        }
        Ok(())
    }

    /// Takes the icon out of the notification area, as LinXTerm closes.
    pub fn finish() {
        if let Some(window) = ICON.lock().unwrap().take() {
            // SAFETY: as above.
            unsafe {
                let mut data: NOTIFYICONDATAW = std::mem::zeroed();
                data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                data.hWnd = window as HWND;
                data.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &data);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use dbus::arg::{PropMap, Variant};
    use dbus::blocking::Connection;
    use std::time::Duration;

    pub fn notify(title: &str, body: &str) -> Result<(), String> {
        let connection =
            Connection::new_session().map_err(|e| format!("No desktop session to notify: {e}"))?;
        let proxy = connection.with_proxy(
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            Duration::from_secs(5),
        );
        // Some desktops read markup in the text, links and pictures too; this is never any.
        let markup = proxy
            .method_call("org.freedesktop.Notifications", "GetCapabilities", ())
            .is_ok_and(|(can,): (Vec<String>,)| can.iter().any(|c| c == "body-markup"));
        let body = if markup {
            super::without_markup(body)
        } else {
            body.to_string()
        };
        let mut hints = PropMap::new();
        hints.insert(
            "desktop-entry".into(),
            Variant(Box::new("linxterm".to_string())),
        );
        let (_id,): (u32,) = proxy
            .method_call(
                "org.freedesktop.Notifications",
                "Notify",
                (
                    "LinXTerm",
                    0u32,
                    "linxterm",
                    title,
                    body,
                    Vec::<String>::new(),
                    hints,
                    -1i32,
                ),
            )
            .map_err(|e| format!("The desktop did not show the notification: {e}"))?;
        Ok(())
    }
    pub fn finish() {}
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    pub fn notify(_: &str, _: &str) -> Result<(), String> {
        Err("Notifications are not available on this system.".into())
    }
    pub fn finish() {}
}

/// Takes LinXTerm's notification icon away, as it closes.
pub fn finish() {
    platform::finish()
}
