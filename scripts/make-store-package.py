#!/usr/bin/env python3
"""Makes the Microsoft Store package (MSIX) from a finished Windows package.

    make-store-package.py PACKAGE OUTPUT.msix [--layout DIR]
        --name NAME --publisher "CN=…" --publisher-name "…"     as Partner Center gives them

PACKAGE is the folder that package-windows.ps1 made. Nothing is signed or sent: the Store signs what is uploaded there.
Without the three names the package gets names for trying it out, beside any other LinXTerm. To try it on a computer in
Developer Mode, keep the layout and register it:

    Add-AppxPackage -Register LAYOUT\\AppxManifest.xml

LinXTerm finds out by itself that it runs from such a package (crates/core/src/store_app.rs)."""
import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.sax.saxutils import quoteattr

ROOT = Path(__file__).resolve().parents[1]
# The Store installs, updates and removes the app, so nothing of that comes along. The browser engine is a package of its own.
LEFT_OUT = {'Install-LinXTerm.ps1', 'Uninstall-LinXTerm.exe', 'LinXTerm-Launcher.exe', 'LinXTerm-MCP-Launcher.exe', 'browser'}
NEEDED = ('LinXTerm.exe', 'LinXTerm-MCP.exe', 'linxterm-files.exe', 'linxterm-smb.exe', 'VERSION')
TRIAL = ('LinXTerm.StoreTrial', 'CN=LinXTerm Store Trial', 'LinXTerm trial')


def tool(name):
    """The newest of Windows' packaging tools on this computer."""
    kits = Path(os.environ.get('ProgramFiles(x86)', 'C:/Program Files (x86)')) / 'Windows Kits/10/bin'
    found = sorted(kits.glob(f'10.*/x64/{name}.exe'), key=lambda p: [int(n) for n in p.parts[-3].split('.')])
    return found[-1] if found else sys.exit(f'{name}.exe was not found: install the Windows SDK.')


def run(*command, cwd=None):
    done = subprocess.run([str(c) for c in command], cwd=cwd, capture_output=True, text=True, errors='replace')
    if done.returncode:
        sys.exit(f'{Path(str(command[0])).name} failed:\n' + '\n'.join((done.stdout + done.stderr).splitlines()[-12:]))
    return done.stdout


def number(version):
    """The Store's version: three numbers of LinXTerm's own and a zero, which is the Store's to change."""
    parts = re.match(r'(\d+)\.(\d+)\.(\d+)(?:-candidate(\d+))?$', version)
    if not parts:
        sys.exit(f'{version} is no version for the Store: it wants three numbers.')
    major, minor, patch, candidate = parts.groups()
    return f'{major}.{minor}.{candidate or patch}.0'


