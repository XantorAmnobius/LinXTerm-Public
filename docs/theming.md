# Making a LinXTerm theme

A theme changes how LinXTerm looks: its colours, how round its controls are, its borders and pictures behind parts of the
window. It is a folder, or a zip of that folder's files, holding a `theme.json` and the pictures it names. Choose and import
themes under **Settings → Configuration… → Display → Theme**.

A theme is data only. LinXTerm reads `theme.json` and the pictures (PNG or JPEG), icons and font it names, and nothing else in
the folder. Nothing is fetched from the internet: each is a file inside the theme.

## theme.json

```json
{
  "format": "linxterm-theme",
  "version": 2,
  "name": "Sea",
  "author": "Your name",
  "based_on": "dark",
  "colours": {
    "surface": "#123a4a",
    "text": "#f2fbff",
    "accent": "#7fd8ff",
    "attention": "#ffcf70",
    "danger": "#ff8f8f",
    "success": "#8fe39f"
  },
  "palette": { "highlight": "#2a6f8f" },
  "exact": { "#e4b16b": "#ffd27a" },
  "shape": { "button": 8, "field": 6, "menu": 8, "dialog": 12, "tab": 6, "tooltip": 4, "border": 1, "shadow": 8 },
  "backgrounds": {
    "window": { "image": "waves.png", "fit": "fill", "dim": 0.5 },
    "sidebar": { "fit": "none" },
    "tabs": { "gradient": { "from": "#0a2a3a", "to": "#1d5a72", "horizontal": true } },
    "terminal": { "image": "night.jpg", "fit": "fill", "dim": 0.8 }
  },
  "glass": { "menus": 0.8, "dialogs": 0.92, "blur": 12 },
  "font": "Rounded.ttf",
  "terminal": { "foreground": "#e0f0ff", "background": "#08141c", "cursor": "#ffcf70" }
}
```

Only `format`, `version` and `name` are needed; everything else falls back to the look the theme is based on. LinXTerm
writes version 2 and reads versions 1 and 2; version 1 named the picture modes `cover`, `contain` and `center`, which still
load as `fill`, `fit` and `centre`.

- **based_on**: `dark` or `light`, LinXTerm's own looks. What the theme leaves out comes from it.
- **colours**: six colours, written `#rrggbb`, that every colour of the interface follows.
  - `surface` is the window's background. Darker panels go a little deeper than it, and the lighter greys of borders,
    labels and text run from it up to `text`.
  - `accent` takes the blues: links, focus, selection. `attention` takes the golds and ambers, `danger` the reds and
    `success` the greens. Dark coloured backgrounds, such as a selected row, become the surface tinted with their colour.
  - A person's own tab colours keep their colours in every theme.
- **palette**: Qt's palette roles set exactly: `window`, `windowText`, `base`, `alternateBase`, `button`, `buttonText`,
  `highlight`, `highlightedText`, `rowHighlight`, `rowPressed`, `mid`, `edge`, `placeholderText`, `toolTipBase`, `link`,
  `linkVisited`, `disabledText`, `muted`. Three more colour one border each, and LinXTerm keeps its own colour for any a
  theme leaves out: `fieldFocus` (a field being typed in), `dialogEdge` (the frame round each dialog) and `tabEdge` (the
  outline of the chosen tab, in the window's tab row and in dialogs' tabs). `progress` fills progress
  bars, such as a copy's; a person's choice in Configuration, Display, Look, comes before it.
- **exact**: any colour LinXTerm draws, by its value in the dark look, set to exactly another. At most 400.
- **shape**: corner rounding in pixels (0 to 24) for buttons, fields, menus, dialogs, tabs and tooltips, the border width
  (0 to 4), and a soft `shadow` under menus and dialogs (0 to 24 pixels deep).
- **backgrounds**: pictures behind the `window`, the `home` screen, the `sidebar`, the `tabs` bar and each `terminal`.
  The home screen, sidebar and tab bar show the window's picture when they have none of their own; a terminal shows only its
  own. `fit` is `fit` (the whole picture, with bands), `fill` (covering, its edges cut off), `tile`, `centre` (at its own
  size in the middle) or `none`: no picture there, not even the window's, written with no `image` or `gradient`. `dim` (0 to
  0.9) fades the picture towards the colour behind it, so
  that what is in front stays readable. A picture is a PNG or JPEG file at the top of the theme, named with letters, digits,
  spaces, dots, dashes and underscores. Instead of a picture, a background can be a `gradient` of two colours, top to bottom,
  or left to right with `"horizontal": true`.
- **glass**: how solid menus (0.5 to 1) and dialogs (0.7 to 1) are, and how far what is behind them is blurred (0 to 32
  pixels). The blur needs Qt 6.5 or later and the graphics card; elsewhere the glass is see-through only.
- **font**: a `.ttf` or `.otf` file at the top of the theme, used for the interface's text while no interface font is chosen
  in Configuration.
