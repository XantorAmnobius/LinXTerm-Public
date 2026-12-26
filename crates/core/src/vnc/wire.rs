//! The RFB protocol's framing and picture encodings, kept apart from sockets so that each can be
//! tested byte by byte. A server chooses every size in here, so every one of them is checked.
use des::cipher::{BlockCipherEncrypt, KeyInit};

/// Far larger than any real desktop, and it bounds what a server can make this client allocate.
pub const MOST_WIDTH: u16 = 16384;
pub const MOST_HEIGHT: u16 = 16384;
const MOST_PIXELS: usize = 64 * 1024 * 1024;
pub const MOST_CUT_TEXT: u32 = 1024 * 1024;
/// A compressed rectangle larger than this could not be a sensible picture of any allowed desktop.
pub const MOST_ZRLE_BYTES: u32 = 256 * 1024 * 1024;

pub const ENCODING_RAW: i32 = 0;
pub const ENCODING_COPY_RECT: i32 = 1;
pub const ENCODING_RRE: i32 = 2;
pub const ENCODING_HEXTILE: i32 = 5;
pub const ENCODING_TIGHT: i32 = 7;
pub const ENCODING_ZRLE: i32 = 16;
pub const ENCODING_DESKTOP_SIZE: i32 = -223;
/// The desktop's size with its screens, from a server whose size the viewer may set.
pub const ENCODING_SCREENS: i32 = -308;
pub const ENCODING_LAST_RECT: i32 = -224;

/// Parses `RFB 003.008\n`, and returns the minor version both sides will speak.
pub fn choose_version(greeting: &[u8; 12]) -> Result<u8, String> {
    let text =
        std::str::from_utf8(greeting).map_err(|_| "This is not a VNC server.".to_string())?;
    if !text.starts_with("RFB ") || !text.ends_with('\n') || text.as_bytes()[7] != b'.' {
        return Err("This is not a VNC server.".into());
    }
    let major: u32 = text[4..7]
        .parse()
        .map_err(|_| "This is not a VNC server.".to_string())?;
    let minor: u32 = text[8..11]
        .parse()
        .map_err(|_| "This is not a VNC server.".to_string())?;
    match (major, minor) {
        (3, 3) => Ok(3),
        (3, 7) => Ok(7),
        // 3.8 and whatever later ones a server names all speak 3.8 to a client that asks for it.
        (3, m) if m >= 8 => Ok(8),
        (m, _) if m > 3 => Ok(8),
        // Some servers report an odd minor version, such as 3.889 or 3.5, and speak 3.3.
        (3, _) => Ok(3),
        _ => Err(format!(
            "This VNC server speaks an unsupported version, {major}.{minor}."
        )),
    }
}

pub fn version_reply(minor: u8) -> &'static [u8; 12] {
    match minor {
        8 => b"RFB 003.008\n",
        7 => b"RFB 003.007\n",
        _ => b"RFB 003.003\n",
    }
}

/// VNC authentication: DES over the challenge, keyed on the password's first eight bytes with each
/// byte's bits reversed. It is what the protocol defines, and it is weak, which the interface says.
pub fn vnc_response(password: &[u8], challenge: &[u8; 16]) -> [u8; 16] {
    let mut key = [0_u8; 8];
    for (slot, byte) in key.iter_mut().zip(password) {
        *slot = byte.reverse_bits();
    }
    let cipher = des::Des::new_from_slice(&key).expect("a DES key is eight bytes");
    let mut out = *challenge;
    for start in [0, 8] {
        let block: &mut [u8; 8] = (&mut out[start..start + 8])
            .try_into()
            .expect("eight bytes");
        cipher.encrypt_block(block.into());
    }
    out
}

/// What this client asks for: 32 bits a pixel, which a `QImage::Format_RGB32` holds directly.
pub fn set_pixel_format() -> [u8; 20] {
    let mut message = [0_u8; 20];
    message[0] = 0;
    message[4] = 32; // bits per pixel
    message[5] = 24; // depth
    message[6] = 0; // little endian
    message[7] = 1; // true colour
    message[8..10].copy_from_slice(&255_u16.to_be_bytes());
    message[10..12].copy_from_slice(&255_u16.to_be_bytes());
    message[12..14].copy_from_slice(&255_u16.to_be_bytes());
    message[14] = 16; // red shift
    message[15] = 8; // green shift
    message[16] = 0; // blue shift
    message
}

