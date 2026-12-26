//! What an agent does in a Chrome tab: the commands, numbers, pictures and refusals of
//! LinXTerm's own browser, carried out over the line to Chrome. It waits for Chrome, so it runs away
//! from the window.
use crate::agent_picture::{zoom_asked, Region, Shot};
use crate::browser::{page_words, PageControl, PageFrames, PageView, Reading, MOST_CONTROLS};
use crate::chrome::{Line, Page};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Base64 of a picture has to fit the message to the adapter, with room for the rest.
const MOST_PICTURE: usize = 3_800_000;
const MOST_TEXT: usize = 65_536;

/// Draws the pointer, grid and numbers on a PNG: Qt does it, as for LinXTerm's own browser.
pub type Draw = dyn Fn(&str, &str) -> Option<Value> + Send + Sync;
/// Whether an agent's click may lead to an address, or why not.
pub type Allowed = dyn Fn(&str) -> Result<(), String> + Send + Sync;

/// Where an agent last pointed in a tab, on which page.
#[derive(Debug, Clone, PartialEq)]
pub struct Pointed {
    target: String,
    x: f64,
    y: f64,
}

pub struct Work {
    pub line: Arc<Line>,
    /// Chrome's own number for the window in this tab.
    pub window: i64,
    pub tab: String,
    pub frames: Arc<Mutex<PageFrames>>,
    pub pointed: Arc<Mutex<Option<Pointed>>>,
    /// LinXTerm's script for a page's controls.
    pub script: &'static str,
    pub draw: Arc<Draw>,
    pub allowed: Arc<Allowed>,
    /// The window's scale, and the frame Chrome keeps around itself, for where the arrow goes.
    pub scale: f64,
    pub frame: f64,
}

struct Found {
    reading: Reading,
    clipped: bool,
    other_sites: u64,
}

