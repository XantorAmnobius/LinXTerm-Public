//! Pictures for agents: which part of a page or desktop a picture shows and where a
//! point in it is, enlarging a part of an earlier picture, and what is drawn on it: the agent's own
//! pointer, a grid with its coordinates, and numbered boxes around what can be clicked. One
//! implementation draws on browser, RDP and VNC pictures, in the window and in the adapter.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The size a picture is kept within unless an agent asks for another: small enough that AI
/// services show it to the model as it is, so that the model's coordinates are the picture's.
pub const DEFAULT_WIDTH: u32 = 1280;
pub const DEFAULT_HEIGHT: u32 = 800;
/// How far a small part is enlarged at most.
const MOST_GROWTH: f64 = 4.0;
/// The smallest part worth enlarging, in the earlier picture's pixels.
const LEAST_ZOOM: u32 = 8;
const MOST_MARKS: usize = 400;
/// How long the agent's pointer stays on the window's own picture after its last action.
const POINTER_SHOWN: Duration = Duration::from_secs(10);

/// A part of a page or desktop, in its own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Region {
    pub fn whole(width: f64, height: f64) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width,
            height,
        }
    }
    /// The picture's size for this part: never larger than asked, and only a part is enlarged.
    pub fn size_within(&self, most: (u32, u32), enlarge: bool) -> (u32, u32) {
        let growth = if enlarge { MOST_GROWTH } else { 1.0 };
        let scale = (f64::from(most.0) / self.width)
            .min(f64::from(most.1) / self.height)
            .min(growth);
        let side = |length: f64, most: u32| ((length * scale).round() as u32).clamp(1, most.max(1));
        (side(self.width, most.0), side(self.height, most.1))
    }
}

/// One picture an agent was given: the part it shows, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub region: Region,
    pub image: (u32, u32),
}

impl Shot {
    /// Where a pixel of the picture is on the page or desktop.
    pub fn locate(&self, x: u32, y: u32) -> Option<(f64, f64)> {
        (x < self.image.0 && y < self.image.1).then(|| {
            (
                self.region.x + f64::from(x) * self.region.width / f64::from(self.image.0),
                self.region.y + f64::from(y) * self.region.height / f64::from(self.image.1),
            )
        })
    }
    /// The part a rectangle of this picture covers, cut off at the picture's edges.
    pub fn part(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Region, String> {
        let (left, top) = self
            .locate(x, y)
            .ok_or("The part to enlarge starts outside the picture.")?;
        let width = width.min(self.image.0 - x);
        let height = height.min(self.image.1 - y);
        if width < LEAST_ZOOM || height < LEAST_ZOOM {
            return Err(format!(
                "Choose a part at least {LEAST_ZOOM} pixels wide and high."
            ));
        }
        Ok(Region {
            x: left,
            y: top,
            width: f64::from(width) * self.region.width / f64::from(self.image.0),
            height: f64::from(height) * self.region.height / f64::from(self.image.1),
        })
    }
    /// A rectangle of the page or desktop, in this picture's pixels.
    pub fn place(&self, x: f64, y: f64, width: f64, height: f64) -> [i64; 4] {
        let across = f64::from(self.image.0) / self.region.width;
        let down = f64::from(self.image.1) / self.region.height;
        [
            ((x - self.region.x) * across).round() as i64,
            ((y - self.region.y) * down).round() as i64,
            (width * across).round() as i64,
            (height * down).round() as i64,
        ]
    }
}

/// The part of an earlier picture an agent asks to have enlarged: x, y, width and height, all or none.
pub fn zoom_asked(a: &Value) -> Result<Option<[u32; 4]>, String> {
    let given = ["x", "y", "width", "height"].map(|key| a.get(key).filter(|v| !v.is_null()));
    if given.iter().all(Option::is_none) {
        return Ok(None);
    }
    let mut part = [0; 4];
    for (kept, value) in part.iter_mut().zip(given) {
        *kept = value
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("To enlarge a part, pass its frame_id, x, y, width and height, in that picture's pixels.")?;
    }
    Ok(Some(part))
}

/// What is drawn over the picture besides the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Grid,
    Marks,
}

impl Overlay {
    pub fn asked(a: &Value) -> Result<Self, String> {
        match a.get("overlay").filter(|v| !v.is_null()) {
            None => Ok(Self::None),
            Some(value) => match value.as_str() {
                Some("none") => Ok(Self::None),
                Some("grid") => Ok(Self::Grid),
                Some("marks") => Ok(Self::Marks),
                _ => Err("overlay must be none, grid or marks.".into()),
            },
        }
    }
}

/// Where an agent last put its pointer, and how often it has clicked, for drawing it.
#[derive(Debug, Clone, Default)]
pub struct Pointer {
    place: Option<(f64, f64, Instant)>,
    serial: u64,
    clicks: u64,
}

