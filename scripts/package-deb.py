"""Builds LinXTerm's .deb from a staged Linux package, with only Python's standard library.

The programs go in /opt/linxterm, with linxterm and linxterm-mcp in /usr/bin, a menu entry and an icon.
Dependencies come from --depends, a file written on the build system by dpkg-shlibdeps, so they name the
libraries the programs were linked against, plus the QML modules that no linker sees.
"""
import argparse
import gzip
import hashlib
import io
from pathlib import Path
import re
import tarfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--package', required=True, type=Path)
parser.add_argument('--depends', required=True, type=Path)
parser.add_argument('--output', required=True, type=Path)
parser.add_argument('--current-qt', action='store_true', help='The build that carries its own Qt, as a package that takes the place of linxterm')
args = parser.parse_args()

# The same as install-linux-runtime.sh: loaded at run time, so no linker sees them.
QML_MODULES = [
    'libqt6quickcontrols2-6', 'libqt6svg6', 'qt6-qpa-plugins', 'qt6-wayland',
    'qml6-module-qtquick', 'qml6-module-qtquick-controls', 'qml6-module-qtquick-dialogs',
    'qml6-module-qtquick-templates', 'qml6-module-qtquick-layouts', 'qml6-module-qtquick-window',
    'qml6-module-qtqml', 'qml6-module-qtqml-workerscript',
]
# What apt manages instead, and the user-install helpers that do not belong in a system package.
LEFT_OUT = {'Install-LinXTerm.sh', 'install-runtime.sh', 'start-linxterm.sh', 'LinXTerm-Launcher',
            'LinXTerm-MCP-Launcher', 'Uninstall-LinXTerm', 'DEB-DEPENDS.txt'}
EXECUTABLE = {'LinXTerm', 'LinXTerm-MCP', 'linxterm-smb', 'qt/libexec/QtWebEngineProcess'}

package = args.package.resolve()
version = (package / 'VERSION').read_text(encoding='utf-8').strip()
assert re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?', version), version
deb_version = version.replace('-', '~', 1)
shlibs = args.depends.read_text(encoding='utf-8').strip()


def either_name(dependency):
    """Ubuntu's 64-bit time move renamed libraries with a t64 ending, and 26.04 took some of those
    names back, keeping others: Qt's core library is libqt6core6t64 there and its GUI library
    libqt6gui6. So a dependency on a t64 name also accepts the name without it."""
    name, _, constraint = dependency.partition(' ')
    if not name.endswith('t64'):
        return dependency
    other = name[:-3] + (' ' + constraint if constraint else '')
    return f'{dependency} | {other}'


depends = [either_name(d.strip()) for d in shlibs.split(',') if d.strip()] + ([] if args.current_qt else QML_MODULES)
assert args.current_qt or any(d.startswith('libqt6') for d in depends), 'The dependencies do not name Qt'
assert not args.current_qt or not any(d.startswith('libqt6') for d in depends), 'A build with its own Qt depends on the system Qt'
PACKAGE_NAME = 'linxterm-current-qt' if args.current_qt else 'linxterm'
# Ubuntu lets only programs with a profile use the namespaces Chromium's sandbox needs.
ENGINE_PROFILE = '''abi <abi/4.0>,
include <tunables/global>

profile linxterm-webengine /opt/linxterm/qt/libexec/QtWebEngineProcess flags=(unconfined) {
  userns,
  include if exists <local/linxterm-webengine>
}
'''
POSTINST = '''#!/bin/sh
set -e
if [ "$1" = configure ] && command -v apparmor_parser >/dev/null 2>&1 && [ -d /sys/kernel/security/apparmor ]; then
    apparmor_parser -r -T -W /etc/apparmor.d/linxterm-webengine || true
fi
'''
PRERM = '''#!/bin/sh
set -e
if [ "$1" = remove ] && command -v apparmor_parser >/dev/null 2>&1 && [ -d /sys/kernel/security/apparmor ]; then
    apparmor_parser -R /etc/apparmor.d/linxterm-webengine 2>/dev/null || true
fi
'''
moment = int(time.time())

DESKTOP = '''[Desktop Entry]
Type=Application
Name=LinXTerm
GenericName=Terminal and remote desktop
Comment=Terminals, remote sessions, desktops, files and a browser
Exec=/opt/linxterm/LinXTerm
Icon=linxterm
Terminal=false
Categories=Network;RemoteAccess;System;TerminalEmulator;
Actions=SetUpAiApps;DefaultTheme;

[Desktop Action SetUpAiApps]
Name=Set up AI apps
Exec=/opt/linxterm/LinXTerm --agent-setup

[Desktop Action DefaultTheme]
Name=LinXTerm (default theme)
Exec=/opt/linxterm/LinXTerm --default-theme
'''


