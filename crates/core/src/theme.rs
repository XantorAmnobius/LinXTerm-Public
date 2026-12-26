//! Community themes: data only. A theme is a folder or a zip holding `theme.json` and the pictures it
//! names, nothing else that LinXTerm reads. It is based on LinXTerm's dark or light look and changes
//! what it names: a few colours that every colour of the interface follows, the palette's roles,
//! exact colours, corner rounding, borders and backgrounds. Nothing is fetched from the internet,
//! every picture is a local file inside the theme, and a theme whose text would be hard to read is
//! refused, so that security questions stay readable.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const THEME_FORMAT: &str = "linxterm-theme";
/// The version LinXTerm writes. Version 2 names background modes fit, fill, tile, centre and none;
/// version 1 themes, with cover, contain and center, still load.
pub const THEME_VERSION: u32 = 2;
pub const OLDEST_THEME_VERSION: u32 = 1;
pub const MOST_EXACT_COLOURS: usize = 400;
pub const MOST_PICTURE_BYTES: u64 = 8 * 1024 * 1024;
pub const MOST_THEME_BYTES: u64 = 32 * 1024 * 1024;
pub const MOST_THEMES: usize = 100;
pub const MOST_ICON_BYTES: u64 = 256 * 1024;
pub const MOST_ICONS: usize = 400;
pub const MOST_ZIPPED_FILES: usize = 450;
pub const MOST_FONT_BYTES: u64 = 4 * 1024 * 1024;
/// Contrast ratios a theme must keep: text on its surface, and accents on it.
pub const TEXT_CONTRAST: f64 = 4.5;
pub const ACCENT_CONTRAST: f64 = 3.0;
/// Borders a theme colours itself must still show against its surface.
pub const EDGE_CONTRAST: f64 = 1.5;
/// The palette roles a theme may set, as Theme.qml names them.
pub const PALETTE_ROLES: [&str; 22] = [
    "window",
    "windowText",
    "base",
    "alternateBase",
    "button",
    "buttonText",
    "highlight",
    "highlightedText",
    "rowHighlight",
    "rowPressed",
    "mid",
    "edge",
    "placeholderText",
    "toolTipBase",
    "link",
    "linkVisited",
    "disabledText",
    "muted",
    // The border of a field being typed in, dialog frames, and the outline of the chosen tab. Each
    // follows LinXTerm's own colour for it when the theme leaves it out.
    "fieldFocus",
    "dialogEdge",
    "tabEdge",
    // The fill of progress bars.
    "progress",
];
/// The palette roles that colour a border, which must show against the surface.
const EDGE_ROLES: [(&str, &str); 4] = [
    ("edge", "The borders have"),
    ("fieldFocus", "The border of a field being typed in has"),
    ("dialogEdge", "Dialog frames have"),
    ("tabEdge", "The chosen tab's outline has"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Base {
    #[default]
    Dark,
    Light,
}

/// The few colours that every colour of the interface follows: the greys run from `surface` to
/// `text`, and the blue, gold, red and green accents take these.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colours {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attention: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<String>,
}

/// Corner rounding in pixels for each kind of control, and the width of borders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialog: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<u8>,
    /// A soft shadow under menus and dialogs, this many pixels deep (0 to 24).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<u8>,
}

/// How a picture fills its area. Version 1 themes said cover, contain and center; those words
/// still load, and the new names are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Fit {
    /// The whole picture, with bands where its shape differs from the area's.
    #[serde(rename = "fit", alias = "contain")]
    Fit,
    /// Covering the area, its edges cut off where the shapes differ.
    #[default]
    #[serde(rename = "fill", alias = "cover")]
    Fill,
    /// Repeated across the area at its own size.
    #[serde(rename = "tile")]
    Tile,
    /// At its own size in the middle.
    #[serde(rename = "centre", alias = "center")]
    Centre,
    /// No picture in this area, not even the window's.
    #[serde(rename = "none")]
    Nothing,
}

/// A picture behind part of the window, dimmed towards the surface so that what is in front reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    /// A picture inside the theme, or else a gradient; neither with the fit `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    #[serde(default)]
    pub fit: Fit,
    /// 0 shows the picture as it is; 0.9 nearly hides it behind the surface colour.
    #[serde(default)]
    pub dim: f32,
}

/// Two colours running from one edge to the other, top to bottom or left to right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub horizontal: bool,
}

/// Menus and dialogs that let what is behind them show through, blurred where Qt can blur
/// (Qt 6.5 and later); on Qt 6.4 they are see-through only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Glass {
    /// How solid menus are, from 0.5 (half see-through) to 1 (solid).
    pub menus: f32,
    /// How solid dialogs are, from 0.7 to 1: they hold questions that must read.
    pub dialogs: f32,
    /// Blur radius in pixels behind menus and dialogs, 0 to 32.
    pub blur: u8,
}
impl Default for Glass {
    fn default() -> Self {
        Self {
            menus: 1.0,
            dialogs: 1.0,
            blur: 0,
        }
    }
}