/// `screens` for a desktop of LinXTerm's own, whose size follows its tab.
pub fn set_encodings(screens: bool) -> Vec<u8> {
    let mut encodings = vec![
        ENCODING_TIGHT,
        ENCODING_ZRLE,
        ENCODING_HEXTILE,
        ENCODING_RRE,
        ENCODING_COPY_RECT,
        ENCODING_RAW,
        ENCODING_DESKTOP_SIZE,
        ENCODING_LAST_RECT,
    ];
    if screens {
        encodings.push(ENCODING_SCREENS);
    }
    let mut message = vec![2, 0];
    message.extend_from_slice(&(encodings.len() as u16).to_be_bytes());
    for encoding in encodings {
        message.extend_from_slice(&encoding.to_be_bytes());
    }
    message
}

/// Asks for a desktop of this size, on the one screen it has.
pub fn set_desktop_size(width: u16, height: u16, screen: u32) -> Vec<u8> {
    let mut message = vec![251, 0];
    message.extend_from_slice(&width.to_be_bytes());
    message.extend_from_slice(&height.to_be_bytes());
    message.extend_from_slice(&[1, 0]);
    message.extend_from_slice(&screen.to_be_bytes());
    message.extend_from_slice(&[0; 4]);
    message.extend_from_slice(&width.to_be_bytes());
    message.extend_from_slice(&height.to_be_bytes());
    message.extend_from_slice(&[0; 4]);
    message
}

pub fn update_request(incremental: bool, width: u16, height: u16) -> [u8; 10] {
    let mut message = [0_u8; 10];
    message[0] = 3;
    message[1] = u8::from(incremental);
    message[6..8].copy_from_slice(&width.to_be_bytes());
    message[8..10].copy_from_slice(&height.to_be_bytes());
    message
}

pub fn key_event(keysym: u32, down: bool) -> [u8; 8] {
    let mut message = [0_u8; 8];
    message[0] = 4;
    message[1] = u8::from(down);
    message[4..8].copy_from_slice(&keysym.to_be_bytes());
    message
}

pub fn pointer_event(buttons: u8, x: u16, y: u16) -> [u8; 6] {
    let mut message = [0_u8; 6];
    message[0] = 5;
    message[1] = buttons;
    message[2..4].copy_from_slice(&x.to_be_bytes());
    message[4..6].copy_from_slice(&y.to_be_bytes());
    message
}

/// The keys that type a character: Return for a line break, Tab for a tab, and the character's keysym,
/// with Shift held around a capital letter as a keyboard holds it. A server that cannot ask the client
/// about Caps Lock guesses it from capitals typed without Shift: TigerVNC's Xvnc then turns its own Caps
/// Lock on, and capitalises the characters it adds to its keyboard, so "Aλ" arrived as "AΛ" (found
/// against a real Xvnc).
pub fn typed_char(character: char) -> Vec<(u32, bool)> {
    let keysym = match character {
        '\r' | '\n' => 0xff0d,
        '\t' => 0xff09,
        other => keysym_of_char(other),
    };
    let capital =
        character.is_uppercase() && !character.to_lowercase().eq(std::iter::once(character));
    if capital {
        vec![
            (SHIFT, true),
            (keysym, true),
            (keysym, false),
            (SHIFT, false),
        ]
    } else {
        vec![(keysym, true), (keysym, false)]
    }
}

const SHIFT: u32 = 0xffe1;

/// A character's keysym: Latin-1 as itself, and the rest of Unicode in the range X11 sets aside.
pub fn keysym_of_char(character: char) -> u32 {
    let code = character as u32;
    if (0x20..=0x7e).contains(&code) || (0xa0..=0xff).contains(&code) {
        code
    } else {
        0x0100_0000 | code
    }
}

/// A Qt key code's keysym, for keys that are not text.
pub fn keysym_of_qt_key(key: i32) -> Option<u32> {
    Some(match key {
        0x0100_0000 => 0xff1b,                                            // Escape
        0x0100_0001 => 0xff09,                                            // Tab
        0x0100_0002 => 0xfe20,                                            // Backtab
        0x0100_0003 => 0xff08,                                            // Backspace
        0x0100_0004 => 0xff0d,                                            // Return
        0x0100_0005 => 0xff8d,                                            // Enter
        0x0100_0006 => 0xff63,                                            // Insert
        0x0100_0007 => 0xffff,                                            // Delete
        0x0100_0008 => 0xff13,                                            // Pause
        0x0100_0009 => 0xff61,                                            // Print
        0x0100_0010 => 0xff50,                                            // Home
        0x0100_0011 => 0xff57,                                            // End
        0x0100_0012 => 0xff51,                                            // Left
        0x0100_0013 => 0xff52,                                            // Up
        0x0100_0014 => 0xff53,                                            // Right
        0x0100_0015 => 0xff54,                                            // Down
        0x0100_0016 => 0xff55,                                            // Page Up
        0x0100_0017 => 0xff56,                                            // Page Down
        0x0100_0020 => 0xffe1,                                            // Shift
        0x0100_0021 => 0xffe3,                                            // Control
        0x0100_0022 => 0xffeb,                                            // Meta
        0x0100_0023 => 0xffe9,                                            // Alt
        0x0100_0024 => 0xffe5,                                            // Caps Lock
        0x0100_0025 => 0xff7f,                                            // Num Lock
        0x0100_0026 => 0xff14,                                            // Scroll Lock
        0x0100_0030..=0x0100_003b => 0xffbe + (key - 0x0100_0030) as u32, // F1 to F12
        _ => return None,
    })
}