def add(archive, name, data=None, mode=0o644, link=None, directory=False):
    entry = tarfile.TarInfo('./' + name)
    entry.mtime = moment
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = 'root'
    if directory:
        entry.type = tarfile.DIRTYPE
        entry.mode = 0o755
        archive.addfile(entry)
    elif link:
        entry.type = tarfile.SYMTYPE
        entry.linkname = link
        entry.mode = 0o777
        archive.addfile(entry)
    else:
        entry.size = len(data)
        entry.mode = mode
        archive.addfile(entry, io.BytesIO(data))


data = io.BytesIO()
sums = []
size = 0
with tarfile.open(fileobj=data, mode='w:gz', format=tarfile.GNU_FORMAT) as archive:
    made = set()

    def folder(name):
        parts = name.split('/')
        for i in range(1, len(parts) + 1):
            path = '/'.join(parts[:i])
            if path not in made:
                made.add(path)
                add(archive, path, directory=True)

    def file(name, content, mode=0o644):
        global size
        folder(name.rsplit('/', 1)[0])
        add(archive, name, content, mode)
        sums.append(f'{hashlib.md5(content).hexdigest()}  {name}')
        size += len(content)

    for path in sorted(package.rglob('*')):
        relative = path.relative_to(package)
        if relative.parts[0] in LEFT_OUT:
            continue
        name = 'opt/linxterm/' + relative.as_posix()
        if path.is_dir():
            folder(name)
        elif path.is_file():
            file(name, path.read_bytes(), 0o755 if relative.as_posix() in EXECUTABLE else 0o644)
    folder('usr/bin')
    add(archive, 'usr/bin/linxterm', link='../../opt/linxterm/LinXTerm')
    add(archive, 'usr/bin/linxterm-mcp', link='../../opt/linxterm/LinXTerm-MCP')
    file('usr/share/applications/linxterm.desktop', DESKTOP.encode())
    if args.current_qt:
        file('etc/apparmor.d/linxterm-webengine', ENGINE_PROFILE.encode())
    file('usr/share/icons/hicolor/scalable/apps/linxterm.svg', (package / 'linxterm.svg').read_bytes())
    notices = '\n\n'.join(p.read_text(encoding='utf-8', errors='replace') for p in sorted((package / 'licenses').glob('*')) if p.is_file())
    # LinXTerm's own licence first, then the notices of what it includes and uses.
    own = next(p for p in (package / 'LICENSE', Path(__file__).resolve().parents[1] / 'LICENSE') if p.is_file()).read_text(encoding='utf-8')
    file('usr/share/doc/linxterm/copyright', ('LinXTerm, by the LinXTerm Project\n\n' + own + '\nThe notices of what LinXTerm includes and uses:\n\n' + notices).encode())

# libaio is what Oracle's client library needs, when a person downloads it for an Oracle session.
relations = ('Provides: linxterm\nConflicts: linxterm\nReplaces: linxterm\nRecommends: tigervnc-standalone-server, libaio1t64 | libaio1\n' if args.current_qt else
             'Recommends: qml6-module-qtwebengine, qml6-module-qtwebchannel, qml6-module-qtpositioning, tigervnc-standalone-server, libaio1t64 | libaio1\n')
control_text = f'''Package: {PACKAGE_NAME}
Version: {deb_version}
Architecture: amd64
Maintainer: LinXTerm Project <18001002+XantorAmnobius@users.noreply.github.com>
Installed-Size: {size // 1024 + 1}
Depends: {', '.join(depends)}
{relations}Section: net
Priority: optional
Description: Terminals, remote sessions, desktops and files in one window
 LinXTerm keeps local and remote terminals, remote desktops and file
 transfers in tabs, with an adapter that AI apps can use when allowed.
'''
control = io.BytesIO()
with tarfile.open(fileobj=control, mode='w:gz', format=tarfile.GNU_FORMAT) as archive:
    add(archive, 'control', control_text.encode())
    add(archive, 'md5sums', ('\n'.join(sums) + '\n').encode())
    if args.current_qt:
        add(archive, 'postinst', POSTINST.encode(), 0o755)
        add(archive, 'prerm', PRERM.encode(), 0o755)


def member(name, content):
    header = f'{name:<16}{moment:<12}{0:<6}{0:<6}{"100644":<8}{len(content):<10}`\n'.encode()
    assert len(header) == 60
    return header + content + (b'\n' if len(content) % 2 else b'')


args.output.write_bytes(b'!<arch>\n' + member('debian-binary', b'2.0\n') + member('control.tar.gz', control.getvalue()) + member('data.tar.gz', data.getvalue()))
print(f'{args.output} {deb_version} {len(depends)} dependencies')