/// A terminal's own colours in the theme, used while the terminal colour scheme is LinXTerm's
/// default: a person's chosen scheme wins.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalColours {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The 16 ANSI colours, black to bright white, or none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Backgrounds {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<Background>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<Background>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<Background>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Background>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Background>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default)]
    pub based_on: Base,
    #[serde(default)]
    pub colours: Colours,
    /// Palette roles set exactly, by Theme.qml's names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub palette: BTreeMap<String, String>,
    /// Any colour LinXTerm draws, by its value in the dark look, set exactly.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exact: BTreeMap<String, String>,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub backgrounds: Backgrounds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass: Option<Glass>,
    /// A TrueType or OpenType font file inside the theme, for the interface's text when no
    /// interface font has been chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalColours>,
}

fn hex(value: &str) -> Option<(f64, f64, f64)> {
    let v = value.strip_prefix('#')?;
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| {
        u8::from_str_radix(&v[i..i + 2], 16)
            .ok()
            .map(|n| f64::from(n) / 255.0)
    };
    Some((part(0)?, part(2)?, part(4)?))
}

/// WCAG relative luminance and contrast ratio.
fn luminance((r, g, b): (f64, f64, f64)) -> f64 {
    let channel = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (x, y) = (luminance(hex(a)?), luminance(hex(b)?));
    let (light, dark) = if x > y { (x, y) } else { (y, x) };
    Some((light + 0.05) / (dark + 0.05))
}

/// The colours a base look starts from, before the theme's own.
pub fn base_colours(base: Base) -> BTreeMap<&'static str, &'static str> {
    let pairs: [(&str, &str, &str); 6] = [
        ("surface", "#202020", "#f0f0f0"),
        ("text", "#dedede", "#1e1e1e"),
        ("accent", "#8fc4e8", "#1f6fb2"),
        ("attention", "#e4b16b", "#8a5a12"),
        ("danger", "#f58080", "#b3261e"),
        ("success", "#8fd18f", "#2e7d32"),
    ];
    pairs
        .iter()
        .map(|(name, dark, light)| (*name, if base == Base::Dark { *dark } else { *light }))
        .collect()
}

fn safe_file(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.-".contains(c))
        && !name.starts_with('.')
}

/// An icon file in the theme's icons folder: a LinXTerm symbol's name, as SVG or PNG.
pub fn icon_name(name: &str) -> Option<&str> {
    let (stem, kind) = name.rsplit_once('.')?;
    ((1..=40).contains(&stem.len())
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && (kind == "svg" || kind == "png"))
        .then_some(stem)
}

/// An icon file a person chose for a theme, checked as an import checks it: its name, size and,
/// for an SVG, that it stands alone.
pub fn check_icon(name: &str, path: &Path) -> Result<(), String> {
    if icon_name(name).is_none() {
        return Err(format!("\"{name}\" is not one of LinXTerm's symbols."));
    }
    icon_ok(name, &read_bounded(path, MOST_ICON_BYTES)?)
}

/// An SVG icon that reaches outside itself is refused: no addresses, scripts or outside files.
fn icon_ok(name: &str, bytes: &[u8]) -> Result<(), String> {
    if name.ends_with(".png") {
        return picture_ok(name, bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| format!("\"icons/{name}\" is not text."))?;
    // The SVG and XLink namespaces are names written as addresses, never fetched.
    let lower = text
        .to_ascii_lowercase()
        .replace("http://www.w3.org/2000/svg", "")
        .replace("http://www.w3.org/1999/xlink", "");
    if !lower
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
        || !lower.contains("<svg")
    {
        return Err(format!("\"icons/{name}\" is not an SVG picture."));
    }
    for banned in [
        "http:",
        "https:",
        "file:",
        "javascript:",
        "data:",
        "<script",
        "<foreignobject",
        "xlink:href=\"/",
        "<!entity",
    ] {
        if lower.contains(banned) {
            return Err(format!("\"icons/{name}\" refers to something outside itself ({banned}); a theme's icons must stand alone."));
        }
    }
    Ok(())
}

fn font_ok(name: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"OTTO") || bytes.starts_with(b"true")
    {
        Ok(())
    } else {
        Err(format!("\"{name}\" is not a TrueType or OpenType font."))
    }
}

fn safe_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.-".contains(c))
        && !name.starts_with('.')
        && (lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg"))
}

