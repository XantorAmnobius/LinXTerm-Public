//! Chrome's own X server on Linux, which LinXTerm's VNC view draws in the tab, on X11 and
//! Wayland desktops alike. It has no window manager, so LinXTerm puts Chrome's windows where they go.
use linxterm_core::x11::InTab;
use linxterm_core::x11_windows::{Desk, Seen};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub(super) struct Screen {
    pub(super) number: u32,
    pub(super) authority: PathBuf,
    /// What the view knows it by.
    pub(super) key: String,
    /// Until the view is connected to it.
    pub(super) plan: Option<InTab>,
    pub(super) since: Instant,
    cookie: [u8; 16],
    server: Child,
    desk: Option<Desk>,
    seen: Vec<Seen>,
    looked: Option<Instant>,
    size: (u16, u16),
    /// The tab whose window is in front, and when it was last shown.
    front: String,
    shown: Instant,
    raised: u32,
    placed: BTreeSet<u32>,
    questions: BTreeMap<u32, Question>,
}

/// A window of Chrome's for a file.
struct Question {
    since: Instant,
    /// It was there while no download waited, so it asks of something else.
    theirs: bool,
    pressed: u32,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

impl Screen {
    pub(super) fn start(folder: &Path, name: &str) -> Result<Self, String> {
        let plan = linxterm_core::x11::plan_in_tab(folder, None)?
            .ok_or("Chrome in a tab needs TigerVNC's Xvnc on Linux, which was not found.")?;
        let server = Command::new(&plan.program)
            .args(&plan.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Chrome's X server did not start: {e}"))?;
        Ok(Self {
            number: plan.display,
            authority: plan.files.last().cloned().unwrap_or_default(),
            key: format!("chrome-screen-{name}"),
            cookie: plan.cookie,
            plan: Some(plan),
            since: Instant::now(),
            server,
            desk: None,
            seen: Vec::new(),
            looked: None,
            size: (0, 0),
            front: String::new(),
            shown: Instant::now(),
            raised: 0,
            placed: BTreeSet::new(),
            questions: BTreeMap::new(),
        })
    }
    /// Whether it answers yet.
    pub(super) fn ready(&mut self) -> bool {
        if self.desk.is_none() {
            self.desk = Desk::open(self.number, &self.cookie).ok();
        }
        self.desk.is_some()
    }
    pub(super) fn ended(&mut self) -> bool {
        !matches!(self.server.try_wait(), Ok(None))
    }
    fn look(&mut self) {
        // An X server that did not answer in time is left alone for a second.
        let pause = if self.desk.is_some() { 200 } else { 1000 };
        if self
            .looked
            .is_some_and(|at| at.elapsed() < Duration::from_millis(pause))
        {
            return;
        }
        // Then it is asked anew over another connection. Without this that connection was never made
        // while the browser ran: its tab no longer saw new windows, titles or sizes.
        if self.ready() {
            match self.desk.as_mut().map(Desk::windows) {
                Some(Ok(seen)) => self.seen = seen,
                _ => self.desk = None,
            }
        }
        self.looked = Some(Instant::now());
    }
    /// Chrome's whole browser windows.
    pub(super) fn browser_windows(&mut self) -> Vec<Seen> {
        self.look();
        self.seen
            .iter()
            .filter(|w| w.role == "browser" && !w.own_place)
            .cloned()
            .collect()
    }
    /// Sets a window at a place of its own, where it comes back, so that it can be told from the others.
    pub(super) fn apart(&mut self, window: u32, at: usize) {
        if let Some(desk) = &mut self.desk {
            let _ = desk.place(window, (60 * at as i32, 0, 900, 600), false);
        }
        self.raised = 0;
    }
    /// Answers Chrome's question of where to save a download as it stands, with the folder LinXTerm waits
    /// at: LinXTerm asks that itself. `waits` says whether a download waits for an answer.
    /// Says whether a question is left for the person.
    pub(super) fn answer_save(&mut self, waits: bool) -> bool {
        self.look();
        let open: Vec<u32> = self
            .seen
            .iter()
            .filter(|w| w.role == "GtkFileChooserDialog")
            .map(|w| w.window)
            .collect();
        let before = self.questions.len();
        self.questions.retain(|window, _| open.contains(window));
        if self.questions.len() < before {
            // Chrome's window is given the keyboard again.
            self.raised = 0;
        }
        let mut left = false;
        for window in open {
            let asked = self.questions.entry(window).or_insert(Question {
                since: Instant::now(),
                theirs: !waits,
                pressed: 0,
            });
            // It takes a moment to show its folder, and takes no key before.
            let due = Duration::from_millis(400 + 1500 * u64::from(asked.pressed));
            if asked.theirs || !waits || asked.since.elapsed() < due {
                continue;
            }
            if asked.pressed == 3 {
                left = true;
            } else if let Some(desk) = &mut self.desk {
                asked.pressed += 1;
                let _ = desk.focus(window);
                let _ = desk.press(0xff0d);
            }
        }
        left
    }
    pub(super) fn close(&mut self, window: u32) {
        if let Some(desk) = &mut self.desk {
            let _ = desk.close(window);
        }
    }
    /// Shows a tab's window in the part of LinXTerm's that `place` gives, and tells how it stands.
    pub(super) fn show(&mut self, tab: &str, window: u32, place: &Value) -> Value {
        let windows = self.browser_windows();
        let Some(seen) = windows.iter().find(|w| w.window == window) else {
            return json!({"gone":self.desk.is_some() && !windows.is_empty()});
        };
        let title = seen.title.clone();
        if place["visible"] != true {
            return json!({"ok":true,"title":title,"key":self.key});
        }
        // One window is in front on this screen. With tabs side by side, the one asked for last is.
        let takes = self.front == tab
            || place["focus"] == true
            || self.shown.elapsed() > Duration::from_millis(600);
        if !takes {
            return json!({"ok":true,"title":title,"key":self.key,"behind":true});
        }
        self.front = tab.into();
        self.shown = Instant::now();
        let scale = place["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0);
        let size = |key: &str| {
            (place[key].as_f64().unwrap_or(0.0) * scale)
                .round()
                .clamp(0.0, 7680.0) as u16
        };
        let wanted = (size("width"), size("height"));
        if wanted.0 < 64 || wanted.1 < 64 {
            return json!({"ok":true,"title":title,"key":self.key});
        }
        if wanted != self.size && super::vnc_bridge::resize(&self.key, wanted.0, wanted.1) {
            self.size = wanted;
        }
        let Some(desk) = &mut self.desk else {
            return json!({"ok":true,"title":title,"key":self.key});
        };
        let area = (0, 0, u32::from(wanted.0), u32::from(wanted.1));
        let raise = self.raised != window || place["focus"] == true;
        if raise || (seen.x, seen.y, seen.width, seen.height) != area {
            let _ = desk.place(window, area, raise);
        }
        if raise {
            let _ = desk.focus(window);
            self.raised = window;
        }
        // Chrome's questions with a window of their own, such as for a file: above it, in the middle.
        // A closed one's number can come again for another.
        let there: BTreeSet<u32> = self.seen.iter().map(|w| w.window).collect();
        self.placed.retain(|window| there.contains(window));
        for other in &self.seen {
            if other.role == "browser" || other.own_place || !self.placed.insert(other.window) {
                continue;
            }
            let middle = |room: u32, own: u32| (room.saturating_sub(own) / 2) as i32;
            let at = (
                middle(area.2, other.width),
                middle(area.3, other.height),
                other.width.min(area.2),
                other.height.min(area.3),
            );
            let _ = desk.place(other.window, at, true);
            let _ = desk.focus(other.window);
        }
        json!({"ok":true,"title":title,"key":self.key,"focus":true})
    }
}
