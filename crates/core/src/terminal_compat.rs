//! Terminal features the `vt100` parser lacks, rewritten into sequences it understands.
//!
//! Real programs need these. ncurses draws box lines through the DEC line drawing set, which the
//! parser ignores, so a box would otherwise show as `lqqqk`, and it shortens runs with REP.
use unicode_width::UnicodeWidthChar;

/// The most cells a screen can hold, which also bounds what one REP can produce.
const MOST_REPEATS: usize = 100_000;
const MOST_PARAMETER_BYTES: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum Segment {
    Bytes(Vec<u8>),
    /// Needs the cursor position, which only the parser knows.
    BackTab(u16),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Charset {
    Ascii,
    LineDrawing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    /// Waiting for the byte naming a character set, for G0, G1, or a set this does not track.
    Designate(usize),
    EscapeIntermediate,
    Csi,
    /// A control sequence too long to examine: passed on untouched.
    CsiPassing,
    Text,
    TextEscape,
}

pub struct Stream {
    state: State,
    parameters: Vec<u8>,
    sets: [Charset; 2],
    active: usize,
    saved: ([Charset; 2], usize),
    insert: bool,
    last: Vec<u8>,
    partial: Vec<u8>,
    output: Vec<u8>,
    segments: Vec<Segment>,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            state: State::Ground,
            parameters: Vec::new(),
            sets: [Charset::Ascii; 2],
            active: 0,
            saved: ([Charset::Ascii; 2], 0),
            insert: false,
            last: Vec::new(),
            partial: Vec::new(),
            output: Vec::new(),
            segments: Vec::new(),
        }
    }
}

fn line_drawing(byte: u8) -> Option<char> {
    Some(match byte {
        b'_' => '\u{a0}',
        b'`' => '◆',
        b'a' => '▒',
        b'b' => '␉',
        b'c' => '␌',
        b'd' => '␍',
        b'e' => '␊',
        b'f' => '°',
        b'g' => '±',
        b'h' => '␤',
        b'i' => '␋',
        b'j' => '┘',
        b'k' => '┐',
        b'l' => '┌',
        b'm' => '└',
        b'n' => '┼',
        b'o' => '⎺',
        b'p' => '⎻',
        b'q' => '─',
        b'r' => '⎼',
        b's' => '⎽',
        b't' => '├',
        b'u' => '┤',
        b'v' => '┴',
        b'w' => '┬',
        b'x' => '│',
        b'y' => '≤',
        b'z' => '≥',
        b'{' => 'π',
        b'|' => '≠',
        b'}' => '£',
        b'~' => '·',
        _ => return None,
    })
}

fn utf8_length(lead: u8) -> Option<usize> {
    match lead {
        0xc2..=0xdf => Some(2),
        0xe0..=0xef => Some(3),
        0xf0..=0xf4 => Some(4),
        _ => None,
    }
}

impl Stream {
    pub fn feed(&mut self, input: &[u8]) -> Vec<Segment> {
        for &byte in input {
            self.byte(byte);
        }
        self.flush();
        std::mem::take(&mut self.segments)
    }

    /// Whether what was passed on so far ends with a whole sequence, so that one of LinXTerm's own can follow.
    pub fn between_sequences(&self) -> bool {
        !matches!(
            self.state,
            State::EscapeIntermediate | State::CsiPassing | State::Text | State::TextEscape
        )
    }

    fn flush(&mut self) {
        if !self.output.is_empty() {
            self.segments
                .push(Segment::Bytes(std::mem::take(&mut self.output)));
        }
    }

    fn byte(&mut self, byte: u8) {
        match self.state {
            State::Ground => self.ground(byte),
            State::Escape => self.escape(byte),
            State::Designate(slot) => {
                if slot < 2 {
                    self.sets[slot] = if byte == b'0' {
                        Charset::LineDrawing
                    } else {
                        Charset::Ascii
                    };
                }
                self.state = State::Ground;
            }
            State::EscapeIntermediate => {
                self.output.push(byte);
                if byte >= 0x30 {
                    self.state = State::Ground;
                }
            }
            State::Csi => self.csi(byte),
            State::CsiPassing => {
                self.output.push(byte);
                if (0x40..=0x7e).contains(&byte) || byte == 0x18 || byte == 0x1a {
                    self.state = State::Ground;
                }
            }
            State::Text => match byte {
                0x1b => self.state = State::TextEscape,
                0x07 | 0x18 | 0x1a => {
                    self.output.push(byte);
                    self.state = State::Ground;
                }
                _ => self.output.push(byte),
            },
            State::TextEscape => {
                self.output.extend_from_slice(b"\x1b\\");
                self.state = State::Ground;
                // ESC ends the string whatever follows, and may begin another sequence.
                if byte != b'\\' {
                    self.escape(byte);
                }
            }
        }
    }

    fn ground(&mut self, byte: u8) {
        if !self.partial.is_empty() {
            if byte & 0xc0 == 0x80 {
                self.partial.push(byte);
                if utf8_length(self.partial[0]) == Some(self.partial.len()) {
                    let bytes = std::mem::take(&mut self.partial);
                    self.graphic(&bytes);
                }
                return;
            }
            // Not valid UTF-8: the parser decides how to show it.
            self.output.append(&mut self.partial);
        }
        match byte {
            0x1b => self.state = State::Escape,
            0x0e => self.active = 1,
            0x0f => self.active = 0,
            0x20..=0x7e => {
                if self.sets[self.active] == Charset::LineDrawing {
                    if let Some(mapped) = line_drawing(byte) {
                        let mut buffer = [0; 4];
                        let bytes = mapped.encode_utf8(&mut buffer).as_bytes().to_vec();
                        self.graphic(&bytes);
                        return;
                    }
                }
                self.graphic(&[byte]);
            }
            _ if utf8_length(byte).is_some() => self.partial.push(byte),
            _ => self.output.push(byte),
        }
    }