impl Theme {
    /// The colours in effect: the theme's own, and the base look's for those it leaves out.
    pub fn effective(&self) -> BTreeMap<&'static str, String> {
        let mine = [
            ("surface", &self.colours.surface),
            ("text", &self.colours.text),
            ("accent", &self.colours.accent),
            ("attention", &self.colours.attention),
            ("danger", &self.colours.danger),
            ("success", &self.colours.success),
        ];
        let base = base_colours(self.based_on);
        mine.iter()
            .map(|(name, value)| (*name, value.as_deref().unwrap_or(base[name]).to_lowercase()))
            .collect()
    }
    /// The pictures the theme names.
    pub fn pictures(&self) -> Vec<&str> {
        let b = &self.backgrounds;
        [&b.window, &b.home, &b.sidebar, &b.tabs, &b.terminal]
            .into_iter()
            .flatten()
            .filter_map(|p| p.image.as_deref())
            .collect()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.format != THEME_FORMAT {
            return Err(
                "This is not a LinXTerm theme: its format must be \"linxterm-theme\".".into(),
            );
        }
        if !(OLDEST_THEME_VERSION..=THEME_VERSION).contains(&self.version) {
            return Err(format!("This theme is for version {} of LinXTerm's themes; this LinXTerm reads version {THEME_VERSION}.", self.version));
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Name the theme in at most 60 characters.".into());
        }
        if self.author.chars().count() > 80 || self.author.chars().any(char::is_control) {
            return Err("Give the author in at most 80 characters.".into());
        }
        let colour = |what: &str, value: &str| -> Result<(), String> {
            hex(value)
                .map(|_| ())
                .ok_or_else(|| format!("{what} must be a colour written #rrggbb, not \"{value}\"."))
        };
        let c = &self.colours;
        for (what, value) in [
            ("surface", &c.surface),
            ("text", &c.text),
            ("accent", &c.accent),
            ("attention", &c.attention),
            ("danger", &c.danger),
            ("success", &c.success),
        ] {
            if let Some(value) = value {
                colour(what, value)?;
            }
        }
        for (role, value) in &self.palette {
            if !PALETTE_ROLES.contains(&role.as_str()) {
                return Err(format!("\"{role}\" is not a palette role a theme can set."));
            }
            colour(role, value)?;
        }
        if self.exact.len() > MOST_EXACT_COLOURS {
            return Err(format!("Set at most {MOST_EXACT_COLOURS} exact colours."));
        }
        for (from, to) in &self.exact {
            colour("An exact colour's key", from)?;
            colour(from, to)?;
        }
        let s = &self.shape;
        for value in [s.button, s.field, s.menu, s.dialog, s.tab, s.tooltip]
            .into_iter()
            .flatten()
        {
            if value > 24 {
                return Err("Round corners by at most 24 pixels.".into());
            }
        }
        if s.border.is_some_and(|b| b > 4) {
            return Err("Borders are at most 4 pixels wide.".into());
        }
        if s.shadow.is_some_and(|b| b > 24) {
            return Err("Shadows are at most 24 pixels deep.".into());
        }
        if let Some(glass) = &self.glass {
            if !(0.5..=1.0).contains(&glass.menus)
                || !(0.7..=1.0).contains(&glass.dialogs)
                || glass.blur > 32
            {
                return Err("Glass: menus 0.5 to 1 solid, dialogs 0.7 to 1, and a blur of at most 32 pixels.".into());
            }
        }
        if let Some(font) = &self.font {
            let lower = font.to_ascii_lowercase();
            if !safe_file(font) || !(lower.ends_with(".ttf") || lower.ends_with(".otf")) {
                return Err(format!(
                    "\"{font}\" must be a .ttf or .otf file in the theme's own folder."
                ));
            }
        }
        if let Some(t) = &self.terminal {
            for value in [&t.foreground, &t.background, &t.cursor]
                .into_iter()
                .flatten()
            {
                colour("A terminal colour", value)?;
            }
            if !t.palette.is_empty() && t.palette.len() != 16 {
                return Err("A terminal palette has all 16 colours, or none.".into());
            }
            for value in &t.palette {
                colour("A terminal palette colour", value)?;
            }
            if let (Some(foreground), Some(background)) = (&t.foreground, &t.background) {
                let ratio = contrast(foreground, background).unwrap_or(0.0);
                if ratio < TEXT_CONTRAST {
                    return Err(format!("The terminal's text has a contrast of {ratio:.1}:1 on its background; it needs at least {TEXT_CONTRAST}:1."));
                }
            }
        }
        let b = &self.backgrounds;
        for picture in [&b.window, &b.home, &b.sidebar, &b.tabs, &b.terminal]
            .into_iter()
            .flatten()
        {
            match (&picture.image, &picture.gradient) {
                (None, None) if picture.fit == Fit::Nothing => {}
                _ if picture.fit == Fit::Nothing => return Err(
                    "A background set to None shows nothing: leave its picture and gradient out."
                        .into(),
                ),
                (Some(image), None) => {
                    if !safe_name(image) {
                        return Err(format!("\"{image}\" must be a PNG or JPEG file in the theme's own folder, named with letters, digits, spaces, dots, dashes and underscores."));
                    }
                }
                (None, Some(gradient)) => {
                    colour("A gradient's from", &gradient.from)?;
                    colour("A gradient's to", &gradient.to)?;
                }
                _ => {
                    return Err(
                        "A background is a picture or a gradient, one of the two, or None.".into(),
                    )
                }
            }
            if !(0.0..=0.9).contains(&picture.dim) || !picture.dim.is_finite() {
                return Err("Dim a background by 0 to 0.9.".into());
            }
        }
        // Text must stay readable on the theme's surface, and accents must stand out from it, so
        // that host-key, password and approval questions read in every theme.
        let e = self.effective();
        let text = contrast(&e["text"], &e["surface"]).unwrap_or(0.0);
        if text < TEXT_CONTRAST {
            return Err(format!("The text colour on the surface has a contrast of {text:.1}:1; a theme needs at least {TEXT_CONTRAST}:1 so that everything stays readable."));
        }
        for name in ["accent", "attention", "danger", "success"] {
            let ratio = contrast(&e[name], &e["surface"]).unwrap_or(0.0);
            if ratio < ACCENT_CONTRAST {
                return Err(format!("The {name} colour on the surface has a contrast of {ratio:.1}:1; it needs at least {ACCENT_CONTRAST}:1."));
            }
        }
        for (role, what) in EDGE_ROLES {
            if let Some(edge) = self.palette.get(role) {
                let ratio = contrast(edge, &e["surface"]).unwrap_or(0.0);
                if ratio < EDGE_CONTRAST {
                    return Err(format!("{what} a contrast of {ratio:.1}:1 on the surface; a border needs at least {EDGE_CONTRAST}:1 to be seen."));
                }
            }
        }
        if let (Some(window), Some(text)) =
            (self.palette.get("window"), self.palette.get("windowText"))
        {
            let ratio = contrast(text, window).unwrap_or(0.0);
            if ratio < TEXT_CONTRAST {
                return Err(format!("The palette's window text has a contrast of {ratio:.1}:1 on its window; it needs at least {TEXT_CONTRAST}:1."));
            }
        }
        Ok(())
    }
}