def manifest(name, publisher, publisher_name, version, shown):
    full = 'EntryPoint="Windows.FullTrustApplication"'

    def alias(program):
        return (f'<uap3:Extension Category="windows.appExecutionAlias" Executable="{program}" {full}>'
                f'<uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="{program}"/></uap3:AppExecutionAlias></uap3:Extension>')

    def visual(title, description, more=''):
        return (f'<uap:VisualElements DisplayName={quoteattr(title)} Description={quoteattr(description)} BackgroundColor="transparent" '
                f'Square150x150Logo="Assets\\Square150x150Logo.png" Square44x44Logo="Assets\\Square44x44Logo.png"{more}/>')
    return f'''<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
  xmlns:uap11="http://schemas.microsoft.com/appx/manifest/uap/windows10/11"
  xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
  xmlns:desktop4="http://schemas.microsoft.com/appx/manifest/desktop/windows10/4"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap3 uap11 desktop desktop4 rescap">
  <Identity Name={quoteattr(name)} Publisher={quoteattr(publisher)} Version="{version}" ProcessorArchitecture="x64"/>
  <Properties>
    <DisplayName>{shown}</DisplayName>
    <PublisherDisplayName>{publisher_name}</PublisherDisplayName>
    <Logo>Assets\\StoreLogo.png</Logo>
  </Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.22000.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
  <Resources><Resource Language="en-us"/></Resources>
  <Applications>
    <Application Id="LinXTerm" Executable="LinXTerm.exe" {full} desktop4:SupportsMultipleInstances="true">
      {visual(shown, 'Terminals, remote desktops, files, databases and VPNs in one window')}
      <Extensions>
        {alias('LinXTerm.exe')}
        <!-- Off until the person switches on polling reports while LinXTerm is closed. -->
        <desktop:Extension Category="windows.startupTask" Executable="LinXTerm.exe" {full} uap11:Parameters="--reports-service">
          <desktop:StartupTask TaskId="LinXTermReports" Enabled="false" DisplayName="LinXTerm scheduled reports"/>
        </desktop:Extension>
      </Extensions>
    </Application>
    <!-- The program AI apps start. It has no entry in the Start menu. -->
    <Application Id="LinXTermMCP" Executable="LinXTerm-MCP.exe" {full} desktop4:Subsystem="console" desktop4:SupportsMultipleInstances="true">
      {visual(shown + ' for AI agents', 'The program AI apps start to work with LinXTerm', ' AppListEntry="none"')}
      <Extensions>{alias('LinXTerm-MCP.exe')}</Extensions>
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust"/></Capabilities>
</Package>
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('package', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--layout', type=Path, help='keep the files of the package here')
    parser.add_argument('--name')
    parser.add_argument('--publisher')
    parser.add_argument('--publisher-name')
    a = parser.parse_args()
    given = (a.name, a.publisher, a.publisher_name)
    if any(given) and not all(given):
        sys.exit('Give all three names from Partner Center, or none.')
    missing = [n for n in NEEDED if not (a.package / n).is_file()]
    if missing:
        sys.exit(f'{a.package} is no finished Windows package: it has no {", ".join(missing)}.')
    if a.output.exists() or (a.layout and a.layout.exists()):
        sys.exit('The output or the layout is there already: remove it first.')
    version = number((a.package / 'VERSION').read_text(encoding='utf-8').strip())
    if all(given) and version.startswith('0.'):
        sys.exit(f'The Store refuses {version}: the first number of a version there cannot be 0.')
    with tempfile.TemporaryDirectory(dir=a.output.resolve().parent) as work:
        layout = (a.layout or Path(work) / 'layout').resolve()
        shutil.copytree(a.package, layout, ignore=lambda folder, names: LEFT_OUT & set(names) if Path(folder) == a.package else set())
        shutil.copytree(ROOT / 'crates/desktop/assets/store', layout / 'Assets')
        # For the shortcuts to sessions that people make.
        shutil.copy(ROOT / 'crates/desktop/assets/linxterm.ico', layout / 'Assets')
        (layout / 'AppxManifest.xml').write_text(
            manifest(*(given if all(given) else TRIAL), version, 'LinXTerm' if all(given) else 'LinXTerm trial'), encoding='utf-8')
        # Which picture is for which scale and size.
        config = Path(work) / 'priconfig.xml'
        run(tool('makepri'), 'createconfig', '/cf', config, '/dq', 'en-us', '/o')
        # One file for all scales: the package is not split into parts.
        config.write_text(re.sub(r'<packaging>.*?</packaging>', '', config.read_text(encoding='utf-8'), flags=re.S), encoding='utf-8')
        pictures = Path(work) / 'pictures'
        shutil.copytree(layout / 'Assets', pictures / 'Assets')
        shutil.copy(layout / 'AppxManifest.xml', pictures)
        run(tool('makepri'), 'new', '/pr', pictures, '/cf', config, '/mn', pictures / 'AppxManifest.xml', '/of', layout / 'resources.pri', '/o')
        run(tool('makeappx'), 'pack', '/d', layout, '/p', a.output, '/o')
    print(f'{a.output}: {a.output.stat().st_size / 2**20:.0f} MB, version {version}{"" if all(given) else ", with names for a trial"}')


if __name__ == '__main__':
    main()
