//! Opening a browser session in a browser installed on this computer instead of LinXTerm's own.
//!
//! Some sites refuse browsers built into other applications on purpose: Google's sign-in is one. LinXTerm
//! does not disguise its own browser to get past that. A session can instead open in Firefox, Chrome,
//! Edge or Chromium, where sign-ins and extensions work as usual. Only finding the browser and its
//! arguments live here; the desktop starts it from an argument array, never through a shell.
use crate::HostPlatform;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Firefox,
    Chrome,
    Edge,
    Chromium,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Firefox, Kind::Chrome, Kind::Edge, Kind::Chromium];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Firefox => "Firefox",
            Kind::Chrome => "Google Chrome",
            Kind::Edge => "Microsoft Edge",
            Kind::Chromium => "Chromium",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Kind::Firefox => "firefox",
            Kind::Chrome => "chrome",
            Kind::Edge => "edge",
            Kind::Chromium => "chromium",
        }
    }

    /// Where each browser's own installer puts it on Windows: an environment variable and the rest.
    fn windows_places(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Firefox => &[
                ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
                ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
                ("LOCALAPPDATA", r"Mozilla Firefox\firefox.exe"),
            ],
            Kind::Chrome => &[
                ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
                ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
                ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
            ],
            Kind::Edge => &[
                (
                    "ProgramFiles(x86)",
                    r"Microsoft\Edge\Application\msedge.exe",
                ),
                ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
            ],
            Kind::Chromium => &[
                ("LOCALAPPDATA", r"Chromium\Application\chrome.exe"),
                ("ProgramFiles", r"Chromium\Application\chrome.exe"),
            ],
        }
    }

    /// The program names Linux packages give each browser, looked for on PATH.
    fn linux_names(self) -> &'static [&'static str] {
        match self {
            Kind::Firefox => &["firefox", "firefox-esr"],
            Kind::Chrome => &["google-chrome-stable", "google-chrome"],
            Kind::Edge => &["microsoft-edge-stable", "microsoft-edge"],
            Kind::Chromium => &["chromium", "chromium-browser"],
        }
    }

    /// The snap that Ubuntu installs this browser as, if it has one.
    fn snap(self) -> Option<&'static str> {
        match self {
            Kind::Firefox => Some("firefox"),
            Kind::Chromium => Some("chromium"),
            Kind::Chrome | Kind::Edge => None,
        }
    }

    pub fn firefox_like(self) -> bool {
        self == Kind::Firefox
    }
}

/// What the computer looks like to the search, so that tests can describe one.
pub struct Here<'a> {
    pub platform: HostPlatform,
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    pub is_file: &'a dyn Fn(&Path) -> bool,
}

impl Here<'_> {
    /// This computer.
    pub fn this_computer() -> Here<'static> {
        Here {
            platform: if cfg!(windows) {
                HostPlatform::Windows
            } else {
                HostPlatform::Linux
            },
            env: &|name| std::env::var_os(name),
            is_file: &|path| path.is_file(),
        }
    }
}

/// For LinXTerm without a browser of its own, as from the Microsoft Store: a session that would open
/// there, because it was saved so or because its Chrome or Firefox is missing here, opens in one that
/// `usable` finds. In a tab if it can be; Edge, which every Windows has, opens in its own window.
pub fn open_in_installed(settings: &mut crate::Settings, usable: impl Fn(Kind) -> bool) {
    let crate::Settings::Browser {
        chrome,
        firefox,
        open_in: open_in @ None,
        ..
    } = settings
    else {
        return;
    };
    if (*chrome && usable(Kind::Chrome)) || (*firefox && usable(Kind::Firefox)) {
        return;
    }
    let found = [Kind::Chrome, Kind::Firefox, Kind::Edge]
        .into_iter()
        .find(|kind| usable(*kind));
    if let Some(kind) = found {
        *chrome = kind == Kind::Chrome;
        *firefox = kind == Kind::Firefox;
        *open_in = (kind == Kind::Edge).then_some(kind);
    }
}

/// The program for a browser, if it is installed.
pub fn find(kind: Kind, here: &Here) -> Option<PathBuf> {
    match here.platform {
        HostPlatform::Windows => kind.windows_places().iter().find_map(|(variable, rest)| {
            let root = (here.env)(variable).filter(|v| !v.is_empty())?;
            // Windows paths, written out, so that the search reads the same wherever it is tested.
            let root = root.to_string_lossy();
            let path = PathBuf::from(format!("{}\\{rest}", root.trim_end_matches('\\')));
            (here.is_file)(&path).then_some(path)
        }),
        HostPlatform::Linux => {
            // Linux paths, written out, so that the search reads the same wherever it is tested.
            let path = (here.env)("PATH")?.to_string_lossy().into_owned();
            let folders: Vec<&str> = path
                .split(':')
                .filter(|f| f.starts_with('/'))
                .map(|f| f.trim_end_matches('/'))
                .collect();
            kind.linux_names().iter().find_map(|name| {
                folders
                    .iter()
                    .map(|folder| PathBuf::from(format!("{folder}/{name}")))
                    .find(|p| (here.is_file)(p))
            })
        }
    }
}