/// The themes LinXTerm comes with: colours and shapes only, all its own.
pub fn built_in() -> Vec<(String, Theme)> {
    let theme = |name: &str, base: Base, colours: [&str; 6], shape: Shape| Theme {
        format: THEME_FORMAT.into(),
        version: THEME_VERSION,
        name: name.into(),
        author: "LinXTerm Project".into(),
        based_on: base,
        colours: Colours {
            surface: Some(colours[0].into()),
            text: Some(colours[1].into()),
            accent: Some(colours[2].into()),
            attention: Some(colours[3].into()),
            danger: Some(colours[4].into()),
            success: Some(colours[5].into()),
        },
        palette: BTreeMap::new(),
        exact: BTreeMap::new(),
        shape,
        backgrounds: Backgrounds::default(),
        glass: None,
        font: None,
        terminal: None,
    };
    let gradient = |from: &str, to: &str, horizontal: bool, dim: f32| Background {
        image: None,
        gradient: Some(Gradient {
            from: from.into(),
            to: to.into(),
            horizontal,
        }),
        fit: Fit::Fill,
        dim,
    };
    let terminal = |foreground: &str, background: &str, cursor: &str| TerminalColours {
        foreground: Some(foreground.into()),
        background: Some(background.into()),
        cursor: Some(cursor.into()),
        palette: Vec::new(),
    };
    let soft = |r: u8| Shape {
        button: Some(r),
        field: Some(r),
        menu: Some(r),
        dialog: Some(r + 2),
        tab: Some(r),
        tooltip: Some(r),
        border: None,
        shadow: Some(6),
    };
    vec![
        (
            "builtin-harbour".into(),
            theme(
                "Harbour",
                Base::Dark,
                [
                    "#16202a", "#d8e4ee", "#6fc3df", "#e8b86a", "#f08a7a", "#86d39b",
                ],
                soft(6),
            ),
        ),
        (
            "builtin-paper".into(),
            theme(
                "Paper",
                Base::Light,
                [
                    "#f6f1e7", "#2b2620", "#2f6f9f", "#8a5a12", "#b3261e", "#2e7d32",
                ],
                soft(4),
            ),
        ),
        (
            "builtin-blossom".into(),
            theme(
                "Blossom",
                Base::Light,
                [
                    "#fdeef4", "#3a1f2b", "#b8327a", "#8a4b00", "#b3261e", "#2e6b3a",
                ],
                soft(10),
            ),
        ),
        (
            "builtin-graphite".into(),
            theme(
                "Graphite",
                Base::Dark,
                [
                    "#121212", "#e8e8e8", "#9ab4c8", "#d9b56a", "#ef8a80", "#8fcf95",
                ],
                soft(0),
            ),
        ),
        // Five more, with gradients for pictures, so that they carry no artwork files.
        (
            "builtin-aurora".into(),
            Theme {
                backgrounds: Backgrounds {
                    window: Some(gradient("#0f1d2b", "#1e1631", false, 0.2)),
                    ..Backgrounds::default()
                },
                glass: Some(Glass {
                    menus: 0.88,
                    dialogs: 0.94,
                    blur: 16,
                }),
                ..theme(
                    "Aurora",
                    Base::Dark,
                    [
                        "#141a26", "#e2e8f2", "#7fd4c1", "#e6c06e", "#f2898a", "#8fdc9a",
                    ],
                    soft(8),
                )
            },
        ),
        (
            "builtin-dune".into(),
            Theme {
                backgrounds: Backgrounds {
                    window: Some(gradient("#f7eedd", "#ead7b8", true, 0.3)),
                    ..Backgrounds::default()
                },
                terminal: Some(terminal("#33281b", "#fbf4e6", "#8c4f12")),
                ..theme(
                    "Dune",
                    Base::Light,
                    [
                        "#f4ead8", "#33281b", "#8c4f12", "#7a5a00", "#a8321f", "#3c6e2a",
                    ],
                    soft(6),
                )
            },
        ),
        (
            "builtin-moss".into(),
            Theme {
                backgrounds: Backgrounds {
                    sidebar: Some(gradient("#17261d", "#101a14", false, 0.0)),
                    ..Backgrounds::default()
                },
                terminal: Some(terminal("#d6e6d6", "#0f1913", "#8fcf8a")),
                ..theme(
                    "Moss",
                    Base::Dark,
                    [
                        "#142019", "#dfe9df", "#8fcf8a", "#e0bf6a", "#ef8f86", "#a6e09b",
                    ],
                    soft(4),
                )
            },
        ),
        (
            "builtin-glacier".into(),
            Theme {
                backgrounds: Backgrounds {
                    window: Some(gradient("#f3f8fc", "#dbe8f3", false, 0.2)),
                    ..Backgrounds::default()
                },
                glass: Some(Glass {
                    menus: 0.85,
                    dialogs: 0.92,
                    blur: 20,
                }),
                ..theme(
                    "Glacier",
                    Base::Light,
                    [
                        "#eef4f9", "#1d2b38", "#1f6aa5", "#855b00", "#b0302a", "#2a6e3c",
                    ],
                    soft(12),
                )
            },
        ),
        (
            // Strong contrast: white text and borders on black, yellow for what is chosen.
            "builtin-beacon".into(),
            Theme {
                palette: BTreeMap::from([("edge".to_string(), "#ffffff".to_string())]),
                terminal: Some(terminal("#ffffff", "#000000", "#ffd400")),
                ..theme(
                    "Beacon",
                    Base::Dark,
                    [
                        "#000000", "#ffffff", "#ffd400", "#ffb000", "#ff6b6b", "#5ee87a",
                    ],
                    Shape {
                        border: Some(2),
                        shadow: Some(0),
                        ..soft(2)
                    },
                )
            },
        ),
    ]
}