- **terminal**: `foreground`, `background` and `cursor` colours, and a `palette` of all 16 ANSI colours, black to bright
  white. They are used while the terminal colour scheme is LinXTerm's default and no palette of the person's own is set.
- **icons**: a folder named `icons` beside `theme.json`, holding SVG or PNG files named after LinXTerm's symbols, such as
  `session.svg` or `rdp.png`, which replace those icons. An SVG must stand alone: one with an address, a script, an outside
  file or an entity is refused. The symbols are:
  `accept`, `add`, `ascii`, `back`, `cancel`, `captions`, `chart`, `clock`, `close`, `connect`, `copy`, `cpu`, `cut`,
  `delete`, `disconnect`, `document`, `download`, `drive`, `duplicate`, `edit`, `exit`, `export`, `files`, `find`,
  `folder`, `font`, `forward`, `fullscreen`, `globe`, `help`, `home`, `image`, `import`, `insert-above`, `insert-below`,
  `key`, `keyboard`, `link`, `macro`, `maximize`, `memory`, `minimize`, `mosh`, `multiexec`, `network`, `packages`,
  `palette`, `parent`, `paste`, `pause`, `pin`, `ping`, `play`, `ports`, `processes`, `rdp`, `reconnect`, `record`,
  `redo`, `refresh`, `rename`, `restore`, `save`, `screens`, `select-all`, `serial`, `servers`, `session`, `sessions`,
  `settings`, `sidebar`, `split`, `ssh`, `stop`, `system`, `telnet`, `temperature`, `terminal`, `tools`, `transfer`,
  `transfers`, `tunnel`, `undo`, `upload`, `user`, `view`, `vnc`, `wsl`, `xserver`, `zoom-in`, `zoom-out`.
  The file types: `file-archive`, `file-assembly`, `file-audio`, `file-backup`, `file-basic`, `file-batch`,
  `file-book`, `file-build`, `file-c`, `file-calendar`, `file-capture`, `file-certificate`, `file-checksum`,
  `file-code`, `file-config`, `file-container`, `file-cpp`, `file-crash`, `file-csharp`, `file-css`, `file-csv`,
  `file-database`, `file-device`, `file-disk`, `file-drawing`, `file-font`, `file-git`, `file-go`, `file-header`,
  `file-image`, `file-java`, `file-javascript`, `file-json`, `file-key`, `file-kotlin`, `file-library`, `file-link`,
  `file-locked`, `file-log`, `file-lua`, `file-machine`, `file-mail`, `file-markdown`, `file-model`, `file-notebook`,
  `file-package`, `file-patch`, `file-pdf`, `file-perl`, `file-php`, `file-powershell`, `file-program`, `file-python`,
  `file-r`, `file-readme`, `file-ruby`, `file-rust`, `file-service`, `file-shell`, `file-shortcut`, `file-slides`,
  `file-spreadsheet`, `file-sql`, `file-swift`, `file-temporary`, `file-terraform`, `file-tex`, `file-text`,
  `file-typescript`, `file-video`, `file-web`, `file-word`, `file-xml`, `file-yaml`. `file-link` is laid over the icon
  of a link.

## What a theme must keep

- **Readable text.** `text` on `surface` needs a contrast of at least 4.5:1, and `accent`, `attention`, `danger` and
  `success` at least 3:1. A palette that sets both `window` and `windowText` needs 4.5:1 between them. LinXTerm refuses a
  theme that falls short, so that host-key, password and approval questions read in every theme.
- **Readable terminals.** A terminal's `foreground` on its `background` needs 4.5:1 as well.
- **Visible borders.** A palette `edge`, `fieldFocus`, `dialogEdge` or `tabEdge` needs 1.5:1 on the surface.
- **Limits.** A picture is at most 8 MiB, an icon 256 KiB, a font 4 MiB, the whole theme at most 32 MiB, at most 400 icons,
  and a zip at most 450 files. Zips are read stored or deflated, with their files at the top or in `icons`.

## Making one in LinXTerm

**Configuration → Display → Theme → Make a theme…**, or **Make a copy…** of the theme chosen, opens the theme builder
beside the window, which shows the theme as you change it: its colours and borders, shapes, glass, the pictures behind each
part with their modes (Fit, Fill, Tile, Centre, None), the font, terminal colours, and your own icons (**Choose…** and
**Reset** for each symbol). Save it, use it, and **Export…** it as a zip to share.

## Checking a theme

`LinXTerm-MCP theme-check theme-folder-or.zip` reads a theme exactly as LinXTerm would import it, and says what it would keep
or why it would refuse it.

## Trying a theme safely

After OK, LinXTerm asks **Keep this theme?** and goes back to the look before after 15 seconds without an answer. If a theme
ever makes LinXTerm hard to use, start it without the theme: hold **Shift** while it starts on Windows, choose **LinXTerm
(default theme)** in the Linux menu, or start it with `--default-theme`. LinXTerm also leaves the theme out by itself after a
start that did not finish.

## Sharing

Zip the folder's files (not the folder) and share the zip. Use only pictures and names you may share; LinXTerm's own themes
use original artwork only.
