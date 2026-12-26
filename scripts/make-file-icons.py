"""Draws the icons of the known file types: crates/desktop/assets/icons/file-*.svg.

They are drawn on a grid of 16, the size they show at, so that their lines fall on whole dots. Documents and code are a page
with a coloured label; everything else has a shape of its own. Which file gets which icon is in
crates/core/src/file_icons.json. After a change, run make-light-icons.py as well.

    make-file-icons.py          write the icons and their entries in resources.qrc
    make-file-icons.py --check  only say whether they are up to date (exit 1 when not)
"""
import argparse
import sys
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
desktop = Path(__file__).resolve().parent.parent / 'crates/desktop'
icons = desktop / 'assets/icons'

# Letters of 3 by 5 dots, some wider, as lines through the middle of the dots.
LETTERS = {
    'A': (3, '0,4 0,1 1,0 2,1 2,4|0,2 2,2'), 'B': (3, '0,0 0,4 1,4 2,3 1,2 2,1 1,0 0,0|0,2 1,2'), 'C': (3, '2,0 0,0 0,4 2,4'),
    'D': (3, '0,0 1,0 2,1 2,3 1,4 0,4 0,0'), 'F': (3, '2,0 0,0 0,4|0,2 2,2'), 'G': (3, '2,0 0,0 0,4 2,4 2,2'),
    'H': (3, '0,0 0,4|2,0 2,4|0,2 2,2'), 'J': (3, '2,0 2,4 0,4 0,3'), 'K': (3, '0,0 0,4|2,0 2,1 1,2 2,3 2,4|0,2 1,2'),
    'L': (3, '0,0 0,4 2,4'), 'M': (5, '0,4 0,0 2,2 4,0 4,4'), 'N': (4, '0,0 0,4|3,0 3,4|1,1 2,2'), 'O': (3, '0,0 2,0 2,4 0,4 0,0'),
    'P': (3, '0,4 0,0 2,0 2,2 0,2'), 'Q': (3, '0,0 2,0 2,4 0,4 0,0|1,3 2,4'), 'R': (3, '0,4 0,0 2,0 2,2 0,2|1,2 2,4'),
    'S': (3, '2,0 0,0 0,2 2,2 2,4 0,4'), 'T': (3, '0,0 2,0|1,0 1,4'), 'U': (3, '0,0 0,4 2,4 2,0'), 'V': (3, '0,0 0,2 1,4 2,2 2,0'),
    'W': (5, '0,0 1,4 2,2 3,4 4,0'), 'X': (3, '0,0 0,1 2,3 2,4|2,0 2,1 0,3 0,4'), 'E': (3, '2,0 0,0 0,4 2,4|0,2 2,2'),
    'Y': (3, '0,0 0,1 1,2 2,1 2,0|1,2 1,4'), 'm': (3, '0,4 0,0 1,1 2,0 2,4'),  # a narrow M
    '#': (5, '1,0 1,4|3,0 3,4|0,1 4,1|0,3 4,3'), '+': (3, '0,2 2,2|1,1 1,3'), '{': (3, '2,0 1,0 1,4 2,4|0,2 1,2'),
    '}': (3, '0,0 1,0 1,4 0,4|1,2 2,2'), '<': (3, '2,0 0,2 2,4'), '>': (3, '0,0 2,2 0,4'), '/': (3, '2,0 0,4'),
}
PAGE = '<path d="M2.5 1.5h7l3 3v10h-10z" fill="{fill}" stroke="{line}"/><path d="M9.5 1.5v3h3" stroke="{line}"/>'
PALE = PAGE.format(fill='#2b3d49', line='#8fb9ce')


def line(points, colour, width=1):
    return f'<path d="{points}" stroke="{colour}"' + (f' stroke-width="{width}"' if width != 1 else '') + '/>'


def label(text, colour, ink='#ffffff'):
    """A page with a coloured label of up to three letters."""
    width = sum(LETTERS[c][0] for c in text) + len(text) - 1
    at, drawn = 1 + (13 - width) / 2, []
    for c in text:
        for stroke in LETTERS[c][1].split('|'):
            points = [tuple(map(float, p.split(','))) for p in stroke.split()]
            drawn.append('M' + 'L'.join(f'{at + x + .5:g} {8 + y + .5:g}' for x, y in points))
        at += LETTERS[c][0] + 1
    return PALE + f'<rect x="1" y="7" width="13" height="7" rx="1" fill="{colour}"/><path d="{"".join(drawn)}" stroke="{ink}" stroke-linecap="square"/>'