/// A theme's id: the built-in ones start with "builtin-"; an imported one is its name in lower case
/// letters, digits and dashes.
pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}
pub fn id_for(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_matches('-').chars().take(40).collect::<String>();
    let id = if id.is_empty() {
        "theme".to_string()
    } else {
        id
    };
    if id.starts_with("builtin") {
        format!("my-{id}")
    } else {
        id
    }
}

fn parse(text: &[u8]) -> Result<Theme, String> {
    if text.len() > 512 * 1024 {
        return Err("theme.json is larger than 512 KiB.".into());
    }
    let theme: Theme =
        serde_json::from_slice(text).map_err(|e| format!("theme.json cannot be read: {e}"))?;
    theme.validate()?;
    Ok(theme)
}

fn picture_ok(name: &str, bytes: &[u8]) -> Result<(), String> {
    let png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let jpeg = bytes.starts_with(&[0xff, 0xd8, 0xff]);
    let lower = name.to_ascii_lowercase();
    if (lower.ends_with(".png") && png)
        || ((lower.ends_with(".jpg") || lower.ends_with(".jpeg")) && jpeg)
    {
        Ok(())
    } else {
        Err(format!("\"{name}\" is not the picture its name says."))
    }
}

/// The files of a theme to install: theme.json and the pictures it names, read from a folder or a
/// zip, within the limits. Anything else in it is left behind.
/// A theme file's name and bytes.
type ThemeFile = (String, Vec<u8>);

fn gather(source: &Path) -> Result<(Theme, Vec<ThemeFile>), String> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if source.is_dir() {
        let json = source.join("theme.json");
        let text = read_bounded(&json, 512 * 1024)?;
        let theme = parse(&text)?;
        for picture in theme.pictures() {
            let path = source.join(picture);
            let meta = std::fs::symlink_metadata(&path).map_err(|_| {
                format!("The theme names \"{picture}\", which is not in its folder.")
            })?;
            if !meta.is_file() {
                return Err(format!(
                    "\"{picture}\" must be a file, not a link or folder."
                ));
            }
            files.insert(
                picture.to_string(),
                read_bounded(&path, MOST_PICTURE_BYTES)?,
            );
        }
        if let Some(font) = &theme.font {
            files.insert(
                font.clone(),
                read_bounded(&source.join(font), MOST_FONT_BYTES)?,
            );
        }
        if let Ok(entries) = std::fs::read_dir(source.join("icons")) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if icon_name(&name).is_none() || !entry.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                files.insert(
                    format!("icons/{name}"),
                    read_bounded(&entry.path(), MOST_ICON_BYTES)?,
                );
            }
        }
        files.insert("theme.json".into(), text);
    } else {
        let entries = zip::read(source)?;
        let json = entries
            .iter()
            .find(|(n, _)| n == "theme.json")
            .map(|(_, b)| b.clone())
            .ok_or("The zip has no theme.json at its top.")?;
        let theme = parse(&json)?;
        for picture in theme.pictures() {
            let bytes = entries
                .iter()
                .find(|(n, _)| n == picture)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| {
                    format!("The theme names \"{picture}\", which is not in the zip.")
                })?;
            files.insert(picture.to_string(), bytes);
        }
        if let Some(font) = &theme.font {
            let bytes = entries
                .iter()
                .find(|(n, _)| n == font)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| {
                    format!("The theme names the font \"{font}\", which is not in the zip.")
                })?;
            files.insert(font.clone(), bytes);
        }
        for (name, bytes) in &entries {
            if name.strip_prefix("icons/").and_then(icon_name).is_some() {
                files.insert(name.clone(), bytes.clone());
            }
        }
        files.insert("theme.json".into(), json);
    }
    let theme = parse(&files["theme.json"])?;
    let mut total = 0u64;
    let mut icons = 0;
    for (name, bytes) in &files {
        total += bytes.len() as u64;
        if let Some(icon) = name.strip_prefix("icons/") {
            icons += 1;
            if bytes.len() as u64 > MOST_ICON_BYTES {
                return Err(format!("\"{name}\" is larger than 256 KiB."));
            }
            icon_ok(icon, bytes)?;
        } else if Some(name) == theme.font.as_ref() {
            font_ok(name, bytes)?;
        } else if name != "theme.json" {
            picture_ok(name, bytes)?;
        }
    }
    if icons > MOST_ICONS {
        return Err(format!("A theme has at most {MOST_ICONS} icons."));
    }
    if total > MOST_THEME_BYTES {
        return Err("The theme is larger than 32 MiB.".into());
    }
    Ok((theme, files.into_iter().collect()))
}

