"""Fetches a Qt kit for building LinXTerm from Qt's own server, each archive checked against its hash.

    fetch-qt.py --platform windows --qt 6.12.1 --webengine 6.140.1 --to C:/Qt
    fetch-qt.py --platform linux   --qt 6.12.1 --webengine 6.140.1 --to /opt/qt
    fetch-qt.py --platform mac     --qt 6.12.1 --webengine 6.140.1 --to ~/Qt

The kit lands in <to>/<qt>/msvc2022_64, gcc_64 or macos, with only the modules LinXTerm uses. From Qt 6.12 the
browser engine has versions of its own (6.140 is Chromium 140 with later security fixes) and gets fixes without
a new Qt, so both are named. check-qt-release.py says what is newest. Needs py7zr (part of aqtinstall).

Without --to it only says what it would fetch.
"""
import argparse
import concurrent.futures
import hashlib
import pathlib
import re
import sys
import xml.etree.ElementTree as ElementTree

from fetching import fetch

ROOT = 'https://download.qt.io/online/qtsdkrepository/'
# repository, folder of the kit, architecture in package names, name of the engine's folder
PLATFORMS = {
    'windows': ('windows_x86', 'msvc2022_64', 'win64_msvc2022_64', 'msvc2022_64'),
    'linux': ('linux_x64', 'gcc_64', 'linux_gcc_64', 'x86_64'),
    'mac': ('mac_x64', 'macos', 'clang_64', 'main'),
}
# Qt's modules beside the base package (qtbase, qtdeclarative, qtsvg, qttools, qttranslations).
MODULES = ('qtwebchannel', 'qtpositioning')
WANTED = ('qtbase', 'qtdeclarative', 'qtsvg', 'qttools', 'qttranslations', 'qtwebchannel', 'qtpositioning',
          'qtserialport', 'qtwebengine', 'icu', 'opengl32sw', 'd3dcompiler')
# These archives hold loose files, which Qt's own installer puts in this folder of the kit.
LOOSE = {'icu': 'lib', 'opengl32sw': 'bin', 'd3dcompiler': 'bin'}


def read(url):
    return fetch(url, timeout=60)


def packages(repository):
    """The repository's packages: name to (version, archives)."""
    found = {}
    for package in ElementTree.fromstring(read(repository + 'Updates.xml')).iter('PackageUpdate'):
        archives = [a.strip() for a in (package.findtext('DownloadableArchives') or '').split(',') if a.strip()]
        found[package.findtext('Name')] = (package.findtext('Version'), archives)
    return found


def chosen(repository, names):
    listed = packages(repository)
    for name in names:
        if name not in listed:
            sys.exit(f'{repository} has no package {name}. It has:\n  ' + '\n  '.join(sorted(listed)))
        version, archives = listed[name]
        for archive in archives:
            if archive.startswith(WANTED) and 'debug-symbols' not in archive:
                yield f'{repository}{name}/{version}{archive}', archive


def fetched(item):
    url, archive = item
    expected = read(url + '.sha1').decode().split()[0].lower()
    data = read(url)
    if hashlib.sha1(data).hexdigest() != expected:
        sys.exit(f'{archive} is not the published one: its hash differs.')
    return archive, data


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--platform', required=True, choices=PLATFORMS)
    parser.add_argument('--qt', required=True, help='such as 6.12.1')
    parser.add_argument('--webengine', required=True, help='such as 6.140.1')
    parser.add_argument('--to', type=pathlib.Path)
    args = parser.parse_args()
    for version in (args.qt, args.webengine):
        if not re.fullmatch(r'6\.\d+\.\d+', version):
            sys.exit(f'{version} is not a version such as 6.12.1.')
    system, folder, architecture, engine_folder = PLATFORMS[args.platform]
    short = args.qt.replace('.', '')
    engine = args.webengine.replace('.', '')
    # Windows has a folder for each compiler; the others have one.
    kit = f'qt6_{short}_{folder}' if args.platform == 'windows' else f'qt6_{short}'
    base = f'{ROOT}{system}/desktop/qt6_{short}/{kit}/'
    web = f'{ROOT}{system}/extensions/qtwebengine/{short}/{engine}/{engine_folder}/'
    names = [f'qt.qt6.{short}.{architecture}'] + [f'qt.qt6.{short}.addons.{m}.{architecture}' for m in MODULES]
    items = list(chosen(base, names)) + list(chosen(web, [f'extensions.qtwebengine.{short}.{engine}.{architecture}']))
    for url, _ in items:
        print(url)
    if not args.to:
        return
    import io
    import py7zr
    target = args.to.expanduser().resolve() / args.qt / folder
    if target.exists():
        sys.exit(f'{target} is there already. Move it away first, so that no file of another kit stays in it.')
    # Built beside it and renamed at the end: a kit that is there is whole.
    partial = target.with_name(target.name + '.partial')
    partial.mkdir(parents=True)
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for archive, data in pool.map(fetched, items):
            with py7zr.SevenZipFile(io.BytesIO(data)) as opened:
                for name in opened.getnames():
                    if name.startswith(('/', '\\')) or ':' in name or '..' in pathlib.PurePosixPath(name).parts:
                        sys.exit(f'{archive} holds a path outside the kit: {name}')
                into = next((place for start, place in LOOSE.items() if archive.startswith(start)), None)
                if into and any('/' in name for name in opened.getnames()):
                    sys.exit(f'{archive} no longer holds loose files. Look where they belong now.')
                # The other archives either start at the kit's root or carry its own folders, below.
                root = partial / args.qt / folder if (partial / args.qt / folder).is_dir() else partial
                opened.extractall(root / into if into else partial)
            print('KIT', archive, len(data), hashlib.sha256(data).hexdigest())
    # Some archives carry the kit's own folders above their files.
    inner = partial / args.qt / folder
    (inner if inner.is_dir() else partial).rename(target)
    if inner.is_dir() or partial.exists():
        for left in sorted(partial.rglob('*'), reverse=True):
            left.rmdir() if left.is_dir() else sys.exit(f'Left over outside the kit: {left}')
        partial.rmdir()
    print('KIT_READY', target)


main()
