"""Gives every locked crate in a package its license notice. Arguments: package, cargo registry source
folder, project.

Notices from an earlier package are kept for the crates still locked; those of a crate, or of a version
of one, that is locked no longer are taken out. A crate's own license files are copied. A crate published
without any, whose license is only declared in its Cargo.toml, gets that license's text, with its
authors as the copyright holders. The script fails if any crate is left without a notice.
"""
import json
from pathlib import Path
import shutil
import sys

try:
    import tomllib
except ModuleNotFoundError:
    # macOS's own Python is older; the pip that comes with it reads the same files.
    from pip._vendor import tomli as tomllib

package, registry, project = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
notices = package / 'licenses'
index_path = notices / 'rust-dependencies.json'
index = json.loads(index_path.read_text(encoding='utf-8')) if index_path.exists() else []
by_name = {entry['crate']: entry for entry in index}
NOTICE_FILES = ('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'COPYRIGHT')


def standard_texts():
    """The Apache-2.0 text, and the MIT text without its copyright line, as crates in the registry ship them."""
    apache = mit = None
    for path in sorted(registry.glob('*/*/LICENSE-APACHE*')):
        text = path.read_text(encoding='utf-8', errors='replace')
        if 'Apache License' in text and 'Version 2.0' in text and 'END OF TERMS AND CONDITIONS' in text:
            apache = text
            break
    for path in sorted(registry.glob('*/*/LICENSE-MIT*')):
        text = path.read_text(encoding='utf-8', errors='replace')
        start = text.find('Permission is hereby granted')
        if start > 0 and 'THE SOFTWARE IS PROVIDED "AS IS"' in text:
            mit = text[start:]
            break
    assert apache and mit, 'The standard license texts were not found in the registry'
    return apache, mit


APACHE, MIT = standard_texts()
# The 3-Clause BSD License's text, after its copyright line (boringtun ships none).
BSD3 = '''Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and
   the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions
   and the following disclaimer in the documentation and/or other materials provided with the
   distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse
   or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF
THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
'''


def source_copyright(crate):
    """The copyright line at the top of a crate's own src/lib.rs, if it has one."""
    lib = crate / 'src' / 'lib.rs'
    if not lib.is_file():
        return None
    for line in lib.read_text(encoding='utf-8', errors='replace').splitlines()[:10]:
        text = line.lstrip('/ !*').strip()
        if text.lower().startswith('copyright'):
            return text
    return None


added, declared, unhandled, skipped = [], [], [], []
# The workspace, and the file share bridge, which keeps its own lock.
LOCKS = [project / 'Cargo.lock', project / 'crates' / 'smb-bridge' / 'Cargo.lock']
for locked in [p for lock in LOCKS if lock.exists() for p in tomllib.loads(lock.read_text(encoding='utf-8'))['package']]:
    name = f"{locked['name']}-{locked['version']}"
    if 'source' not in locked:
        continue
    found = list(registry.glob(f'*/{name}'))
    if not found:
        # Never downloaded here, as for crates only other systems build, so not in this package.
        skipped.append(name)
        continue
    crate = found[0]
    meta = tomllib.loads((crate / 'Cargo.toml').read_text(encoding='utf-8'))['package']
    if name not in by_name:
        by_name[name] = {'crate': name, 'license': meta.get('license', ''), 'repository': meta.get('repository', '')}
        added.append(name)
    target = notices / 'rust' / name
    target.mkdir(parents=True, exist_ok=True)
    for source in crate.iterdir():
        if source.is_file() and source.name.upper().startswith(NOTICE_FILES) and not (target / source.name).exists():
            shutil.copy2(source, target / source.name)
    if any(target.iterdir()):
        continue
    # Published with no license file: its declared license, with its authors as copyright holders.
    expression = meta.get('license', '')
    authors = ', '.join(meta.get('authors', [])) or f'The {locked["name"]} authors'
    parts = []
    if 'MIT' in expression:
        parts.append(f'MIT License\n\nCopyright (c) {authors}\n\n{MIT}')
    if 'Apache-2.0' in expression:
        parts.append(APACHE)
    if 'BSD-3-Clause' in expression:
        holder = source_copyright(crate) or f'Copyright (c) {authors}'
        parts.append(f'BSD 3-Clause License\n\n{holder}\n\n{BSD3}')
    if not parts:
        unhandled.append(f'{name} ({expression or "no license declared"})')
        continue
    header = (f'{locked["name"]} {locked["version"]} is published without a license file. Its Cargo.toml '
              f'declares the license "{expression}", whose text follows, with its authors as the copyright '
              f'holders: {authors}.\n\n')
    (target / 'LICENSE-DECLARED.txt').write_text(header + '\n\n'.join(parts), encoding='utf-8')
    declared.append(name)

# What an earlier package had and this one does not carry any more.
locked_names = {f"{p['name']}-{p['version']}" for lock in LOCKS if lock.exists()
                for p in tomllib.loads(lock.read_text(encoding='utf-8'))['package'] if 'source' in p}
gone = sorted(name for name in by_name if name not in locked_names)
for name in gone:
    del by_name[name]
for folder in list((notices / 'rust').iterdir()):
    if folder.is_dir() and folder.name not in locked_names:
        shutil.rmtree(folder)
index = sorted(by_name.values(), key=lambda entry: entry['crate'])
index_path.write_text(json.dumps(index, indent=2) + '\n', encoding='utf-8')
print('notices added:', added)
print('notices taken out, as these are no longer locked:', gone)
print('declared licenses written:', declared)
print('not built here, so not in this package:', skipped)
empty = [p.name for p in (notices / 'rust').iterdir() if p.is_dir() and not any(p.iterdir())]
if unhandled or empty:
    print('NOTICE_MISSING', unhandled, empty)
    sys.exit(1)
