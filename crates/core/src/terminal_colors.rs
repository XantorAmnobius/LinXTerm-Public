//! The sixteen colors programs choose from, with a matching default text and background.
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct ColorScheme {
    pub id: &'static str,
    pub name: &'static str,
    pub foreground: &'static str,
    pub background: &'static str,
    pub palette: [&'static str; 16],
}

pub const DEFAULT_SCHEME: &str = "linxterm";

const SOLARIZED: [&str; 16] = [
    "#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198", "#eee8d5",
    "#002b36", "#cb4b16", "#586e75", "#657b83", "#839496", "#6c71c4", "#93a1a1", "#fdf6e3",
];

pub const SCHEMES: [ColorScheme; 6] = [
    ColorScheme {
        id: DEFAULT_SCHEME,
        name: "LinXTerm",
        foreground: "#dedede",
        background: "#202020",
        palette: [
            "#202020", "#d65b5b", "#82be65", "#d4bb68", "#6f9cde", "#b18ad8", "#64bfc4", "#d8d8d8",
            "#727272", "#f58080", "#9cdb7d", "#f4db83", "#91b9ef", "#d5a9f3", "#86dce0", "#ffffff",
        ],
    },
    ColorScheme {
        id: "xterm",
        name: "xterm",
        foreground: "#e5e5e5",
        background: "#000000",
        palette: [
            "#000000", "#cd0000", "#00cd00", "#cdcd00", "#0000ee", "#cd00cd", "#00cdcd", "#e5e5e5",
            "#7f7f7f", "#ff0000", "#00ff00", "#ffff00", "#5c5cff", "#ff00ff", "#00ffff", "#ffffff",
        ],
    },
    ColorScheme {
        id: "tango",
        name: "Tango",
        foreground: "#d3d7cf",
        background: "#2e3436",
        palette: [
            "#2e3436", "#cc0000", "#4e9a06", "#c4a000", "#3465a4", "#75507b", "#06989a", "#d3d7cf",
            "#555753", "#ef2929", "#8ae234", "#fce94f", "#729fcf", "#ad7fa8", "#34e2e2", "#eeeeec",
        ],
    },
    ColorScheme {
        id: "solarized_dark",
        name: "Solarized Dark",
        foreground: "#839496",
        background: "#002b36",
        palette: SOLARIZED,
    },
    ColorScheme {
        id: "solarized_light",
        name: "Solarized Light",
        foreground: "#657b83",
        background: "#fdf6e3",
        palette: SOLARIZED,
    },
    ColorScheme {
        id: "gruvbox_dark",
        name: "Gruvbox Dark",
        foreground: "#ebdbb2",
        background: "#282828",
        palette: [
            "#282828", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a", "#a89984",
            "#928374", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#ebdbb2",
        ],
    },
];

pub fn scheme(id: &str) -> Option<&'static ColorScheme> {
    SCHEMES.iter().find(|scheme| scheme.id == id)
}