    fn graphic(&mut self, bytes: &[u8]) {
        let character = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| text.chars().next());
        let width = character.and_then(UnicodeWidthChar::width).unwrap_or(0);
        if self.insert && width > 0 {
            self.output
                .extend_from_slice(format!("\x1b[{width}@").as_bytes());
        }
        self.output.extend_from_slice(bytes);
        // A combining mark belongs to the character before it, so that stays the one repeated.
        if width > 0 {
            self.last.clear();
            self.last.extend_from_slice(bytes);
        }
    }

    fn escape(&mut self, byte: u8) {
        self.state = State::Ground;
        match byte {
            0x1b => self.state = State::Escape,
            0x18 | 0x1a => self.output.push(byte),
            b'(' => self.state = State::Designate(0),
            b')' => self.state = State::Designate(1),
            b'*' | b'+' => self.state = State::Designate(2),
            b'[' => {
                self.parameters.clear();
                self.state = State::Csi;
            }
            b']' | b'P' | b'_' | b'^' | b'X' => {
                self.output.extend_from_slice(&[0x1b, byte]);
                self.state = State::Text;
            }
            b'D' => self.output.push(b'\n'),
            b'E' => self.output.extend_from_slice(b"\r\n"),
            b'c' => {
                self.reset();
                self.output.extend_from_slice(b"\x1bc");
            }
            b'7' => {
                self.saved = (self.sets, self.active);
                self.output.extend_from_slice(b"\x1b7");
            }
            b'8' => {
                (self.sets, self.active) = self.saved;
                self.output.extend_from_slice(b"\x1b8");
            }
            0x20..=0x2f => {
                self.output.extend_from_slice(&[0x1b, byte]);
                self.state = State::EscapeIntermediate;
            }
            _ => self.output.extend_from_slice(&[0x1b, byte]),
        }
    }

    fn reset(&mut self) {
        self.sets = [Charset::Ascii; 2];
        self.active = 0;
        self.saved = ([Charset::Ascii; 2], 0);
        self.insert = false;
    }

    fn csi(&mut self, byte: u8) {
        match byte {
            0x20..=0x3f => {
                self.parameters.push(byte);
                if self.parameters.len() > MOST_PARAMETER_BYTES {
                    self.pass_parameters();
                    self.state = State::CsiPassing;
                }
            }
            0x40..=0x7e => {
                self.state = State::Ground;
                self.csi_final(byte);
            }
            0x1b => {
                self.parameters.clear();
                self.state = State::Escape;
            }
            0x18 | 0x1a => {
                self.parameters.clear();
                self.output.push(byte);
                self.state = State::Ground;
            }
            // Controls take effect inside a sequence.
            _ => self.output.push(byte),
        }
    }

    fn pass_parameters(&mut self) {
        self.output.extend_from_slice(b"\x1b[");
        self.output.append(&mut self.parameters);
    }

    fn pass_as(&mut self, last: u8) {
        self.pass_parameters();
        self.output.push(last);
    }

    fn count(&self) -> usize {
        let first = self.parameters.split(|b| *b == b';').next().unwrap_or(&[]);
        std::str::from_utf8(first)
            .ok()
            .and_then(|text| text.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(1)
    }

    fn csi_final(&mut self, last: u8) {
        if self.parameters == b"!" && last == b'p' {
            // A soft reset moves nothing, while setting the scroll region homes the cursor.
            self.parameters.clear();
            self.reset();
            self.output
                .extend_from_slice(b"\x1b[m\x1b7\x1b[r\x1b8\x1b[?25h\x1b[?1l\x1b>");
            return;
        }
        let plain = self
            .parameters
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b';');
        if !plain {
            self.pass_as(last);
            return;
        }
        match last {
            b'b' => {
                let repeats = self.count().min(MOST_REPEATS);
                self.parameters.clear();
                let bytes = self.last.clone();
                if !bytes.is_empty() {
                    for _ in 0..repeats {
                        self.graphic(&bytes);
                    }
                }
            }
            b'f' => self.pass_as(b'H'),
            b'`' => self.pass_as(b'G'),
            b'a' => self.pass_as(b'C'),
            b'e' => self.pass_as(b'B'),
            b's' if self.parameters.is_empty() => {
                self.saved = (self.sets, self.active);
                self.output.extend_from_slice(b"\x1b7");
            }
            b'u' if self.parameters.is_empty() => {
                (self.sets, self.active) = self.saved;
                self.output.extend_from_slice(b"\x1b8");
            }
            b'I' => {
                let count = self.count().min(400);
                self.parameters.clear();
                self.output.resize(self.output.len() + count, b'\t');
            }
            b'Z' => {
                let count = self.count().min(400) as u16;
                self.parameters.clear();
                self.flush();
                self.segments.push(Segment::BackTab(count));
            }
            b'h' | b'l' => {
                if self.parameters.split(|b| *b == b';').any(|p| p == b"4") {
                    self.insert = last == b'h';
                }
                self.pass_as(last);
            }
            _ => self.pass_as(last),
        }
    }
}