/// A key's keysym from the names agents use, which are the same as for terminals where they overlap.
pub fn keysym_of_named(name: &str) -> Option<u32> {
    Some(match name {
        "Return" | "Enter" => 0xff0d,
        "Tab" => 0xff09,
        "Escape" | "Esc" => 0xff1b,
        "Backspace" => 0xff08,
        "Delete" => 0xffff,
        "Insert" => 0xff63,
        "Home" => 0xff50,
        "End" => 0xff57,
        "PageUp" => 0xff55,
        "PageDown" => 0xff56,
        "Left" => 0xff51,
        "Up" => 0xff52,
        "Right" => 0xff53,
        "Down" => 0xff54,
        "Space" => 0x20,
        function if function.starts_with('F') => {
            let number: u32 = function[1..].parse().ok()?;
            if !(1..=12).contains(&number) {
                return None;
            }
            0xffbe + number - 1
        }
        _ => return None,
    })
}

/// A desktop's picture, four bytes a pixel in the order the pixel format above asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

impl Frame {
    pub fn new(width: u16, height: u16) -> Result<Self, String> {
        let total = usize::from(width) * usize::from(height);
        if width == 0
            || height == 0
            || width > MOST_WIDTH
            || height > MOST_HEIGHT
            || total > MOST_PIXELS
        {
            return Err(format!(
                "The VNC server reported an unusable desktop size, {width} by {height}."
            ));
        }
        Ok(Self {
            width,
            height,
            pixels: vec![0; total * 4],
        })
    }
    pub fn check(&self, x: u16, y: u16, width: u16, height: u16) -> Result<(), String> {
        if u32::from(x) + u32::from(width) > u32::from(self.width)
            || u32::from(y) + u32::from(height) > u32::from(self.height)
        {
            return Err("The VNC server sent a rectangle outside the desktop.".into());
        }
        Ok(())
    }
    fn at(&self, x: u16, y: u16) -> usize {
        (usize::from(y) * usize::from(self.width) + usize::from(x)) * 4
    }
    /// Pixels in the order this client asked for, row by row. Callers have checked the rectangle.
    pub fn put(&mut self, x: u16, y: u16, width: u16, height: u16, source: &[u8]) {
        let row = usize::from(width) * 4;
        for line in 0..height {
            let target = self.at(x, y + line);
            let from = usize::from(line) * row;
            self.pixels[target..target + row].copy_from_slice(&source[from..from + row]);
        }
    }
    pub fn fill(&mut self, x: u16, y: u16, width: u16, height: u16, pixel: [u8; 4]) {
        for line in 0..height {
            let target = self.at(x, y + line);
            for at in (target..target + usize::from(width) * 4).step_by(4) {
                self.pixels[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    /// Overlapping rectangles copy as if through a temporary one.
    pub fn copy_rect(&mut self, x: u16, y: u16, width: u16, height: u16, from_x: u16, from_y: u16) {
        let row = usize::from(width) * 4;
        let mut copied = vec![0_u8; row * usize::from(height)];
        for line in 0..height {
            let start = self.at(from_x, from_y + line);
            let to = usize::from(line) * row;
            copied[to..to + row].copy_from_slice(&self.pixels[start..start + row]);
        }
        self.put(x, y, width, height, &copied);
    }
}

/// Reads compressed or plain bytes, and fails rather than running past the end.
pub struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .ok_or("The VNC data is too long.")?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or("The VNC server sent too little picture data.")?;
        self.at = end;
        Ok(slice)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.at
    }
}

/// How a basic Tight rectangle's bytes become pixels.
pub enum TightFilter {
    Copy,
    Palette(Vec<[u8; 4]>),
    Gradient,
}

/// A Tight pixel is red, green, blue; a frame pixel is blue, green, red and a spare byte.
pub fn tight_pixel(raw: &[u8]) -> [u8; 4] {
    [raw[2], raw[1], raw[0], 0]
}

impl TightFilter {
    /// How many bytes the rectangle's data has once inflated.
    pub fn data_size(&self, width: u16, height: u16) -> usize {
        let (w, h) = (usize::from(width), usize::from(height));
        match self {
            Self::Palette(colours) if colours.len() == 2 => w.div_ceil(8) * h,
            Self::Palette(_) => w * h,
            _ => w * h * 3,
        }
    }
}

/// Paints a basic Tight rectangle from its inflated data.
pub fn tight_paint(
    frame: &mut Frame,
    (x, y, width, height): (u16, u16, u16, u16),
    filter: &TightFilter,
    data: &[u8],
) -> Result<(), String> {
    if data.len() != filter.data_size(width, height) {
        return Err("The VNC server sent a rectangle of the wrong size.".into());
    }
    let (w, h) = (usize::from(width), usize::from(height));
    let mut pixels = Vec::with_capacity(w * h * 4);
    match filter {
        TightFilter::Copy => {
            for raw in data.chunks(3) {
                pixels.extend_from_slice(&tight_pixel(raw));
            }
        }
        TightFilter::Palette(colours) if colours.len() == 2 => {
            let stride = w.div_ceil(8);
            for row in 0..h {
                for column in 0..w {
                    let bit = data[row * stride + column / 8] >> (7 - column % 8) & 1;
                    pixels.extend_from_slice(&colours[usize::from(bit)]);
                }
            }
        }
        TightFilter::Palette(colours) => {
            for index in data {
                let colour = colours
                    .get(usize::from(*index))
                    .ok_or("The VNC server used a colour outside its palette.")?;
                pixels.extend_from_slice(colour);
            }
        }
        TightFilter::Gradient => {
            let mut above = vec![[0_u8; 3]; w];
            for row in data.chunks_exact(w.max(1) * 3) {
                let mut left = [0_u8; 3];
                let mut above_left = [0_u8; 3];
                for (column, raw) in row.chunks(3).enumerate() {
                    let mut value = [0_u8; 3];
                    for channel in 0..3 {
                        let predicted = (i32::from(left[channel])
                            + i32::from(above[column][channel])
                            - i32::from(above_left[channel]))
                        .clamp(0, 255) as u8;
                        value[channel] = raw[channel].wrapping_add(predicted);
                    }
                    pixels.extend_from_slice(&tight_pixel(&value));
                    above_left = above[column];
                    above[column] = value;
                    left = value;
                }
            }
        }
    }
    frame.put(x, y, width, height, &pixels);
    Ok(())
}

/// Clipboard text for the server, which the protocol keeps to Latin-1.
pub fn client_cut_text(text: &str) -> Vec<u8> {
    let bytes: Vec<u8> = text
        .chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .take(MOST_CUT_TEXT as usize)
        .collect();
    let mut message = vec![6, 0, 0, 0];
    message.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    message.extend_from_slice(&bytes);
    message
}

fn cpixel(cursor: &mut Cursor<'_>) -> Result<[u8; 4], String> {
    let raw = cursor.take(3)?;
    Ok([raw[0], raw[1], raw[2], 0])
}

/// One rectangle's tiles, once its zlib stream has been inflated.
pub fn decode_zrle(
    frame: &mut Frame,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    inflated: &[u8],
) -> Result<(), String> {
    const TILE: u16 = 64;
    let mut cursor = Cursor::new(inflated);
    let mut tile_y = 0;
    while tile_y < height {
        let tile_height = TILE.min(height - tile_y);
        let mut tile_x = 0;
        while tile_x < width {
            let tile_width = TILE.min(width - tile_x);
            decode_zrle_tile(
                frame,
                x + tile_x,
                y + tile_y,
                tile_width,
                tile_height,
                &mut cursor,
            )?;
            tile_x += tile_width;
        }
        tile_y += tile_height;
    }
    Ok(())
}

fn decode_zrle_tile(
    frame: &mut Frame,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    cursor: &mut Cursor<'_>,
) -> Result<(), String> {
    let total = usize::from(width) * usize::from(height);
    let mode = cursor.byte()?;
    match mode {
        0 => {
            let mut pixels = Vec::with_capacity(total * 4);
            for _ in 0..total {
                pixels.extend_from_slice(&cpixel(cursor)?);
            }
            frame.put(x, y, width, height, &pixels);
        }
        1 => frame.fill(x, y, width, height, cpixel(cursor)?),
        2..=16 => {
            let palette = palette(cursor, usize::from(mode))?;
            let bits: usize = match mode {
                2 => 1,
                3 | 4 => 2,
                _ => 4,
            };
            let mut pixels = Vec::with_capacity(total * 4);
            for _ in 0..height {
                let row = (usize::from(width) * bits).div_ceil(8);
                let packed = cursor.take(row)?;
                for column in 0..usize::from(width) {
                    let bit = column * bits;
                    let value = (packed[bit / 8] >> (8 - bits - bit % 8)) & ((1 << bits) - 1);
                    pixels.extend_from_slice(
                        palette
                            .get(usize::from(value))
                            .ok_or("The VNC server named a colour it did not send.")?,
                    );
                }
            }
            frame.put(x, y, width, height, &pixels);
        }
        128 => {
            let mut pixels = Vec::with_capacity(total * 4);
            while pixels.len() < total * 4 {
                let pixel = cpixel(cursor)?;
                let run = run_length(cursor)?;
                push_run(&mut pixels, pixel, run, total)?;
            }
            frame.put(x, y, width, height, &pixels);
        }
        130..=255 => {
            let palette = palette(cursor, usize::from(mode - 128))?;
            let mut pixels = Vec::with_capacity(total * 4);
            while pixels.len() < total * 4 {
                let code = cursor.byte()?;
                let pixel = *palette
                    .get(usize::from(code & 0x7f))
                    .ok_or("The VNC server named a colour it did not send.")?;
                let run = if code & 0x80 != 0 {
                    run_length(cursor)?
                } else {
                    1
                };
                push_run(&mut pixels, pixel, run, total)?;
            }
            frame.put(x, y, width, height, &pixels);
        }
        _ => {
            return Err(format!(
                "The VNC server used an unknown picture mode, {mode}."
            ))
        }
    }
    Ok(())
}

fn palette(cursor: &mut Cursor<'_>, size: usize) -> Result<Vec<[u8; 4]>, String> {
    (0..size).map(|_| cpixel(cursor)).collect()
}

fn run_length(cursor: &mut Cursor<'_>) -> Result<usize, String> {
    let mut run = 1_usize;
    loop {
        let byte = cursor.byte()?;
        run = run
            .checked_add(usize::from(byte))
            .ok_or("The VNC server sent an endless run.")?;
        if byte != 255 {
            return Ok(run);
        }
    }
}

fn push_run(pixels: &mut Vec<u8>, pixel: [u8; 4], run: usize, total: usize) -> Result<(), String> {
    if pixels.len() / 4 + run > total {
        return Err("The VNC server sent more picture than the rectangle holds.".into());
    }
    for _ in 0..run {
        pixels.extend_from_slice(&pixel);
    }
    Ok(())
}

/// Hextile keeps its last colours from tile to tile, and all of it is read from the socket a piece
/// at a time, so this works out how much a tile needs from what has arrived so far.
#[derive(Default, Clone, Copy)]
pub struct HextileColours {
    pub background: [u8; 4],
    pub foreground: [u8; 4],
}

pub const HEXTILE_RAW: u8 = 1;
pub const HEXTILE_BACKGROUND: u8 = 2;
pub const HEXTILE_FOREGROUND: u8 = 4;
pub const HEXTILE_ANY_SUBRECTS: u8 = 8;
pub const HEXTILE_COLOURED: u8 = 16;

/// Paints one tile's subrectangles from their bytes.
#[allow(clippy::too_many_arguments)]
pub fn paint_hextile_subrects(
    frame: &mut Frame,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    flags: u8,
    colours: &HextileColours,
    bytes: &[u8],
) -> Result<(), String> {
    let mut cursor = Cursor::new(bytes);
    while cursor.remaining() > 0 {
        let pixel = if flags & HEXTILE_COLOURED != 0 {
            let raw = cursor.take(4)?;
            [raw[0], raw[1], raw[2], raw[3]]
        } else {
            colours.foreground
        };
        let place = cursor.byte()?;
        let size = cursor.byte()?;
        let (sub_x, sub_y) = (u16::from(place >> 4), u16::from(place & 15));
        let (sub_width, sub_height) = (u16::from(size >> 4) + 1, u16::from(size & 15) + 1);
        if sub_x + sub_width > width || sub_y + sub_height > height {
            return Err("The VNC server sent a part of a tile outside it.".into());
        }
        frame.fill(x + sub_x, y + sub_y, sub_width, sub_height, pixel);
    }
    Ok(())
}