impl Pointer {
    pub fn moved(&mut self, x: f64, y: f64, clicked: bool) {
        self.place = Some((x, y, Instant::now()));
        self.serial += 1;
        self.clicks += u64::from(clicked);
    }
    pub fn forget(&mut self) {
        self.place = None;
    }
    pub fn place(&self) -> Option<(f64, f64)> {
        self.place.map(|(x, y, _)| (x, y))
    }
    /// For the window's own picture: only for a while after the agent's last action.
    pub fn shown(&self) -> Option<Value> {
        self.place
            .filter(|(_, _, at)| at.elapsed() < POINTER_SHOWN)
            .map(|(x, y, _)| json!({"x":x,"y":y,"serial":self.serial,"clicks":self.clicks}))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub n: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What to draw, in the page's or desktop's own pixels; `region` is the part the picture shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub region: Region,
    #[serde(default)]
    pub cursor: Option<(f64, f64)>,
    #[serde(default)]
    pub grid: bool,
    #[serde(default)]
    pub marks: Vec<Mark>,
}

/// A picture's pixels: blue, green, red and one unused byte each, as Qt and VNC keep them.
pub struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: usize,
    height: usize,
    stride: usize,
}

type Colour = [u8; 3];
const WHITE: Colour = [255, 255, 255];
const BLACK: Colour = [0, 0, 0];
const GRID: Colour = [200, 60, 200];
/// LinXTerm's own pointer colour, told apart from the arrows systems draw.
const POINTER: Colour = [255, 110, 30];
const MARKS: [Colour; 5] = [
    [40, 40, 200],
    [190, 80, 20],
    [30, 120, 20],
    [150, 30, 140],
    [20, 95, 190],
];