impl Work {
    fn pages(&self) -> Result<Vec<Page>, String> {
        self.line
            .windows()
            .remove(&self.window)
            .ok_or_else(|| "That browser tab has no page open.".into())
    }
    fn page(&self) -> Result<Page, String> {
        self.line
            .showing(&self.pages()?)
            .ok_or_else(|| "That browser tab has no page open.".into())
    }
    /// The pages of this tab as agents are told of them.
    pub fn list(&self) -> Value {
        let pages = self.pages().unwrap_or_default();
        let front = self.line.showing(&pages).map(|p| p.target);
        json!(pages
            .iter()
            .map(|p| json!({"page_id":p.target,"url":p.url,"title":self.line.title(p),"current":front.as_deref()==Some(&p.target),"loading":p.loading}))
            .collect::<Vec<_>>())
    }
    /// Waits until Chrome shows this page. The pages agents are told of are those at the end of a command, and on a
    /// busy computer Chrome names a new page well before it shows it.
    fn in_front(&self, target: &str) {
        let began = Instant::now();
        loop {
            let Ok(pages) = self.pages() else { return };
            // None is drawn between two, and for as long as LinXTerm's tab is not in front.
            let most = match pages
                .iter()
                .find(|p| p.dialog.is_some() || self.line.drawn(p))
            {
                Some(page) if page.target == target || page.dialog.is_some() => return,
                Some(_) => Duration::from_secs(5),
                None => Duration::from_secs(1),
            };
            if began.elapsed() > most {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    /// Carries out one command. The answer is what the adapter is given, with `pointed` for the window.
    pub fn run(&self, command: &Value) -> Value {
        let guard = self.allowed.clone();
        // Where a click leads is checked for a while after it, as the approval list asks.
        self.line
            .guard(Some((Instant::now() + Duration::from_secs(5), guard)));
        let mut answer = self
            .carry_out(command)
            .unwrap_or_else(|error| json!({"ok":false,"error":error}));
        if answer["ok"] == true {
            if let Some(refused) = self.line.refused() {
                // What was asked is done; only where it led was not opened.
                answer["message"] = json!(format!("Where this leads was not opened. {refused}"));
            }
        }
        answer["pages"] = self.list();
        answer
    }
    fn carry_out(&self, command: &Value) -> Result<Value, String> {
        let text = |key: &str| command[key].as_str().unwrap_or("");
        let done = || Ok(json!({"ok":true}));
        match text("action") {
            "browser_navigate" => {
                let to = crate::browser::parse_address(text("url"))?;
                let page = self.page()?;
                let went = self
                    .line
                    .ask_page(&page, "Page.navigate", json!({"url":to.url}))?;
                // An address can be a file: the page stays, and Chrome calls it ended early.
                if went["isDownload"] == true {
                    return Ok(
                        json!({"ok":true,"message":"This address is a file, so Chrome downloads it and the page stays. list_gui_browsers shows it under downloads once it has arrived."}),
                    );
                }
                self.line.settle(&page.target, Duration::from_secs(10));
                match went["errorText"].as_str() {
                    Some(error) if !error.is_empty() => {
                        Err(format!("The page did not open: {error}"))
                    }
                    _ => done(),
                }
            }
            "browser_back" | "browser_forward" => {
                let page = self.page()?;
                let past = self
                    .line
                    .ask_page(&page, "Page.getNavigationHistory", json!({}))?;
                let step = if text("action") == "browser_back" {
                    -1
                } else {
                    1
                };
                let to = past["currentIndex"].as_i64().unwrap_or(0) + step;
                let entry = usize::try_from(to)
                    .ok()
                    .and_then(|at| past["entries"].get(at))
                    .ok_or("There is no page to go to that way.")?;
                self.line.ask_page(
                    &page,
                    "Page.navigateToHistoryEntry",
                    json!({"entryId":entry["id"]}),
                )?;
                self.line.settle(&page.target, Duration::from_secs(10));
                done()
            }
            "browser_reload" => {
                let page = self.page()?;
                self.line.ask_page(&page, "Page.reload", json!({}))?;
                self.line.settle(&page.target, Duration::from_secs(10));
                done()
            }
            "browser_new_page" => {
                let to = crate::browser::parse_address(text("url"))?;
                let page = self.page()?;
                let before: Vec<String> = self.pages()?.into_iter().map(|p| p.target).collect();
                // Opened by the page in front, so that it lands in this window and no other.
                self.line.run_as_person(
                    &page,
                    &format!("void window.open({},'_blank','noopener')", json!(to.url)),
                )?;
                let end = Instant::now() + Duration::from_secs(5);
                let made = loop {
                    let new = |p: &Page| !before.contains(&p.target);
                    if let Some(page) = self.pages()?.into_iter().find(new) {
                        break page.target;
                    }
                    if Instant::now() > end {
                        return Err("Chrome did not open a new page.".into());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                };
                self.in_front(&made);
                self.line.settle(&made, Duration::from_secs(10));
                done()
            }
            "browser_select_page" | "browser_close_page" => {
                let pages = self.pages()?;
                let page = pages
                    .iter()
                    .find(|p| p.target == text("page_id"))
                    .ok_or("No such page.")?;
                let closing = text("action") == "browser_close_page";
                if closing && pages.len() < 2 {
                    return Err("That is the only page.".into());
                }
                let method = if closing {
                    "Target.closeTarget"
                } else {
                    "Target.activateTarget"
                };
                self.line.ask(method, json!({"targetId":page.target}))?;
                if closing {
                    let end = Instant::now() + Duration::from_secs(5);
                    while self.line.page(&page.target).is_some() && Instant::now() < end {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                std::thread::sleep(Duration::from_millis(150));
                if !closing {
                    self.in_front(&page.target);
                }
                done()
            }
            "browser_read_text" => {
                let page = self.page()?;
                let read = self
                    .line
                    .run(&page, "document.body?document.body.innerText:''")?;
                let read: String = read
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(MOST_TEXT)
                    .collect();
                Ok(json!({"ok":true,"text":read,"url":page.url,"title":self.line.title(&page)}))
            }
            "browser_screenshot" | "browser_read_controls" => self.look(command),
            "browser_click" | "browser_double_click" | "browser_move" | "browser_scroll" => {
                self.point(command)
            }
            "browser_key" | "browser_type" => self.keys(command),
            _ => Err("Unknown browser command.".into()),
        }
    }
    fn ask_script(&self, page: &Page, call: &str) -> Result<Value, String> {
        self.line
            .run(page, &format!("{}\n;{call}", self.script))
            .map_err(|error| {
                if error.contains("did not answer") {
                    "The page did not answer. It may be busy: try again, or take a screenshot without numbers.".into()
                } else {
                    error
                }
            })
    }
    /// The page's controls, read while the page holds still.
    fn read(&self, page: &Page) -> Result<(PageView, Found), String> {
        for _ in 0..4 {
            let view = self.line.view(page)?;
            let found = self.ask_script(page, &format!("linxtermPage.read({})", view.width))?;
            let controls: Vec<PageControl> = found["controls"]
                .as_array()
                .ok_or("The page did not answer. It may be busy: try again.")?
                .iter()
                .take(MOST_CONTROLS)
                .map(|c| serde_json::from_value(c.clone()))
                .collect::<Result<_, _>>()
                .map_err(|_| "The page's controls could not be read.")?;
            if self.line.view(page)? == view {
                let reading = Reading {
                    id: found["reading"].as_str().unwrap_or("").into(),
                    controls,
                };
                return Ok((
                    view,
                    Found {
                        reading,
                        clipped: found["clipped"] == true,
                        other_sites: found["other_sites"].as_u64().unwrap_or(0),
                    },
                ));
            }
        }
        Err("The page kept moving while its controls were read. Try again.".into())
    }
    fn look(&self, command: &Value) -> Result<Value, String> {
        let page = self.page()?;
        let only_read = command["action"] == "browser_read_controls";
        let marks = command["overlay"] == "marks";
        let part = if only_read {
            None
        } else {
            zoom_asked(command)?
        };
        let (view, found) = if only_read || marks {
            let (view, found) = self.read(&page)?;
            (view, Some(found))
        } else {
            (self.line.view(&page)?, None)
        };
        let whole = Region::whole(f64::from(view.width), f64::from(view.height));
        let region = match part {
            Some(asked) => self.frames.lock().unwrap().part(
                command["frame_id"].as_str().unwrap_or(""),
                &self.tab,
                &view,
                asked,
                Instant::now(),
            )?,
            None => whole,
        };
        let pointer = self
            .pointed
            .lock()
            .unwrap()
            .clone()
            .filter(|p| p.target == page.target);
        let mut answer = json!({"ok":true,"url":view.url,"title":self.line.title(&page),"page_width":view.width,"page_height":view.height});
        let image = if only_read {
            (view.width.max(1), view.height.max(1))
        } else {
            let taken = self.picture(
                command,
                &page,
                &region,
                part.is_some(),
                found.as_ref(),
                pointer.as_ref(),
            )?;
            for key in ["image_data", "image_width", "image_height"] {
                answer[key] = taken[key].clone();
            }
            let size = |key: &str| taken[key].as_u64().unwrap_or(1).max(1) as u32;
            (size("image_width"), size("image_height"))
        };
        let shot = Shot { region, image };
        let mut reading = Reading::default();
        if let Some(found) = found {
            let shown = |c: &PageControl| {
                part.is_none()
                    || (c.seen
                        && c.x + c.width > region.x
                        && c.y + c.height > region.y
                        && c.x < region.x + region.width
                        && c.y < region.y + region.height)
            };
            let told: Vec<Value> = found
                .reading
                .controls
                .iter()
                .enumerate()
                .filter(|(_, c)| shown(c))
                .map(|(at, c)| c.told(at + 1, &shot))
                .collect();
            answer["controls"] = json!(told);
            answer["clipped"] = json!(found.clipped);
            answer["other_sites"] = json!(found.other_sites);
            reading = found.reading;
        }
        if let Some(at) = pointer {
            let [x, y, ..] = shot.place(at.x, at.y, 0.0, 0.0);
            answer["pointer"] = json!({"x":x,"y":y});
        }
        if self.line.view(&page)? != view {
            return Err(
                "The page moved while its picture was taken. Take another screenshot.".into(),
            );
        }
        answer["frame_id"] = json!(self.frames.lock().unwrap().issue(
            &self.tab,
            view,
            shot,
            reading,
            Instant::now()
        ));
        Ok(answer)
    }
    fn picture(
        &self,
        command: &Value,
        page: &Page,
        region: &Region,
        part: bool,
        found: Option<&Found>,
        pointer: Option<&Pointed>,
    ) -> Result<Value, String> {
        let most = |key: &str, usual: u64, low: f64, high: f64| {
            (command[key].as_u64().unwrap_or(usual) as f64).clamp(low, high)
        };
        let (width, height) = (
            most("max_width", 1280, 320.0, 1920.0),
            most("max_height", 800, 200.0, 1200.0),
        );
        let mut scale = (if part { 4.0f64 } else { 1.0 })
            .min(width / region.width)
            .min(height / region.height);
        let dense = self
            .line
            .run(page, "devicePixelRatio")?
            .as_f64()
            .filter(|d| *d > 0.0)
            .unwrap_or(1.0);
        let marks: Vec<Value> = found
            .into_iter()
            .flat_map(|f| f.reading.controls.iter().enumerate())
            .filter(|(_, c)| c.seen)
            .map(|(at, c)| json!({"n":at + 1,"x":c.x,"y":c.y,"width":c.width,"height":c.height}))
            .collect();
        let cursor = pointer.filter(|_| command["cursor"] != false);
        let notes = json!({"region":region,"grid":command["overlay"]=="grid","marks":marks,"cursor":cursor.map(|p| [p.x, p.y])});
        for _ in 0..6 {
            let png = self.line.picture(
                page,
                [region.x, region.y, region.width, region.height],
                scale / dense,
            )?;
            let drawn =
                (self.draw)(&png, &notes.to_string()).ok_or("The screenshot could not be read.")?;
            if drawn["image_data"].as_str().map_or(0, str::len) <= MOST_PICTURE {
                return Ok(drawn);
            }
            scale *= 0.7;
        }
        Err("The screenshot is too large to send.".into())
    }
    /// "button "Save"", as the answer names what a click hit.
    fn label(found: &Value) -> String {
        let (kind, name) = (
            page_words(found["kind"].as_str().unwrap_or(""), 30),
            page_words(found["name"].as_str().unwrap_or(""), 80),
        );
        match (kind.is_empty(), name.is_empty(), kind == "nothing to click") {
            (true, ..) => "unknown: the page did not say".into(),
            (_, true, true) => kind,
            (_, true, false) => format!("{kind} without a name"),
            (_, false, true) => format!("{kind}: \"{name}\""),
            (_, false, false) => format!("{kind} \"{name}\""),
        }
    }
    fn point(&self, command: &Value) -> Result<Value, String> {
        let page = self.page()?;
        let frame = command["frame_id"].as_str().unwrap_or("");
        let view = self.line.view(&page)?;
        let (at, hit) = if let Some(control) = command["control"].as_u64().filter(|n| *n > 0) {
            let (seen, reading) = {
                let frames = self.frames.lock().unwrap();
                let (seen, reading, _) =
                    frames.control(frame, &self.tab, control as usize, Instant::now())?;
                (seen.clone(), reading.to_string())
            };
            if (&seen.url, seen.loads) != (&view.url, view.loads) {
                return Err(
                    "The page changed since its controls were read. Read them again.".into(),
                );
            }
            let call = format!(
                "linxtermPage.aim({},{control},{})",
                json!(reading),
                view.width
            );
            let mut found = self.ask_script(&page, &call)?;
            // Scrolled to: the page is given a moment to settle, and asked where it is then.
            for _ in 0..3 {
                if found["scrolled"] != true {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
                found = self.ask_script(&page, &call)?;
            }
            if let Some(error) = found["error"].as_str() {
                return Err(format!(
                    "{} ({})",
                    page_words(error, 200),
                    Self::label(&found)
                ));
            }
            let place = found["x"].as_f64().zip(found["y"].as_f64());
            (
                place.ok_or(
                    "The page did not answer, so nothing was clicked. It may be busy: try again.",
                )?,
                Self::label(&found),
            )
        } else {
            let point = command["x"].as_u64().zip(command["y"].as_u64());
            let place = |view: &PageView| {
                self.frames.lock().unwrap().locate(
                    frame,
                    &self.tab,
                    view,
                    point.map(|(x, y)| (x as u32, y as u32)),
                    Instant::now(),
                )
            };
            let (x, y) = place(&view)?;
            // What is there is asked first, because a click can take it away.
            let found = self
                .ask_script(&page, &format!("linxtermPage.at({x},{y},{})", view.width))
                .unwrap_or_default();
            place(&self.line.view(&page)?)?;
            ((x, y), Self::label(&found))
        };
        let action = command["action"].as_str().unwrap_or("");
        match action {
            "browser_move" => self.line.point(&page, at)?,
            "browser_scroll" => {
                self.line
                    .scroll(&page, at, command["ticks"].as_i64().unwrap_or(0))?
            }
            "browser_click" => self.line.click(&page, at, 1)?,
            _ => self.line.click(&page, at, 2)?,
        }
        *self.pointed.lock().unwrap() = Some(Pointed {
            target: page.target.clone(),
            x: at.0,
            y: at.1,
        });
        let clicked = matches!(action, "browser_click" | "browser_double_click");
        let mut answer = json!({"ok":true,"pointed":self.shown_at(&page, at, clicked)});
        if action != "browser_scroll" {
            answer["hit"] = json!(hit);
        }
        if clicked {
            self.line.settle(&page.target, Duration::from_secs(3));
        }
        Ok(answer)
    }
    /// A point of the page in the tab's own measure, for the arrow people see.
    fn shown_at(&self, page: &Page, at: (f64, f64), clicked: bool) -> Value {
        let size = self
            .line
            .run(
                page,
                "[outerWidth,outerHeight,innerWidth,innerHeight,devicePixelRatio]",
            )
            .unwrap_or_default();
        let n = |at: usize| size[at].as_f64().unwrap_or(0.0);
        if n(4) <= 0.0 {
            return Value::Null;
        }
        // Outside the page Chrome counts in the screen's measure, and inside it in the page's own.
        let dense = n(4) / self.scale;
        let side = (n(0) - n(2) * dense) / 2.0;
        let above = n(1) - n(3) * dense - self.frame;
        json!({"x":side + at.0 * dense - self.frame,"y":above + at.1 * dense,"clicked":clicked})
    }
    fn keys(&self, command: &Value) -> Result<Value, String> {
        let page = self.page()?;
        self.frames.lock().unwrap().locate(
            command["frame_id"].as_str().unwrap_or(""),
            &self.tab,
            &self.line.view(&page)?,
            None,
            Instant::now(),
        )?;
        let key = command["key"].as_str().unwrap_or("");
        let typing = command["action"] == "browser_type";
        // Anything that would put characters in a field: a password stays for a person to enter. A page can
        // move the focus as text arrives, so it drops what reaches a password field after this check.
        if typing || key == "Space" {
            let asked = self.ask_script(&page, "linxtermPage.typing(1500)")?;
            crate::browser::may_type(asked.as_str())?;
        }
        if typing {
            self.line
                .write(&page, command["text"].as_str().unwrap_or(""))?;
        } else {
            self.line.key(&page, key)?;
            if key == "Return" {
                self.line.settle(&page.target, Duration::from_secs(3));
            }
        }
        Ok(json!({"ok":true}))
    }
}
