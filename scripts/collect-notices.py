"""Collect dependency notices for a package; needs the Qt SDK the package carries.

With --only-qt it leaves the Rust notices (add-notices.py completes those) and writes the Qt notices and
README.txt for the Qt version of --qt, replacing those of any other Qt version.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tomllib

from fetching import fetch

parser = argparse.ArgumentParser()
parser.add_argument('destination', type=Path)
parser.add_argument('--qt', type=Path, required=True)
parser.add_argument('--name', help='What the notices call this package; its version when left out')
parser.add_argument('--only-qt', action='store_true')
args = parser.parse_args()
project = Path(__file__).resolve().parent.parent
called = args.name or 'LinXTerm ' + (project / 'scripts/version.txt').read_text(encoding='utf-8').strip()
notices = args.destination / 'licenses'
notices.mkdir(exist_ok=True)
NOTICE_NAMES = ('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'COPYRIGHT')


def collect_rust():
    registry = Path.home() / '.cargo/registry/src'
    index = []
    for package in tomllib.loads((project / 'Cargo.lock').read_text(encoding='utf-8'))['package']:
        if 'source' not in package:
            continue
        name = f'{package["name"]}-{package["version"]}'
        candidates = list(registry.glob(f'*/{name}'))
        if not candidates:
            raise RuntimeError(f"Fetch the locked crate source before collecting notices: {name}")
        crate = candidates[0]
        metadata = tomllib.loads((crate / 'Cargo.toml').read_text(encoding='utf-8'))['package']
        index.append({'crate': name, 'license': metadata.get('license', ''), 'repository': metadata.get('repository', '')})
        target = notices / 'rust' / name
        target.mkdir(parents=True, exist_ok=True)
        for source in crate.iterdir():
            if source.is_file() and source.name.upper().startswith(NOTICE_NAMES):
                shutil.copy2(source, target / source.name)
        license_file = metadata.get('license-file')
        if license_file:
            source = (crate / license_file).resolve()
            if source.is_relative_to(crate.resolve()) and source.is_file():
                shutil.copy2(source, target / source.name)
        if not any(target.iterdir()):
            # A crate that carries C code of another project may keep that project's notices in its folder
            # (the oracle crate keeps ODPI-C's in odpi/).
            for folder in sorted(p for p in crate.iterdir() if p.is_dir()):
                for source in folder.iterdir():
                    if source.is_file() and source.name.upper().startswith(NOTICE_NAMES):
                        shutil.copy2(source, target / f'{folder.name}-{source.name}')
    (notices / 'rust-dependencies.json').write_text(json.dumps(index, indent=2) + '\n', encoding='utf-8')
    sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    standard = notices / 'rust-standard-library'
    standard.mkdir(exist_ok=True)
    for source in (sysroot / 'share/doc/rust').glob('*'):
        if source.is_file() and source.name.upper().startswith(('LICENSE', 'COPYRIGHT', 'NOTICE')):
            shutil.copy2(source, standard / source.name)
    print(f'Collected notices for {len(index)} Rust packages.')


if not args.only_qt:
    collect_rust()

# The Qt version is the kit's own: <Qt>/<version>/msvc2022_64.
version = args.qt.resolve().parent.name
assert version.count('.') == 2 and all(part.isdigit() for part in version.split('.')), f'Not a Qt kit folder: {args.qt}'
series = version.rsplit('.', 1)[0]
qt = notices / f'qt-{version}'
older = [p for p in notices.glob('qt-*') if p.is_dir() and p != qt]
qt.mkdir(exist_ok=True)
shutil.copytree(args.qt / 'sbom', qt / 'sbom', dirs_exist_ok=True)
texts = []
try:
    entries = json.loads(fetch(f'https://api.github.com/repos/qt/qtbase/contents/LICENSES?ref=v{version}'))
    for entry in entries:
        name = entry['name']
        if entry['type'] != 'file' or Path(name).name != name:
            continue
        url = f'https://raw.githubusercontent.com/qt/qtbase/v{version}/LICENSES/' + name
        (qt / name).write_bytes(fetch(url))
        texts.append(name)
except OSError as error:
    # Offline: the licence texts are the same from one Qt version to the next, so those already here,
    # an earlier version's, or an earlier package's beside this one are carried; build notes (sbom) are not.
    # Earlier packages are only read from, never changed.
    package = args.destination.resolve()
    earlier = sorted((p for p in package.parent.glob('*/licenses/qt-*') if p.is_dir() and package not in p.parents),
                     key=lambda p: p.stat().st_mtime, reverse=True)
    source = None
    for folder in [qt, *older, *earlier]:
        if any(t.is_file() for t in folder.iterdir()):
            source = folder
            break
    if source is None:
        raise RuntimeError(f'Cannot fetch the Qt licence texts and have none to carry: {error}')
    for text in (t for t in source.iterdir() if t.is_file()):
        if source != qt:
            shutil.copy2(text, qt / text.name)
        texts.append(text.name)
    print('Qt licence texts carried from', source, 'because:', error)
for folder in older:
    shutil.rmtree(folder)
sources = ''.join(f'https://download.qt.io/archive/qt/{series}/{version}/submodules/{module}-everywhere-src-{version}.tar.xz\n'
                  for module in ('qtbase', 'qtdeclarative', 'qtsvg'))
(notices / 'README.txt').write_text(
    f'{called} uses dynamically linked, unmodified Qt {version} libraries.\n'
    'Qt is Copyright The Qt Company Ltd. and other contributors. LGPLv3 and GPLv3 texts and Qt notices are included.\n'
    'The Qt shared libraries can be replaced with compatible builds. The LinXTerm source and build scripts are provided separately.\n'
    'This package does not restrict reverse engineering for debugging modifications to the Qt libraries.\n'
    'Corresponding Qt source archives:\n'
    + sources
    + 'Rust dependency notices are under rust/. The dependency index includes build-time crates.\n'
    'Microsoft runtime and D3D compiler files are Microsoft redistributable components.\n', encoding='utf-8')
print(f'Collected the notices of Qt {version}: {len(set(texts))} licence files.')