/// Which browsers are installed, in the order offered.
pub fn installed(here: &Here) -> Vec<(Kind, PathBuf)> {
    Kind::ALL
        .iter()
        .filter_map(|&kind| find(kind, here).map(|path| (kind, path)))
        .collect()
}

/// The profile LinXTerm keeps for a browser, apart from the person's usual one. An Ubuntu snap may
/// write only inside its own folder in the home folder, so a snap browser gets one there.
pub fn own_profile(kind: Kind, data_dir: &Path, here: &Here) -> PathBuf {
    if here.platform == HostPlatform::Linux {
        if let (Some(snap), Some(home)) = (kind.snap(), (here.env)("HOME")) {
            if (here.is_file)(Path::new(&format!("/snap/bin/{snap}"))) {
                let home = home.to_string_lossy();
                let home = home.trim_end_matches('/');
                return PathBuf::from(format!("{home}/snap/{snap}/common/linxterm-profile"));
            }
        }
    }
    data_dir.join("outside-browsers").join(kind.key())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub browser: &'static str,
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// Made before the browser starts, when the session uses LinXTerm's own profile.
    pub profile: Option<PathBuf>,
}

/// How to start a browser on an address. `keep_signins` off opens a private window, as LinXTerm's
/// own browser forgets sign-ins then. The address must already have passed `browser::parse_address`,
/// so it starts with http or https and cannot be taken for an option.
pub fn plan(
    kind: Kind,
    program: PathBuf,
    url: &str,
    keep_signins: bool,
    profile: Option<PathBuf>,
) -> Result<Plan, String> {
    let checked = crate::browser::parse_address(url)?;
    if !checked.url.starts_with("http://") && !checked.url.starts_with("https://") {
        return Err("Only http and https addresses open in another browser.".into());
    }
    let mut arguments = Vec::new();
    if kind.firefox_like() {
        if let Some(profile) = &profile {
            arguments.push("-profile".into());
            arguments.push(profile.to_string_lossy().into_owned());
        }
        arguments.push(
            if keep_signins {
                "-new-tab"
            } else {
                "-private-window"
            }
            .into(),
        );
        arguments.push(checked.url);
    } else {
        if let Some(profile) = &profile {
            arguments.push(format!("--user-data-dir={}", profile.to_string_lossy()));
            arguments.push("--no-first-run".into());
            arguments.push("--no-default-browser-check".into());
        }
        if !keep_signins {
            arguments.push("--incognito".into());
        }
        // Ends the options, so nothing after it is read as one.
        arguments.push("--".into());
        arguments.push(checked.url);
    }
    Ok(Plan {
        browser: kind.name(),
        program,
        arguments,
        profile,
    })
}

/// What makes a browser go through a proxy: an option for the Chromium family, given before the
/// address, or settings Firefox reads from its profile's user.js when it starts.
pub fn proxy_setup(kind: Kind, proxy: &crate::proxy::Proxy) -> (Vec<String>, Option<String>) {
    proxy_setup_for(kind.firefox_like(), proxy)
}
fn proxy_setup_for(firefox: bool, proxy: &crate::proxy::Proxy) -> (Vec<String>, Option<String>) {
    use crate::proxy::ProxyKind;
    let host = proxy.host.trim_matches(['[', ']']);
    if !firefox {
        let scheme = proxy.kind.name();
        let shown = if host.contains(':') {
            format!("[{host}]")
        } else {
            host.to_string()
        };
        return (
            vec![format!("--proxy-server={scheme}://{shown}:{}", proxy.port)],
            None,
        );
    }
    let pref = |name: &str, value: String| format!("user_pref(\"{name}\", {value});\n");
    let text = |value: &str| format!("\"{value}\"");
    let mut prefs = pref("network.proxy.type", "1".into());
    match proxy.kind {
        ProxyKind::Http => {
            for side in ["http", "ssl"] {
                prefs += &pref(&format!("network.proxy.{side}"), text(host));
                prefs += &pref(
                    &format!("network.proxy.{side}_port"),
                    proxy.port.to_string(),
                );
            }
        }
        ProxyKind::Socks5 | ProxyKind::Socks4 => {
            prefs += &pref("network.proxy.socks", text(host));
            prefs += &pref("network.proxy.socks_port", proxy.port.to_string());
            let version = if proxy.kind == ProxyKind::Socks5 {
                "5"
            } else {
                "4"
            };
            prefs += &pref("network.proxy.socks_version", version.into());
            prefs += &pref("network.proxy.socks_remote_dns", "true".into());
        }
    }
    prefs += &pref("network.proxy.no_proxies_on", text(""));
    (Vec::new(), Some(prefs))
}
