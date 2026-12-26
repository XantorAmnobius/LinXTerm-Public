//! The windows on an X server of LinXTerm's own: which programs' windows are there, and
//! moving, raising and closing them. Chrome in a tab on Linux has no window manager there, so LinXTerm
//! does what one would. It speaks the few requests of the X protocol this takes.
use std::collections::HashMap;
use std::io::{Read, Write};

const ANY_TYPE: u32 = 0;
#[cfg(unix)]
const WAIT: std::time::Duration = std::time::Duration::from_millis(1500);
/// A reply is small: names, lists of windows and places.
const MOST_REPLY: usize = 1 << 20;

pub trait Wire: Read + Write + Send {}
impl<T: Read + Write + Send> Wire for T {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub window: u32,
    pub title: String,
    /// The program's class, such as Google-chrome.
    pub class: String,
    /// What the window is for: Chrome calls its whole windows "browser".
    pub role: String,
    pub process: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Set by a program for its menus and tooltips, which place themselves.
    pub own_place: bool,
}

pub struct Desk {
    wire: Box<dyn Wire>,
    root: u32,
    sequence: u16,
    atoms: HashMap<&'static str, u32>,
    /// An answer did not come in time. What comes later may belong to another question, so nothing more is
    /// asked here and the caller opens a new connection.
    lost: bool,
}

const NO_ANSWER: &str = "The tab's X server does not answer.";

fn failed(_: std::io::Error) -> String {
    NO_ANSWER.into()
}