/// 0 to 9, each seven rows of five pixels.
const DIGITS: [[u8; 7]; 10] = [
    [14, 17, 19, 21, 25, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [31, 2, 4, 2, 1, 17, 14],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
];
/// A digit is drawn at twice its size, with a pixel between two of them.
const DIGIT_WIDTH: i64 = 11;
const LABEL_HEIGHT: i64 = 18;

impl<'a> Canvas<'a> {
    pub fn new(
        pixels: &'a mut [u8],
        width: usize,
        height: usize,
        stride: usize,
    ) -> Result<Self, String> {
        if width == 0
            || height == 0
            || stride < width * 4
            || stride
                .checked_mul(height)
                .is_none_or(|all| pixels.len() < all)
        {
            return Err("The picture's size does not match its pixels.".into());
        }
        Ok(Self {
            pixels,
            width,
            height,
            stride,
        })
    }
    /// One pixel, mixed with what is there: 256 covers it.
    fn dot(&mut self, x: i64, y: i64, colour: Colour, strength: u32) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let at = y as usize * self.stride + x as usize * 4;
        for (kept, new) in self.pixels[at..at + 3].iter_mut().zip(colour) {
            *kept = ((u32::from(*kept) * (256 - strength) + u32::from(new) * strength) / 256) as u8;
        }
    }
    fn fill(&mut self, x: i64, y: i64, width: i64, height: i64, colour: Colour, strength: u32) {
        for row in y.max(0)..(y + height).min(self.height as i64) {
            for column in x.max(0)..(x + width).min(self.width as i64) {
                self.dot(column, row, colour, strength);
            }
        }
    }
    fn label_width(number: u32) -> i64 {
        number.to_string().len() as i64 * DIGIT_WIDTH + 5
    }
    /// A number in white on a coloured plate, kept inside the picture.
    fn label(&mut self, x: i64, y: i64, number: u32, colour: Colour) {
        let width = Self::label_width(number);
        let x = x.min(self.width as i64 - width).max(0);
        let y = y.min(self.height as i64 - LABEL_HEIGHT).max(0);
        self.fill(x, y, width, LABEL_HEIGHT, colour, 256);
        for (index, digit) in number.to_string().bytes().enumerate() {
            let left = x + 3 + index as i64 * DIGIT_WIDTH;
            for (row, bits) in DIGITS[usize::from(digit - b'0')].iter().enumerate() {
                for column in 0..5 {
                    if bits & (16 >> column) != 0 {
                        self.fill(left + column * 2, y + 2 + row as i64 * 2, 2, 2, WHITE, 256);
                    }
                }
            }
        }
    }
    fn frame(&mut self, x: i64, y: i64, width: i64, height: i64, colour: Colour) {
        self.fill(x, y, width, 2, colour, 256);
        self.fill(x, y + height - 2, width, 2, colour, 256);
        self.fill(x, y, 2, height, colour, 256);
        self.fill(x + width - 2, y, 2, height, colour, 256);
    }
    /// Lines every 100 pixels with their coordinate at the top and the left, and again further in,
    /// so that a point can be read from the picture without counting lines.
    fn grid(&mut self) {
        let (width, height) = (self.width as i64, self.height as i64);
        for x in (100..width).step_by(100) {
            self.fill(x, 0, 1, height, GRID, 110);
        }
        for y in (100..height).step_by(100) {
            self.fill(0, y, width, 1, GRID, 110);
        }
        for x in (100..width).step_by(100) {
            let left = x - Self::label_width(x as u32) / 2;
            for y in (0..height).step_by(400) {
                self.label(left, y, x as u32, GRID);
            }
        }
        for y in (100..height).step_by(100) {
            for x in (0..width).step_by(500) {
                // Further in, between two upright lines, so that it hides no crossing.
                let left = if x == 0 { 0 } else { x + 30 };
                self.label(left, y - LABEL_HEIGHT / 2, y as u32, GRID);
            }
        }
    }
    /// An arrow whose tip is the place, outlined so that it shows on any colour.
    fn pointer(&mut self, x: f64, y: f64) {
        const ARROW: [(f64, f64); 7] = [
            (0.0, 0.0),
            (0.0, 23.0),
            (5.3, 17.8),
            (9.2, 26.6),
            (13.0, 24.9),
            (9.2, 16.4),
            (16.4, 16.4),
        ];
        for row in -3..31 {
            for column in -3..21 {
                let (px, py) = (f64::from(column), f64::from(row));
                let mut inside = false;
                let mut edge = f64::MAX;
                for i in 0..ARROW.len() {
                    let (a, b) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
                    if (a.1 > py) != (b.1 > py) && px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0
                    {
                        inside = !inside;
                    }
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let along =
                        (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    edge = edge.min((px - a.0 - along * dx).hypot(py - a.1 - along * dy));
                }
                let colour = if inside && edge > 1.0 {
                    POINTER
                } else if inside || edge <= 1.2 {
                    WHITE
                } else if edge <= 2.4 {
                    BLACK
                } else {
                    continue;
                };
                self.dot(
                    x.round() as i64 + i64::from(column),
                    y.round() as i64 + i64::from(row),
                    colour,
                    256,
                );
            }
        }
    }
    pub fn draw(&mut self, notes: &Notes) {
        let shot = Shot {
            region: notes.region,
            image: (self.width as u32, self.height as u32),
        };
        if !(notes.region.width > 0.0 && notes.region.height > 0.0) {
            return;
        }
        if notes.grid {
            self.grid();
        }
        let placed: Vec<_> = notes
            .marks
            .iter()
            .take(MOST_MARKS)
            .map(|m| (m.n, shot.place(m.x, m.y, m.width, m.height)))
            .filter(|(_, [x, y, width, height])| {
                x + width > 0 && y + height > 0 && *x < self.width as i64 && *y < self.height as i64
            })
            .collect();
        // Every box first, so that no box is drawn over a number.
        for (n, [x, y, width, height]) in &placed {
            self.frame(*x, *y, *width, *height, MARKS[*n as usize % MARKS.len()]);
        }
        for (n, [x, y, _, _]) in &placed {
            // Above the box where there is room, so that what is in it stays readable.
            let top = if *y >= LABEL_HEIGHT {
                y - LABEL_HEIGHT
            } else {
                *y
            };
            self.label(*x, top, *n, MARKS[*n as usize % MARKS.len()]);
        }
        if let Some((x, y)) = notes.cursor {
            let [x, y, ..] = shot.place(x, y, 0.0, 0.0);
            self.pointer(x as f64, y as f64);
        }
    }
}

/// A part of a picture at another size. Made smaller, each pixel is the average of those it stands
/// for, so that small text stays readable; made larger, pixels are repeated.
pub fn scaled(
    pixels: &[u8],
    width: usize,
    height: usize,
    region: &Region,
    size: (u32, u32),
) -> Vec<u8> {
    let spans = |start: f64, length: f64, out: u32, most: usize| -> Vec<(usize, usize)> {
        (0..out)
            .map(|i| {
                let from = start + f64::from(i) * length / f64::from(out);
                let to = start + f64::from(i + 1) * length / f64::from(out);
                let first = (from.max(0.0) as usize).min(most - 1);
                (first, (to.ceil() as usize).clamp(first + 1, most))
            })
            .map(|(first, last)| {
                // Enlarged, or the same size: one pixel, the one the place is in.
                if length <= f64::from(out) {
                    (first, first + 1)
                } else {
                    (first, last)
                }
            })
            .collect()
    };
    let columns = spans(region.x, region.width, size.0, width);
    let rows = spans(region.y, region.height, size.1, height);
    let mut out = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
    for (top, bottom) in &rows {
        for (left, right) in &columns {
            let mut sum = [0u32; 3];
            for y in *top..*bottom {
                for x in *left..*right {
                    let at = (y * width + x) * 4;
                    for (total, value) in sum.iter_mut().zip(&pixels[at..at + 3]) {
                        *total += u32::from(*value);
                    }
                }
            }
            let count = ((bottom - top) * (right - left)) as u32;
            out.extend(sum.map(|total| (total / count) as u8));
            out.push(255);
        }
    }
    out
}
