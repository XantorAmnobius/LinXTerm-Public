"""Makes the light theme's versions of LinXTerm's line symbols.

The symbols are drawn for the dark look: a line symbol with no filled shapes, drawn in pale greyish colours,
nearly vanishes on the light look's pale bars. For each such symbol this writes a copy under icons/light/
with those colours darkened, keeping their hue, lists it in resources.qrc, and writes their names into
Theme.qml's lightIcons. Symbols with filled shapes keep their colours: their pale lines are drawn over the fill.

    make-light-icons.py          write the copies, the resource entries and the list
    make-light-icons.py --check  only say whether they are up to date (exit 1 when not)
"""
import argparse
import re
import sys
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
desktop = Path(__file__).resolve().parent.parent / 'crates/desktop'
icons = desktop / 'assets/icons'
light = icons / 'light'
COLOUR = re.compile(r'(stroke|fill)="(#[0-9a-fA-F]{6})"')


def luminance(rgb):
    def channel(c):
        c /= 255
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (channel(x) for x in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def pale(hex_colour):
    rgb = [int(hex_colour[i:i + 2], 16) for i in (1, 3, 5)]
    high = max(rgb)
    saturation = (high - min(rgb)) / high if high else 0
    # Against the light look's window colour, #f0f0f0: less than 1.6 to 1, and greyish.
    contrast = (luminance((240, 240, 240)) + 0.05) / (luminance(rgb) + 0.05)
    return contrast < 1.6 and saturation < 0.35


def darker(hex_colour):
    return '#' + ''.join(f'{round(int(hex_colour[i:i + 2], 16) * 0.42):02x}' for i in (1, 3, 5))


wanted = {}
for source in sorted(icons.glob('*.svg')):
    text = source.read_text(encoding='utf-8')
    colours = COLOUR.findall(text)
    filled = any(kind == 'fill' for kind, _ in colours)
    if filled or not any(pale(c) for _, c in colours):
        continue
    wanted[source.stem] = COLOUR.sub(lambda m: f'{m.group(1)}="{darker(m.group(2)) if pale(m.group(2)) else m.group(2)}"', text)

qrc = desktop / 'resources.qrc'
resources = qrc.read_text(encoding='utf-8')
entries = ''.join(f'  <file alias="icons/light/{name}.svg">assets/icons/light/{name}.svg</file>\n' for name in sorted(wanted))
start, end = '  <!-- light symbols: scripts/make-light-icons.py -->\n', '  <!-- end of light symbols -->\n'
block = start + entries + end
if start in resources:
    updated = resources[:resources.index(start)] + block + resources[resources.index(end) + len(end):]
else:
    updated = resources.replace('</qresource>', block + '</qresource>', 1)
theme = desktop / 'qml/Theme.qml'
themed = theme.read_text(encoding='utf-8')
line = re.compile(r'    readonly property var lightIcons:\[[^\]]*\] // scripts/make-light-icons\.py\n')
assert len(line.findall(themed)) == 1, 'Theme.qml has no lightIcons line'
names = '[' + ','.join(f'"{name}"' for name in sorted(wanted)) + ']'
listing = line.sub(lambda _: f'    readonly property var lightIcons:{names} // scripts/make-light-icons.py\n', themed)
current = {p.stem: p.read_text(encoding='utf-8') for p in light.glob('*.svg')} if light.exists() else {}
fresh = current == wanted and updated == resources and listing == themed
if args.check:
    print('light symbols up to date' if fresh else 'light symbols out of date: run scripts/make-light-icons.py')
    sys.exit(0 if fresh else 1)
light.mkdir(exist_ok=True)
for stale in set(current) - set(wanted):
    (light / f'{stale}.svg').unlink()
for name, text in wanted.items():
    (light / f'{name}.svg').write_text(text, encoding='utf-8', newline='')
qrc.write_text(updated, encoding='utf-8', newline='')
theme.write_text(listing, encoding='utf-8', newline='')
print(f'{len(wanted)} light symbols:', ', '.join(sorted(wanted)))