def terminal(frame, ink):
    return (f'<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#1d262c" stroke="{frame}"/><path d="M2 4.5h12" stroke="{frame}" stroke-width="2"/>'
            f'<path d="M4 7.5l2 1.5-2 1.5M8 11.5h4" stroke="{ink}" stroke-linecap="round"/>')


def box(colour, top, inner):
    return f'<path d="M1.5 5.5h13v9h-13z" fill="{colour}" stroke="{top}"/><path d="M1.5 5.5l2-3h9l2 3" fill="{colour}" stroke="{top}"/>{inner}'


ICONS = {
    # Documents
    'pdf': label('PDF', '#cf4141'), 'word': label('DOC', '#3672c0'), 'csv': label('CSV', '#2c8a56'), 'markdown': label('MD', '#4b7f9f'),
    'tex': label('TEX', '#37837c'),
    'spreadsheet': '<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#e9f5ed" stroke="#2c8a56"/><path d="M2 4.5h12" stroke="#2c8a56" stroke-width="3"/>'
                   '<path d="M2 9.5h12M5.5 5v8.5M10.5 5v8.5" stroke="#2c8a56"/>',
    'slides': '<rect x="1.5" y="2.5" width="13" height="8" fill="#fbe7d8" stroke="#d9692c"/><path d="M4.5 9v-2M7.5 9v-4M10.5 9v-3" stroke="#d9692c" stroke-width="2"/>'
              '<path d="M8 11v2M4.5 14.5l3.5-2 3.5 2" stroke="#d9692c"/>',
    'text': PAGE.format(fill='#dbe7ee', line='#6f97ab') + line('M5 6.5h3M5 8.5h5M5 10.5h5M5 12.5h3', '#4d7285'),
    'log': PAGE.format(fill='#2b3d49', line='#8fb9ce') + '<path d="M4 6.5h1.5" stroke="#6fcf7f"/><path d="M4 8.5h1.5" stroke="#f2c94c"/><path d="M4 10.5h1.5" stroke="#f07a6a"/>'
           '<path d="M4 12.5h1.5" stroke="#6fcf7f"/><path d="M7 6.5h2M7 8.5h4M7 10.5h4M7 12.5h3" stroke="#c4dbe6"/>',
    'readme': '<path d="M8 4C6 2.6 3.6 2.4 1.5 3v9.5c2.1-.6 4.5-.4 6.5 1 2-1.4 4.4-1.6 6.5-1V3C12.4 2.4 10 2.6 8 4z" fill="#dbe7ee" stroke="#4b86b0"/>'
              '<path d="M8 4v9.5" stroke="#4b86b0"/><path d="M3.5 5.5l2.5.5M3.5 8l2.5.5M10 6l2.5-.5M10 8.5l2.5-.5" stroke="#4b86b0"/>',
    'book': '<path d="M3.5 1.5h9v13h-9z" fill="#7a5a9c" stroke="#b79ad6"/><path d="M5.5 2v12" stroke="#b79ad6"/><path d="M7.5 5.5h3" stroke="#ffffff"/>',
    'mail': '<rect x="1.5" y="3.5" width="13" height="9" rx="1" fill="#e8eef2" stroke="#5a8fb5"/><path d="M2 4.5l6 4.5 6-4.5" stroke="#5a8fb5"/>',
    'calendar': '<rect x="2.5" y="3.5" width="11" height="11" rx="1" fill="#eef2f4" stroke="#c05050"/><path d="M3 5.5h10" stroke="#c05050" stroke-width="3"/>'
                '<path d="M5.5 1.5v3M10.5 1.5v3" stroke="#c05050"/><path d="M5 9.5h1M8 9.5h1M11 9.5h.5M5 12h1M8 12h1" stroke="#5d6b73" stroke-width="1.5"/>',
    # Pictures, sound and film
    'image': '<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#cfe8f3" stroke="#3f8aa8"/><circle cx="5" cy="6" r="1.5" fill="#f0b429"/>'
             '<path d="M2 13l4-4.5 2.5 2.5 2-2 3.5 4z" fill="#4fa35a"/>',
    'drawing': '<rect x="1.5" y="1.5" width="13" height="13" rx="1" fill="#fdf0dc" stroke="#d98b2b"/><path d="M4 11.5C4 5.5 12 10.5 12 4.5" stroke="#d98b2b"/>'
               '<path d="M3 10.5h2v2h-2zM11 3.5h2v2h-2z" fill="#b8641a"/>',
    'audio': '<path d="M5.5 12V3.5l7-1.5v8.5" stroke="#c77ae0" stroke-width="1.5"/><path d="M5.5 5.5l7-1.5" stroke="#c77ae0" stroke-width="1.5"/>'
             '<ellipse cx="4" cy="12.2" rx="2.2" ry="1.8" fill="#a855c7"/><ellipse cx="11" cy="10.7" rx="2.2" ry="1.8" fill="#a855c7"/>',
    'video': '<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#5a3d8a" stroke="#a98be0"/><path d="M3.5 3v10M12.5 3v10" stroke="#e4d9f7" stroke-dasharray="1.5 1.5"/>'
             '<path d="M6.5 5.5v5l4-2.5z" fill="#ffffff"/>',
    'font': PAGE.format(fill='#e9e4f3', line='#8a78b8') + '<path d="M4.5 12.5l3-7 3 7M5.5 10.5h4" stroke="#5b478f"/>',
    'model': '<path d="M8 1.5l6 3v7l-6 3-6-3v-7z" fill="#3b7f8c" stroke="#8fd3df"/><path d="M2 4.5l6 3 6-3M8 7.5v7" stroke="#8fd3df"/>',
    # Archives, packages and discs
    'archive': '<rect x="2.5" y="1.5" width="11" height="13" rx="1" fill="#c9952b" stroke="#f0c766"/><path d="M7.5 2v7" stroke="#5a3f0a" stroke-width="1"/><path d="M8.5 3v6" stroke="#fff1cc" stroke-width="1" stroke-dasharray="1 1"/>'
               '<rect x="6.5" y="9.5" width="3" height="3" fill="#fff1cc" stroke="#5a3f0a"/>',
    'package': box('#a06a3a', '#dba775', '<path d="M8 2.5v3" stroke="#dba775"/><path d="M8 5.5v4" stroke="#f1d9bf" stroke-width="3"/>'),
    'disk': '<circle cx="8" cy="8" r="6.5" fill="#9fb4c0" stroke="#dfe9ee"/><path d="M8 8L12.5 4M8 8L3.5 12" stroke="#e9f3f7" stroke-width="1.5"/>'
            '<circle cx="8" cy="8" r="2.3" fill="#2b3d49" stroke="#5d7683"/>',
    'machine': '<rect x="1.5" y="2.5" width="13" height="9" rx="1" fill="#2f6d8f" stroke="#8cc7e6"/><path d="M8 12v2M4.5 14.5h7" stroke="#8cc7e6"/>'
               '<rect x="5.5" y="4.5" width="5" height="5" fill="#8cc7e6"/>',
    'container': '<path d="M1.5 9.5h4v4h-4zM6 9.5h4v4h-4zM10.5 9.5h4v4h-4zM6 4.5h4v4h-4zM10.5 4.5h4v4h-4z" fill="#2a7fb8" stroke="#9bd0f0"/>',
    # Keys and what is locked
    'key': '<circle cx="5" cy="8" r="3.3" stroke="#e8b93a" stroke-width="2"/><path d="M8.5 8h6M11.5 8v3M14 8v2.5" stroke="#e8b93a" stroke-width="2"/><circle cx="5" cy="8" r=".8" fill="#e8b93a"/>',
    'certificate': PAGE.format(fill='#f1efe4', line='#a99a63') + '<path d="M4.5 5.5h3M4.5 7.5h2" stroke="#8a7c4b"/>'
                   '<path d="M8 11l-1.5 4 2.5-1.2L11.5 15l-1.5-4z" fill="#b8433b"/><circle cx="9" cy="9.5" r="2.7" fill="#e0b23a" stroke="#9c7614"/>',
    'locked': '<path d="M4.5 7.5v-2.5a3.5 3.5 0 0 1 7 0v2.5" stroke="#b9c7cf" stroke-width="1.7"/><rect x="2.5" y="7.5" width="11" height="7" rx="1" fill="#c78a1f" stroke="#f0c766"/>'
              '<path d="M8 10v2.5" stroke="#3d2a05" stroke-width="1.8"/>',
    'checksum': PALE + '<path d="M4.5 9.5l2.5 2.5 4-5" stroke="#6fd07f" stroke-width="1.8"/>',
    # Programs and what belongs to them
    'program': '<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#e6eef3" stroke="#3d7fb5"/><path d="M2 4.5h12" stroke="#3d7fb5" stroke-width="3"/>'
               '<path d="M6 7.5v4.5l4-2.25z" fill="#3d7fb5"/>',
    'library': '<path d="M2.5 9.5h5v5h-5zM8.5 9.5h5v5h-5zM5.5 3.5h5v5h-5z" fill="#6a7fa8" stroke="#b7c6e6"/>',
    'service': '<path d="M8 1.5v3M8 11.5v3M1.5 8h3M11.5 8h3M3.4 3.4l2.1 2.1M10.5 10.5l2.1 2.1M3.4 12.6l2.1-2.1M10.5 5.5l2.1-2.1" stroke="#8aa3b1" stroke-width="2.2"/>'
               '<circle cx="8" cy="8" r="4" fill="#5f7a89" stroke="#8aa3b1"/><circle cx="8" cy="8" r="1.5" fill="#1d262c"/>',
    'config': '<rect x="1.5" y="1.5" width="13" height="13" rx="1.5" fill="#33454f" stroke="#7f9baa"/><path d="M4 4.5h8M4 8h8M4 11.5h8" stroke="#9fb7c4"/>'
              '<path d="M9 3h2v3h-2zM5 6.5h2v3h-2zM8 10h2v3h-2z" fill="#f2c94c"/>',
    'crash': PALE + '<path d="M8.5 5.5l-3.5 4.5h2.5l-1 3.5 4-5h-2.5l1-3z" fill="#f2994a"/>',
    'shell': terminal('#4c9a63', '#a6e3b5'), 'powershell': terminal('#3a74c4', '#a9cbff'), 'batch': terminal('#7d8a92', '#dfe6ea'),
    # Data
    'database': '<path d="M2.5 4v8c0 1.4 2.5 2.5 5.5 2.5s5.5-1.1 5.5-2.5V4" fill="#2f7f93" stroke="#8fd3df"/><ellipse cx="8" cy="4" rx="5.5" ry="2.5" fill="#4aa3b8" stroke="#8fd3df"/>'
                '<path d="M2.5 8c0 1.4 2.5 2.5 5.5 2.5s5.5-1.1 5.5-2.5" stroke="#8fd3df"/>',
    'sql': label('SQL', '#2f7f93'), 'json': label('{}', '#d8b02c', '#2b2300'), 'xml': label('<>', '#b0672c'),
    'yaml': label('YmL', '#a84f72'), 'capture': '<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="#16232a" stroke="#5fb0a4"/><path d="M3 8.5h2l1.5-3.5 2.5 6.5 1.5-3h2.5" stroke="#7fe0c8"/>',
    # Code
    'code': label('</>', '#5b6f7c'), 'python': label('PY', '#34699a', '#ffe071'), 'javascript': label('JS', '#e6c92f', '#2b2700'),
    'typescript': label('TS', '#2f74c0'), 'rust': label('RS', '#a9502b'), 'go': label('GO', '#1f8ba6'), 'c': label('C', '#4f739b'),
    'cpp': label('C++', '#3f62ad'), 'header': label('H', '#7d62ad'), 'csharp': label('C#', '#3a8a3d'), 'php': label('PHP', '#6a6ea8'),
    'ruby': label('RB', '#b5332b'), 'perl': label('PL', '#40727f'), 'lua': label('LUA', '#33489c'), 'swift': label('SW', '#dc5a34'),
    'kotlin': label('KT', '#7c52d6'), 'r': label('R', '#356fbd'), 'basic': label('VB', '#66489c'), 'assembly': label('ASM', '#6b6b6b'),
    'css': label('CSS', '#7347bd'), 'notebook': label('NB', '#d9692c'), 'terraform': label('TF', '#6f4fcf'),
    'java': '<path d="M3.5 7.5h7v3.5a3 3 0 0 1-3 3h-1a3 3 0 0 1-3-3z" fill="#c9622e" stroke="#f0a276"/><path d="M10.5 8.5h1.5a1.5 1.5 0 0 1 0 3.5h-1.5" stroke="#f0a276"/>'
            '<path d="M5.5 5.5c-1-1.5 1-2 0-4M8.5 5.5c-1-1.5 1-2 0-4" stroke="#7fb4d8"/>',
    'web': '<circle cx="8" cy="8" r="6.5" fill="#2a78a8" stroke="#9bd0f0"/><path d="M1.5 8h13M8 1.5c-4 4-4 9 0 13M8 1.5c4 4 4 9 0 13" stroke="#cfeaf8"/>',
    'patch': PALE + '<path d="M5 7.5h5M7.5 5v5" stroke="#6fd07f" stroke-width="1.5"/><path d="M5 12.5h5" stroke="#f07a6a" stroke-width="1.5"/>',
    'git': '<path d="M4.5 4v8M4.5 9.5c0-3 6-1 6-4" stroke="#e0714d" stroke-width="1.5"/><circle cx="4.5" cy="3.5" r="2" fill="#e0714d"/>'
           '<circle cx="4.5" cy="12.5" r="2" fill="#e0714d"/><circle cx="10.8" cy="4.5" r="2" fill="#e0714d"/>',
    'build': '<path d="M9 6.5L3.5 13" stroke="#b9824d" stroke-width="2.5" stroke-linecap="round"/><path d="M5.5 4l3.5-2.5 5 4.5-2 2.5-2-1.5-1.5.5z" fill="#8fa3ae" stroke="#d5e0e6"/>',
    # What is not the thing itself
    'backup': PALE + '<path d="M4.8 9.5a3 3 0 1 0 1-2.3" stroke="#e0b23a" stroke-width="1.5"/><path d="M4.3 5.3v2.7h2.7z" fill="#e0b23a"/>',
    'temporary': '<path d="M2.5 1.5h7l3 3v10h-10z" fill="#222c32" stroke="#9aa9b1" stroke-dasharray="2 1.5"/>',
    'shortcut': PALE + '<path d="M5 12.5c0-3.5 1.5-4.5 4-4.5" stroke="#7cc4f0" stroke-width="1.5"/><path d="M8.5 5.5v5l3-2.5z" fill="#7cc4f0"/>',
    'device': '<rect x="3.5" y="3.5" width="9" height="9" rx="1" fill="#3f5560" stroke="#a9bfca"/><path d="M5.5 1v2M8 1v2M10.5 1v2M5.5 13v2M8 13v2M10.5 13v2M1 5.5h2M1 8h2M1 10.5h2M13 5.5h2M13 8h2M13 10.5h2" stroke="#a9bfca"/>'
              '<rect x="6" y="6" width="4" height="4" fill="#a9bfca"/>',
    # Laid over a file's own icon: a link to it
    'link': '<rect x="0" y="8" width="8" height="8" rx="1" fill="#f4f8fa"/><path d="M2 14.5c0-2.5 1-3.2 2.5-3.2" stroke="#1f6fb0" stroke-width="1.3"/><path d="M4 9v4.5l3-2.25z" fill="#1f6fb0"/>',
}

wanted = {f'file-{name}': f'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">{body}</svg>\n' for name, body in ICONS.items()}
qrc = desktop / 'resources.qrc'
resources = qrc.read_text(encoding='utf-8')
start, end = '  <!-- file types: scripts/make-file-icons.py -->\n', '  <!-- end of file types -->\n'
block = start + ''.join(f'  <file alias="icons/{name}.svg">assets/icons/{name}.svg</file>\n' for name in sorted(wanted)) + end
if start in resources:
    updated = resources[:resources.index(start)] + block + resources[resources.index(end) + len(end):]
else:
    updated = resources.replace('</qresource>', block + '</qresource>', 1)
current = {p.stem: p.read_text(encoding='utf-8') for p in icons.glob('file-*.svg')}
if args.check:
    fresh = current == wanted and updated == resources
    print('file type icons up to date' if fresh else 'file type icons out of date: run scripts/make-file-icons.py')
    sys.exit(0 if fresh else 1)
for stale in set(current) - set(wanted):
    (icons / f'{stale}.svg').unlink()
for name, text in wanted.items():
    (icons / f'{name}.svg').write_text(text, encoding='utf-8', newline='')
qrc.write_text(updated, encoding='utf-8', newline='')
print(f'{len(wanted)} file type icons')
