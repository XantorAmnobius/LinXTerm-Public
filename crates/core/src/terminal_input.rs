//! What a terminal sends for keys and the mouse, following xterm's conventions.
use vt100::{MouseProtocolEncoding, MouseProtocolMode};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}
impl Mods {
    fn parameter(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
    fn any(self) -> bool {
        self.shift || self.alt || self.ctrl
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    Tab,
    Backtab,
    Backspace,
    Return,
    Insert,
    Delete,
    Home,
    End,
    Left,
    Up,
    Right,
    Down,
    PageUp,
    PageDown,
    F(u8),
    /// A key that makes a character, named by its ASCII value where it has one.
    Character(char),
    /// A keypad key: a digit, `.`, `+`, `-`, `*`, `/`, or `\r` for Enter.
    Keypad(char),
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyModes {
    pub application_cursor: bool,
    pub backspace_ctrl_h: bool,
    /// The program asked for application keypad keys, and the keyboard profile lets it.
    pub application_keypad: bool,
    /// Alt sets the eighth bit of an ASCII character instead of sending Escape first.
    pub alt_meta: bool,
}

/// Ctrl plus these make the control characters that have no letter of their own.
fn control_character(key: char) -> Option<char> {
    Some(match key {
        'A'..='Z' => (key as u8 - b'A' + 1) as char,
        'a'..='z' => (key as u8 - b'a' + 1) as char,
        ' ' | '@' | '2' => '\x00',
        '[' | '3' => '\x1b',
        '\\' | '4' => '\x1c',
        ']' | '5' => '\x1d',
        '^' | '~' | '6' => '\x1e',
        '_' | '/' | '-' | '7' => '\x1f',
        '?' | '8' => '\x7f',
        _ => return None,
    })
}

/// The keys xterm gives a final letter: plain they use SS3 or CSI by mode, with modifiers always CSI.
fn lettered(letter: char, mods: Mods, application: bool) -> String {
    if mods.any() {
        format!("\x1b[1;{}{letter}", mods.parameter())
    } else if application {
        format!("\x1bO{letter}")
    } else {
        format!("\x1b[{letter}")
    }
}

/// The keys xterm gives a number.
fn numbered(number: u8, mods: Mods) -> String {
    if mods.any() {
        format!("\x1b[{number};{}~", mods.parameter())
    } else {
        format!("\x1b[{number}~")
    }
}

fn with_alt(value: &str, mods: Mods, meta: bool) -> String {
    let mut chars = value.chars();
    match (mods.alt, chars.next(), chars.next()) {
        (true, Some(c), None) if meta && (c.is_ascii_graphic() || c == ' ') => {
            char::from_u32(c as u32 | 0x80).unwrap_or(c).to_string()
        }
        (true, _, _) => format!("\x1b{value}"),
        _ => value.into(),
    }
}
/// xterm's application keypad: SS3 and a letter for each key.
fn keypad(key: char) -> Option<char> {
    Some(match key {
        '0'..='9' => (b'p' + (key as u8 - b'0')) as char,
        '.' => 'n',
        '+' => 'k',
        '-' => 'm',
        '*' => 'j',
        '/' => 'o',
        '\r' => 'M',
        _ => return None,
    })
}

pub fn encode_key(key: Key, text: &str, mods: Mods, modes: KeyModes) -> Option<String> {
    let application = modes.application_cursor;
    let meta = modes.alt_meta;
    Some(match key {
        Key::Keypad(c) if modes.application_keypad && !mods.any() => {
            format!("\x1bO{}", keypad(c)?)
        }
        Key::Keypad('\r') => with_alt("\r", mods, meta),
        Key::Keypad(c) => return encode_character(c, text, mods, meta),
        Key::Escape => with_alt("\x1b", mods, meta),
        Key::Return => with_alt("\r", mods, meta),
        Key::Tab if mods.shift => "\x1b[Z".into(),
        Key::Tab => with_alt("\t", mods, meta),
        Key::Backtab => "\x1b[Z".into(),
        Key::Backspace => {
            // Ctrl gives the other erase character, as xterm does.
            let ctrl_h = modes.backspace_ctrl_h != mods.ctrl;
            with_alt(if ctrl_h { "\x08" } else { "\x7f" }, mods, meta)
        }
        Key::Up => lettered('A', mods, application),
        Key::Down => lettered('B', mods, application),
        Key::Right => lettered('C', mods, application),
        Key::Left => lettered('D', mods, application),
        Key::Home => lettered('H', mods, application),
        Key::End => lettered('F', mods, application),
        Key::Insert => numbered(2, mods),
        Key::Delete => numbered(3, mods),
        Key::PageUp => numbered(5, mods),
        Key::PageDown => numbered(6, mods),
        Key::F(number @ 1..=4) => lettered((b'P' + number - 1) as char, mods, true),
        Key::F(number @ 5..=12) => numbered(
            [15, 17, 18, 19, 20, 21, 23, 24][usize::from(number) - 5],
            mods,
        ),
        Key::F(_) => return None,
        Key::Character(character) => return encode_character(character, text, mods, meta),
        Key::Other => return encode_character('\0', text, mods, meta),
    })
}

fn encode_character(key: char, text: &str, mods: Mods, meta: bool) -> Option<String> {
    let printable = !text.is_empty() && text.chars().all(|c| !c.is_control());
    if mods.ctrl {
        // Windows reports AltGr as Ctrl+Alt, and only AltGr makes a character from them.
        if mods.alt && printable {
            return Some(text.into());
        }
        let control = control_character(key)?;
        return Some(with_alt(&control.to_string(), mods, meta));
    }
    printable.then(|| with_alt(text, mods, meta))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
    WheelUp,
    WheelDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub button: MouseButton,
    pub column: u16,
    pub row: u16,
    pub mods: Mods,
}

fn wanted(mode: MouseProtocolMode, event: &MouseEvent) -> bool {
    match (mode, event.action) {
        (MouseProtocolMode::None, _) => false,
        (MouseProtocolMode::Press, MouseAction::Press) => event.button != MouseButton::None,
        (MouseProtocolMode::Press, _) => false,
        (MouseProtocolMode::ButtonMotion, MouseAction::Motion) => event.button != MouseButton::None,
        (MouseProtocolMode::AnyMotion, MouseAction::Motion) => true,
        (_, MouseAction::Motion) => false,
        _ => true,
    }
}

/// `None` when the program did not ask for this event, or the encoding cannot express its place.
pub fn encode_mouse(
    mode: MouseProtocolMode,
    encoding: MouseProtocolEncoding,
    event: MouseEvent,
) -> Option<Vec<u8>> {
    if !wanted(mode, &event) {
        return None;
    }
    let button: u32 = match event.button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
    };
    let mut code = match event.action {
        MouseAction::WheelUp => 64,
        MouseAction::WheelDown => 65,
        MouseAction::Motion => 32 + button,
        MouseAction::Press | MouseAction::Release => button,
    };
    // X10 mode reports no modifiers.
    if mode != MouseProtocolMode::Press {
        code += 4 * u32::from(event.mods.shift)
            + 8 * u32::from(event.mods.alt)
            + 16 * u32::from(event.mods.ctrl);
    }
    let column = u32::from(event.column) + 1;
    let row = u32::from(event.row) + 1;
    if encoding == MouseProtocolEncoding::Sgr {
        let last = if event.action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{column};{row}{last}").into_bytes());
    }
    // The older encodings cannot say which button was released.
    if event.action == MouseAction::Release {
        code = (code & !3) | 3;
    }
    let mut bytes = b"\x1b[M".to_vec();
    if encoding == MouseProtocolEncoding::Utf8 {
        // Each value is 32 above itself, up to the last character two bytes can hold.
        for value in [code + 32, column + 32, row + 32] {
            let character = char::from_u32(value).filter(|c| c.len_utf8() <= 2)?;
            let mut buffer = [0; 4];
            bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
        }
    } else {
        for value in [code + 32, column + 32, row + 32] {
            bytes.push(u8::try_from(value).ok()?);
        }
    }
    Some(bytes)
}
