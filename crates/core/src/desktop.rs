//! GUI-owned remote desktop authorization and screenshot coordinate leases.
use crate::agent_picture::{Pointer, Region, Shot};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct DesktopState {
    pub generation: String,
    native_generation: u64,
    dimensions: (u64, u64),
    remote_size: (u64, u64),
    /// The latest pictures an agent may still act on, oldest first: a picture returned after a click
    /// does not end the one the click was chosen from.
    leases: Vec<Lease>,
    pub pointer: Pointer,
}
const MOST_LEASES: usize = 8;
struct Lease {
    id: String,
    shot: Shot,
    captured: Instant,
}
fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate desktop observation identity.")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
impl DesktopState {
    pub fn observe(
        &mut self,
        native: u64,
        width: u64,
        height: u64,
        remote: (u64, u64),
    ) -> Result<(), String> {
        if self.generation.is_empty() || native != self.native_generation {
            self.generation = token()?;
            self.native_generation = native;
            self.leases.clear();
            self.pointer.forget();
        }
        if self.dimensions != (width, height) || self.remote_size != remote {
            self.leases.clear();
            self.pointer.forget();
            self.dimensions = (width, height);
            self.remote_size = remote;
        }
        Ok(())
    }
    /// The whole desktop, as the pictures and the input see it.
    pub fn whole(&self) -> Region {
        Region::whole(self.dimensions.0 as f64, self.dimensions.1 as f64)
    }
    pub fn capture(&mut self, region: Region, width: u64, height: u64) -> Result<String, String> {
        if width == 0 || height == 0 || self.dimensions.0 == 0 || self.dimensions.1 == 0 {
            return Err("Desktop frame is not ready.".into());
        }
        let id = token()?;
        if self.leases.len() == MOST_LEASES {
            self.leases.remove(0);
        }
        self.leases.push(Lease {
            id: id.clone(),
            shot: Shot {
                region,
                image: (width as u32, height as u32),
            },
            captured: Instant::now(),
        });
        Ok(id)
    }
    /// A picture still good to act on.
    fn lease(&self, frame_id: Option<&str>) -> Result<&Shot, String> {
        self.leases
            .iter()
            .find(|l| Some(l.id.as_str()) == frame_id)
            .filter(|l| l.captured.elapsed() <= Duration::from_secs(30))
            .map(|l| &l.shot)
            .ok_or_else(|| "Desktop observation expired or the connection/display changed. Capture a fresh screenshot before input.".into())
    }
    /// The part of an earlier picture to enlarge.
    pub fn part(&self, frame_id: &str, part: [u32; 4]) -> Result<Region, String> {
        let [x, y, width, height] = part;
        self.lease(Some(frame_id))?.part(x, y, width, height)
    }
    pub fn action(&self, a: &Value) -> Result<Value, String> {
        if self.leases.is_empty() {
            return Err("Capture this desktop before input.".into());
        }
        let wanted = a["frame_id"]
            .as_str()
            .filter(|_| a["connection_generation"].as_str() == Some(self.generation.as_str()));
        let frame = self.lease(wanted)?;
        let mut events = Vec::new();
        let point = |x: &str, y: &str| -> Result<(u64, u64), String> {
            let x = a[x]
                .as_u64()
                .filter(|x| *x < u64::from(frame.image.0))
                .ok_or("x is outside the captured image.")?;
            let y = a[y]
                .as_u64()
                .filter(|y| *y < u64::from(frame.image.1))
                .ok_or("y is outside the captured image.")?;
            let (x, y) = frame
                .locate(x as u32, y as u32)
                .ok_or("That point is outside the captured image.")?;
            Ok((x as u64, y as u64))
        };
        let button = || -> Result<u64, String> {
            match a
                .get("button")
                .map(|v| v.as_str().ok_or("button must be a string."))
                .transpose()?
                .unwrap_or("left")
            {
                "left" => Ok(1),
                "right" => Ok(2),
                "middle" => Ok(4),
                _ => Err("button must be left, right or middle.".into()),
            }
        };
        let allowed: &[&str] = match a["action"].as_str().unwrap_or("") {
            "move" => {
                let (x, y) = point("x", "y")?;
                events.push(json!({"op":"move","x":x,"y":y}));
                &["x", "y"]
            }
            "click" | "double_click" | "drag" => {
                let (x, y) = point("x", "y")?;
                let b = button()?;
                events.push(json!({"op":"move","x":x,"y":y}));
                if a["action"] == "drag" {
                    let (tx, ty) = point("to_x", "to_y")?;
                    events.push(json!({"op":"button","x":x,"y":y,"button":b,"down":true}));
                    for step in 1..=16 {
                        events.push(json!({"op":"move","x":(x as i64+(tx as i64-x as i64)*step/16),"y":(y as i64+(ty as i64-y as i64)*step/16),"held_button":b}));
                    }
                    events.push(json!({"op":"button","x":tx,"y":ty,"button":b,"down":false}));
                    &["x", "y", "to_x", "to_y", "button"]
                } else {
                    for _ in 0..if a["action"] == "double_click" { 2 } else { 1 } {
                        events.push(json!({"op":"button","x":x,"y":y,"button":b,"down":true}));
                        events.push(json!({"op":"button","x":x,"y":y,"button":b,"down":false}));
                    }
                    &["x", "y", "button"]
                }
            }
            "scroll" => {
                let (x, y) = point("x", "y")?;
                let ticks = a["ticks"]
                    .as_i64()
                    .filter(|n| *n != 0 && (-10..=10).contains(n))
                    .ok_or("ticks must be -10..-1 (down) or 1..10 (up).")?;
                for _ in 0..ticks.abs() {
                    events
                        .push(json!({"op":"wheel","x":x,"y":y,"delta":if ticks>0{120}else{-120}}));
                }
                &["x", "y", "ticks"]
            }
            "text" => {
                let text=a["text"].as_str().filter(|s|!s.is_empty() && s.chars().count()<=256 && !s.chars().any(|c|c=='\0' || (c.is_control() && c!='\n' && c!='\r' && c!='\t'))).ok_or("text must contain 1–256 characters, without unsupported control characters.")?;
                events.push(json!({"op":"text","text":text}));
                &["text"]
            }
            "key" => {
                let chord = a["key"].as_str().ok_or("Choose a key or chord.")?;
                let codes = key_codes(chord)?;
                for code in &codes {
                    events.push(json!({"op":"scan","code":code,"down":true}));
                }
                for code in codes.iter().rev() {
                    events.push(json!({"op":"scan","code":code,"down":false}));
                }
                &["key"]
            }
            _ => return Err("Choose click, double_click, move, drag, scroll, key or text.".into()),
        };
        let object = a.as_object().ok_or("Arguments must be an object.")?;
        if object.keys().any(|k| {
            !allowed.contains(&k.as_str())
                && !["desktop_id", "action", "frame_id", "connection_generation"]
                    .contains(&k.as_str())
        }) {
            return Err("Unexpected argument for this desktop action.".into());
        }
        Ok(json!({"events":events}))
    }
    /// The agent's pointer for the window's own picture, as a share of the desktop's width and height.
    pub fn shown_pointer(&self) -> Option<Value> {
        let mut pointer = self.pointer.shown()?;
        for (key, size) in [("x", self.dimensions.0), ("y", self.dimensions.1)] {
            pointer[key] = json!(pointer[key].as_f64()? / size.max(1) as f64);
        }
        Some(pointer)
    }
    /// The desktop's own pixels for one of the pixels pictures and input use, which differ when the
    /// window shows the desktop at another size.
    pub fn own_scale(&self) -> (f64, f64) {
        let scale = |shown: u64, own: u64| {
            if own == 0 {
                1.0
            } else {
                shown as f64 / own as f64
            }
        };
        (
            scale(self.dimensions.0, self.remote_size.0),
            scale(self.dimensions.1, self.remote_size.1),
        )
    }
    /// Notes where an action's events left the pointer, for drawing it.
    pub fn pointed(&mut self, events: &Value) {
        let events = events["events"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let place = |e: &Value| e["x"].as_f64().zip(e["y"].as_f64());
        if let Some((x, y)) = events.iter().rev().find_map(place) {
            let clicked = events.iter().any(|e| e["op"] == "button");
            self.pointer.moved(x, y, clicked);
        }
    }
}
pub fn key_codes(chord: &str) -> Result<Vec<u16>, String> {
    let parts: Vec<_> = chord.split('+').collect();
    if parts.is_empty() || parts.len() > 5 {
        return Err("Use a key with at most four modifiers.".into());
    }
    let mut codes = Vec::new();
    for (i, key) in parts.iter().enumerate() {
        let key = key.to_ascii_lowercase();
        let modifier = match key.as_str() {
            "ctrl" | "control" => Some(0x1d),
            "alt" => Some(0x38),
            "shift" => Some(0x2a),
            "win" | "super" | "meta" => Some(0x15b),
            _ => None,
        };
        let code = if i + 1 < parts.len() {
            modifier.ok_or("Only modifiers may precede the final key.")?
        } else {
            match key.as_str() {
                "enter" | "return" => 0x1c,
                "escape" | "esc" => 1,
                "tab" => 0xf,
                "backspace" => 0xe,
                "space" => 0x39,
                "delete" => 0x153,
                "insert" => 0x152,
                "home" => 0x147,
                "end" => 0x14f,
                "pageup" => 0x149,
                "pagedown" => 0x151,
                "left" => 0x14b,
                "right" => 0x14d,
                "up" => 0x148,
                "down" => 0x150,
                _ => {
                    if let Some(n) = key
                        .strip_prefix('f')
                        .and_then(|v| v.parse::<u16>().ok())
                        .filter(|n| (1..=12).contains(n))
                    {
                        if n <= 10 {
                            0x3a + n
                        } else {
                            0x57 + n - 11
                        }
                    } else {
                        let letters = "qwertyuiopasdfghjklzxcvbnm";
                        let scans = [
                            0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1e, 0x1f,
                            0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x2c, 0x2d, 0x2e, 0x2f, 0x30,
                            0x31, 0x32,
                        ];
                        if key.len() == 1 {
                            if let Some(index) = letters.find(&key) {
                                scans[index]
                            } else if key == "0" {
                                0x0b
                            } else if let Some(n) =
                                key.parse::<u16>().ok().filter(|n| (1..=9).contains(n))
                            {
                                n + 1
                            } else {
                                return Err(
                                    "Unsupported named key; use text for characters.".into()
                                );
                            }
                        } else {
                            return Err("Unsupported named key; use text for characters.".into());
                        }
                    }
                }
            }
        };
        if codes.contains(&code) {
            return Err("Repeated key in chord.".into());
        }
        codes.push(code);
    }
    Ok(codes)
}