fn read_bounded(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    if bytes.len() as u64 > most {
        return Err(format!(
            "{} is larger than {} MiB.",
            path.display(),
            most / 1024 / 1024
        ));
    }
    Ok(bytes)
}

/// Installs a theme from a folder or zip into `themes`, as `<id>/`, replacing an earlier copy of the
/// same theme. Returns its id.
/// Reads a theme folder or zip as an import would, without installing it: the theme and how many
/// files of it LinXTerm would keep, or why it is refused.
pub fn check(source: &Path) -> Result<(Theme, usize), String> {
    let (theme, files) = gather(source)?;
    Ok((theme, files.len()))
}

/// Installs a theme the builder made: its theme.json and the files it names, each copied from the
/// file the person chose (picture and font names to their source paths). An imported theme's icons
/// can be kept by naming its folder in `icons_from`. A theme being edited is named in `replaces`: saved
/// under a new name it takes that name's id and the old copy goes, unless another theme has the name.
pub fn build(
    theme: &Theme,
    sources: &BTreeMap<String, PathBuf>,
    icons_from: Option<&Path>,
    themes: &Path,
    replaces: Option<&str>,
) -> Result<String, String> {
    theme.validate()?;
    let mut theme = theme.clone();
    theme.version = THEME_VERSION;
    let theme = &theme;
    let replaces = replaces.filter(|old| valid_id(old) && !old.starts_with("builtin-"));
    if let Some(old) = replaces {
        let id = id_for(&theme.name);
        if id != old && themes.join(&id).exists() {
            return Err("Another theme already has that name. Choose a different name.".into());
        }
    }
    // Beside the themes, not in a temporary folder that others on this computer write to as well.
    let staging = themes.join(format!(".building-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("Cannot make the theme: {e}"))?;
    let result = (|| {
        let mut named: Vec<&str> = theme.pictures();
        if let Some(font) = &theme.font {
            named.push(font);
        }
        for name in named {
            let source = sources
                .get(name)
                .ok_or_else(|| format!("Choose the file for \"{name}\"."))?;
            std::fs::copy(source, staging.join(name))
                .map_err(|e| format!("Cannot copy {}: {e}", source.display()))?;
        }
        // Icons chosen in the builder, by "icons/<symbol>.svg" or ".png".
        for (name, source) in sources {
            if let Some(icon) = name.strip_prefix("icons/") {
                check_icon(icon, source)?;
                std::fs::create_dir_all(staging.join("icons")).map_err(|e| e.to_string())?;
                std::fs::copy(source, staging.join("icons").join(icon))
                    .map_err(|e| format!("Cannot copy {}: {e}", source.display()))?;
            }
        }
        if let Some(folder) = icons_from {
            if let Ok(entries) = std::fs::read_dir(folder.join("icons")) {
                std::fs::create_dir_all(staging.join("icons")).map_err(|e| e.to_string())?;
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if icon_name(&name).is_some() {
                        std::fs::copy(entry.path(), staging.join("icons").join(&name))
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        let text = serde_json::to_vec_pretty(theme).map_err(|e| e.to_string())?;
        std::fs::write(staging.join("theme.json"), text)
            .map_err(|e| format!("Cannot write theme.json: {e}"))?;
        install(&staging, themes)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    if let (Ok(id), Some(old)) = (&result, replaces) {
        if id != old {
            let _ = remove(themes, old);
        }
    }
    result
}

/// Saves an installed theme as a zip to share: theme.json, its pictures, font and icons, stored.
pub fn export_zip(themes: &Path, id: &str, target: &Path) -> Result<(), String> {
    if !valid_id(id) || id.starts_with("builtin-") {
        if let Some((_, theme)) = built_in().into_iter().find(|(i, _)| i == id) {
            let text = serde_json::to_vec_pretty(&theme).map_err(|e| e.to_string())?;
            return std::fs::write(target, zip::write(&[("theme.json".into(), text)]))
                .map_err(|e| format!("Cannot write {}: {e}", target.display()));
        }
        return Err("There is no such theme.".into());
    }
    let (_, files) = gather(&themes.join(id))?;
    std::fs::write(target, zip::write(&files))
        .map_err(|e| format!("Cannot write {}: {e}", target.display()))
}

pub fn install(source: &Path, themes: &Path) -> Result<String, String> {
    let (theme, files) = gather(source)?;
    let id = id_for(&theme.name);
    if !valid_id(&id) {
        return Err("The theme's name gives no usable id.".into());
    }
    std::fs::create_dir_all(themes).map_err(|e| format!("Cannot make the themes folder: {e}"))?;
    let installed = list(themes).len();
    let target = themes.join(&id);
    if !target.exists() && installed >= MOST_THEMES {
        return Err(format!(
            "Keep at most {MOST_THEMES} themes: remove one first."
        ));
    }
    let staging = themes.join(format!(".{id}.part"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir(&staging).map_err(|e| format!("Cannot stage the theme: {e}"))?;
    for (name, bytes) in &files {
        let path = staging.join(name);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("Cannot write {name}: {e}"))?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("Cannot write {name}: {e}"))?;
    }
    if target.exists() {
        // The earlier copy is moved aside whole, which leaves it untouched when that cannot be done.
        let old = themes.join(format!(".{id}.old"));
        let _ = std::fs::remove_dir_all(&old);
        if std::fs::rename(&target, &old).is_ok() {
            if let Err(e) = std::fs::rename(&staging, &target) {
                let _ = std::fs::rename(&old, &target);
                let _ = std::fs::remove_dir_all(&staging);
                return Err(format!("Cannot install the theme: {e}"));
            }
            let _ = std::fs::remove_dir_all(&old);
        } else {
            // Something of it is open, as its font is on Windows while LinXTerm draws the theme:
            // it is changed where it is, file by file.
            let _ = std::fs::remove_dir_all(&staging);
            update_in_place(&target, &files)?;
        }
    } else {
        std::fs::rename(&staging, &target).map_err(|e| format!("Cannot install the theme: {e}"))?;
    }
    Ok(id)
}

/// Makes an installed theme's folder hold exactly these files: a file that is already the same is
/// left alone, so one that is open and unchanged is no obstacle; theme.json goes last, and files
/// the theme no longer has are removed.
fn update_in_place(target: &Path, files: &[ThemeFile]) -> Result<(), String> {
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let path = target.join(name);
        if std::fs::read(&path).is_ok_and(|now| now == bytes) {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("Cannot write {name}: {e}"))?;
        }
        let part = target.join(format!("{}.part", name.replace('/', "-")));
        std::fs::write(&part, bytes).map_err(|e| format!("Cannot write {name}: {e}"))?;
        std::fs::rename(&part, &path).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            format!("Cannot replace \"{name}\", which is in use ({e}). Save the theme under another name, or choose another theme first.")
        })
    };
    for (name, bytes) in files.iter().filter(|(name, _)| name != "theme.json") {
        write(name, bytes)?;
    }
    for (name, bytes) in files.iter().filter(|(name, _)| name == "theme.json") {
        write(name, bytes)?;
    }
    let kept = |name: &str| files.iter().any(|(n, _)| n == name);
    for folder in ["", "icons"] {
        let Ok(entries) = std::fs::read_dir(target.join(folder)) else {
            continue;
        };
        for entry in entries.flatten().filter(|e| e.path().is_file()) {
            let name = entry.file_name().to_string_lossy().to_string();
            let name = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            if !kept(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(())
}

/// The installed themes that are still valid, by id.
pub fn list(themes: &Path) -> Vec<(String, Theme)> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(themes) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !valid_id(&name) || !entry.path().is_dir() {
            continue;
        }
        if !entry.path().join("theme.json").exists() {
            // What a removed theme left behind while a file of it was open.
            let _ = std::fs::remove_dir_all(entry.path());
            continue;
        }
        if let Ok(theme) =
            read_bounded(&entry.path().join("theme.json"), 512 * 1024).and_then(|t| parse(&t))
        {
            found.push((name, theme));
        }
    }
    found.sort_by_key(|a| a.1.name.to_lowercase());
    found
}

/// A theme by id, built in or installed, with the folder its pictures are in.
pub fn find(themes: &Path, id: &str) -> Option<(Theme, Option<PathBuf>)> {
    if let Some((_, theme)) = built_in().into_iter().find(|(i, _)| i == id) {
        return Some((theme, None));
    }
    if !valid_id(id) {
        return None;
    }
    let folder = themes.join(id);
    let theme = read_bounded(&folder.join("theme.json"), 512 * 1024)
        .and_then(|t| parse(&t))
        .ok()?;
    // A picture that is missing or not what it says leaves the theme without it, not unusable.
    Some((theme, Some(folder)))
}

/// Removes an installed theme. Built-in themes stay.
pub fn remove(themes: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) || id.starts_with("builtin-") {
        return Err("Only an imported theme can be removed.".into());
    }
    let folder = themes.join(id);
    if !folder.join("theme.json").is_file() {
        return Err("There is no such theme.".into());
    }
    match std::fs::remove_dir_all(&folder) {
        Ok(()) => Ok(()),
        // A file of it is open, as its font is on Windows while LinXTerm has drawn the theme: without
        // its theme.json it is a theme no longer, and what is left goes when the themes are next listed.
        Err(_) if !folder.join("theme.json").exists() => Ok(()),
        Err(e) => std::fs::remove_file(folder.join("theme.json"))
            .map_err(|_| format!("Cannot remove the theme: {e}")),
    }
}

/// A small zip reader for theme files: stored and deflated entries at the top level only, within
/// the limits, with each entry's checksum checked.
mod zip {
    /// A zip of the files given, each stored, with their checksums: what `read` reads back.
    pub fn write(files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let crc = crc32fast::hash(data);
            let offset = out.len() as u32;
            let header = |signature: [u8; 4], central_entry: bool| {
                let mut h = signature.to_vec();
                if central_entry {
                    h.extend_from_slice(&20u16.to_le_bytes());
                }
                h.extend_from_slice(&20u16.to_le_bytes());
                // Bit 11: the name is UTF-8.
                h.extend_from_slice(&0x0800u16.to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                h.extend_from_slice(&[0, 0, 0x21, 0]);
                h.extend_from_slice(&crc.to_le_bytes());
                h.extend_from_slice(&(data.len() as u32).to_le_bytes());
                h.extend_from_slice(&(data.len() as u32).to_le_bytes());
                h.extend_from_slice(&(name.len() as u16).to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                if central_entry {
                    h.extend_from_slice(&[0; 6]);
                    h.extend_from_slice(&0u32.to_le_bytes());
                    h.extend_from_slice(&offset.to_le_bytes());
                }
                h.extend_from_slice(name.as_bytes());
                h
            };
            out.extend(header([0x50, 0x4b, 0x03, 0x04], false));
            out.extend(data);
            central.extend(header([0x50, 0x4b, 0x01, 0x02], true));
        }
        let at = out.len() as u32;
        out.extend(&central);
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    use super::{MOST_PICTURE_BYTES, MOST_THEME_BYTES, MOST_ZIPPED_FILES};
    use std::io::Read;

    fn u16_at(b: &[u8], at: usize) -> Option<u64> {
        Some(u64::from(u16::from_le_bytes(
            b.get(at..at + 2)?.try_into().ok()?,
        )))
    }
    fn u32_at(b: &[u8], at: usize) -> Option<u64> {
        Some(u64::from(u32::from_le_bytes(
            b.get(at..at + 4)?.try_into().ok()?,
        )))
    }

    pub fn read(path: &std::path::Path) -> Result<Vec<(String, Vec<u8>)>, String> {
        let bytes = super::read_bounded(path, MOST_THEME_BYTES)?;
        let damaged = || "The zip is damaged or not a zip.".to_string();
        // The end of the central directory, within the last 64 KiB and 22 bytes.
        let start = bytes.len().saturating_sub(22 + 65_535);
        let end = (start..bytes.len().saturating_sub(21))
            .rev()
            .find(|&i| bytes[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
            .ok_or_else(damaged)?;
        let count = u16_at(&bytes, end + 10).ok_or_else(damaged)?;
        let mut at = u32_at(&bytes, end + 16).ok_or_else(damaged)? as usize;
        if count as usize > MOST_ZIPPED_FILES {
            return Err(format!(
                "The zip holds more than {MOST_ZIPPED_FILES} files."
            ));
        }
        let mut out = Vec::new();
        let mut total = 0u64;
        for _ in 0..count {
            if !bytes
                .get(at..)
                .is_some_and(|b| b.starts_with(&[0x50, 0x4b, 0x01, 0x02]))
            {
                return Err(damaged());
            }
            let method = u16_at(&bytes, at + 10).ok_or_else(damaged)?;
            let crc = u32_at(&bytes, at + 16).ok_or_else(damaged)? as u32;
            let packed = u32_at(&bytes, at + 20).ok_or_else(damaged)?;
            let size = u32_at(&bytes, at + 24).ok_or_else(damaged)?;
            let name_len = u16_at(&bytes, at + 28).ok_or_else(damaged)? as usize;
            let extra = u16_at(&bytes, at + 30).ok_or_else(damaged)? as usize;
            let comment = u16_at(&bytes, at + 32).ok_or_else(damaged)? as usize;
            let local = u32_at(&bytes, at + 42).ok_or_else(damaged)? as usize;
            let name = bytes.get(at + 46..at + 46 + name_len).ok_or_else(damaged)?;
            let name = String::from_utf8_lossy(name).to_string();
            at += 46 + name_len + extra + comment;
            // Folders and anything below the top are not read: a theme's files sit at its top.
            let in_icons = name
                .strip_prefix("icons/")
                .is_some_and(|rest| super::icon_name(rest).is_some());
            if name.ends_with('/')
                || (name.contains('/') && !in_icons)
                || name.contains('\\')
                || name.contains("..")
            {
                continue;
            }
            if size > MOST_PICTURE_BYTES || packed > MOST_THEME_BYTES {
                return Err(format!("\"{name}\" in the zip is too large."));
            }
            total += size;
            if total > MOST_THEME_BYTES {
                return Err("The zip unpacks to more than 32 MiB.".into());
            }
            if !bytes
                .get(local..)
                .is_some_and(|b| b.starts_with(&[0x50, 0x4b, 0x03, 0x04]))
            {
                return Err(damaged());
            }
            let skip = 30
                + u16_at(&bytes, local + 26).ok_or_else(damaged)? as usize
                + u16_at(&bytes, local + 28).ok_or_else(damaged)? as usize;
            let data = bytes
                .get(local + skip..local + skip + packed as usize)
                .ok_or_else(damaged)?;
            let content = match method {
                0 => data.to_vec(),
                8 => {
                    let mut out = Vec::new();
                    flate2::read::DeflateDecoder::new(data)
                        .take(size + 1)
                        .read_to_end(&mut out)
                        .map_err(|_| damaged())?;
                    out
                }
                _ => {
                    return Err(format!(
                        "\"{name}\" is packed in a way LinXTerm does not read; use a plain zip."
                    ))
                }
            };
            if content.len() as u64 != size || crc32fast::hash(&content) != crc {
                return Err(format!("\"{name}\" in the zip is damaged."));
            }
            out.push((name, content));
        }
        Ok(out)
    }
}