fn pad(size: usize) -> usize {
    (4 - size % 4) % 4
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes
        .get(at..at + 2)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Desk {
    /// The X server `display` of this computer, with the cookie LinXTerm gave it.
    #[cfg(unix)]
    pub fn open(display: u32, cookie: &[u8]) -> Result<Self, String> {
        let wire = std::os::unix::net::UnixStream::connect(format!("/tmp/.X11-unix/X{display}"))
            .map_err(failed)?;
        wire.set_read_timeout(Some(WAIT)).map_err(failed)?;
        wire.set_write_timeout(Some(WAIT)).map_err(failed)?;
        Self::greet(Box::new(wire), cookie)
    }
    #[cfg(not(unix))]
    pub fn open(_display: u32, _cookie: &[u8]) -> Result<Self, String> {
        Err("X servers are used on Linux.".into())
    }
    #[cfg(unix)]
    fn greet(mut wire: Box<dyn Wire>, cookie: &[u8]) -> Result<Self, String> {
        let name = b"MIT-MAGIC-COOKIE-1";
        let mut hello = vec![b'l', 0];
        for number in [11u16, 0, name.len() as u16, cookie.len() as u16, 0] {
            hello.extend_from_slice(&number.to_le_bytes());
        }
        for part in [&name[..], cookie] {
            hello.extend_from_slice(part);
            hello.resize(hello.len() + pad(part.len()), 0);
        }
        wire.write_all(&hello).map_err(failed)?;
        let mut head = [0u8; 8];
        wire.read_exact(&mut head).map_err(failed)?;
        let mut rest = vec![0u8; usize::from(u16_at(&head, 6)) * 4];
        wire.read_exact(&mut rest).map_err(failed)?;
        if head[0] != 1 {
            return Err("The tab's X server refused LinXTerm.".into());
        }
        let (vendor, formats) = (usize::from(u16_at(&rest, 16)), usize::from(rest[21]));
        let screen = 32 + vendor + pad(vendor) + formats * 8;
        let mut desk = Desk {
            wire,
            root: u32_at(&rest, screen),
            sequence: 0,
            atoms: HashMap::new(),
            lost: false,
        };
        for atom in [
            "_NET_WM_NAME",
            "_NET_WM_PID",
            "WM_PROTOCOLS",
            "WM_DELETE_WINDOW",
            "WM_WINDOW_ROLE",
        ] {
            let mut body = (atom.len() as u16).to_le_bytes().to_vec();
            body.extend([0, 0]);
            body.extend_from_slice(atom.as_bytes());
            let reply = desk.ask(16, 0, &body)?;
            desk.atoms.insert(atom, u32_at(&reply, 8));
        }
        Ok(desk)
    }
    fn tell(&mut self, code: u8, detail: u8, body: &[u8]) -> Result<(), String> {
        if self.lost {
            return Err(NO_ANSWER.into());
        }
        let size = 4 + body.len() + pad(body.len());
        let mut request = vec![code, detail];
        request.extend_from_slice(&((size / 4) as u16).to_le_bytes());
        request.extend_from_slice(body);
        request.resize(size, 0);
        self.sequence = self.sequence.wrapping_add(1);
        self.wire.write_all(&request).map_err(|e| {
            self.lost = true;
            failed(e)
        })
    }
    fn hear(&mut self, reply: &mut [u8]) -> Result<(), String> {
        self.wire.read_exact(reply).map_err(|e| {
            self.lost = true;
            failed(e)
        })
    }
    /// The answer to a request. A window can go at any moment, so an error is only for that request.
    fn ask(&mut self, code: u8, detail: u8, body: &[u8]) -> Result<Vec<u8>, String> {
        self.tell(code, detail, body)?;
        loop {
            let mut reply = vec![0u8; 32];
            self.hear(&mut reply)?;
            let mine = u16_at(&reply, 2) == self.sequence;
            match reply[0] {
                0 if mine => return Err("That window has gone.".into()),
                1 => {
                    let more = u32_at(&reply, 4) as usize * 4;
                    if more > MOST_REPLY {
                        self.lost = true;
                        return Err("The tab's X server sent too much.".into());
                    }
                    reply.resize(32 + more, 0);
                    self.hear(&mut reply[32..])?;
                    if mine {
                        return Ok(reply);
                    }
                }
                // Events, and errors of requests that had no answer.
                _ => {}
            }
        }
    }
    fn property(&mut self, window: u32, name: u32) -> Vec<u8> {
        let mut body = Vec::new();
        for number in [window, name, ANY_TYPE, 0, 256] {
            body.extend_from_slice(&number.to_le_bytes());
        }
        let Ok(reply) = self.ask(20, 0, &body) else {
            return Vec::new();
        };
        let size = u32_at(&reply, 16) as usize * usize::from(reply[1]) / 8;
        reply
            .get(32..32 + size)
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    }
    /// The windows shown on the desk, lowest first.
    pub fn windows(&mut self) -> Result<Vec<Seen>, String> {
        let root = self.root;
        let tree = self.ask(15, 0, &root.to_le_bytes())?;
        let mut seen = Vec::new();
        for at in 0..usize::from(u16_at(&tree, 16)) {
            let window = u32_at(&tree, 32 + at * 4);
            let Ok(about) = self.ask(3, 0, &window.to_le_bytes()) else {
                continue;
            };
            // Shown (2), and one that draws (1).
            if about.get(26) != Some(&2) || u16_at(&about, 12) != 1 {
                continue;
            }
            let Ok(place) = self.ask(14, 0, &window.to_le_bytes()) else {
                continue;
            };
            let class = self.property(window, 67);
            let (name, process) = (self.atoms["_NET_WM_NAME"], self.atoms["_NET_WM_PID"]);
            let (title, process) = (self.property(window, name), self.property(window, process));
            let role = self.property(window, self.atoms["WM_WINDOW_ROLE"]);
            seen.push(Seen {
                window,
                title: String::from_utf8_lossy(&title).into_owned(),
                class: String::from_utf8_lossy(class.split(|b| *b == 0).nth(1).unwrap_or_default())
                    .into_owned(),
                role: String::from_utf8_lossy(&role).into_owned(),
                process: u32_at(&process, 0),
                x: i32::from(u16_at(&place, 12) as i16),
                y: i32::from(u16_at(&place, 14) as i16),
                width: u32::from(u16_at(&place, 16)),
                height: u32::from(u16_at(&place, 18)),
                own_place: about.get(27) == Some(&1),
            });
        }
        // Windows without an answer would be missing here, as if they had been closed.
        if self.lost {
            return Err(NO_ANSWER.into());
        }
        Ok(seen)
    }
    /// Puts a window somewhere, above the others when asked.
    pub fn place(
        &mut self,
        window: u32,
        (x, y, width, height): (i32, i32, u32, u32),
        above: bool,
    ) -> Result<(), String> {
        let mut body = window.to_le_bytes().to_vec();
        // Place and size, and for `above` the order.
        let mask: u16 = if above { 0x4f } else { 0x0f };
        body.extend_from_slice(&mask.to_le_bytes());
        body.extend([0, 0]);
        for number in [x as u32, y as u32, width.max(1), height.max(1)] {
            body.extend_from_slice(&number.to_le_bytes());
        }
        if above {
            body.extend_from_slice(&0u32.to_le_bytes());
        }
        self.tell(12, 0, &body)
    }
    /// Gives a window the keyboard.
    pub fn focus(&mut self, window: u32) -> Result<(), String> {
        let mut body = window.to_le_bytes().to_vec();
        body.extend_from_slice(&0u32.to_le_bytes());
        self.tell(42, 1, &body)
    }
    /// Presses a key and lets it go, for the window that has the keyboard. It goes the way a real key does,
    /// which programs take where they ignore one sent to them.
    pub fn press(&mut self, symbol: u32) -> Result<(), String> {
        let name = b"XTEST";
        let mut body = (name.len() as u16).to_le_bytes().to_vec();
        body.extend([0, 0]);
        body.extend_from_slice(name);
        let reply = self.ask(98, 0, &body)?;
        if reply[8] != 1 {
            return Err("The tab's X server takes no keys from LinXTerm.".into());
        }
        let major = reply[9];
        let (first, count) = (8u8, 248u8);
        let keys = self.ask(101, 0, &[first, count, 0, 0])?;
        let each = usize::from(keys[1]).max(1);
        let key = (0..usize::from(count))
            .find(|k| u32_at(&keys, 32 + k * each * 4) == symbol)
            .ok_or("The tab's X server has no such key.")? as u8
            + first;
        for kind in [2u8, 3] {
            let mut body = vec![kind, key];
            body.resize(32, 0);
            self.tell(major, 2, &body)?;
        }
        Ok(())
    }
    /// Asks a program to close a window, as its close button would.
    pub fn close(&mut self, window: u32) -> Result<(), String> {
        let mut body = window.to_le_bytes().to_vec();
        body.extend_from_slice(&0u32.to_le_bytes());
        let mut event = vec![33u8, 32, 0, 0];
        for number in [
            window,
            self.atoms["WM_PROTOCOLS"],
            self.atoms["WM_DELETE_WINDOW"],
            0,
            0,
            0,
            0,
        ] {
            event.extend_from_slice(&number.to_le_bytes());
        }
        body.extend_from_slice(&event);
        self.tell(25, 0, &body)
    }
}
