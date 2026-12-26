#!/usr/bin/env bash
# Makes LinXTerm's AppImage, one file that runs on most x86-64 Linux systems without installing,
# from the build that carries its own Qt and browser engine.
#   package-appimage.sh CURRENT_QT_PACKAGE OUTPUT.AppImage APPIMAGETOOL RUNTIME
# APPIMAGETOOL and RUNTIME are AppImage's own tool and startup program, fetched once by the person
# building, at a pinned release, and checked against the digests AppImage publishes for them.
# Nothing is fetched here.
set -euo pipefail
package=$1 output=$2 tool=$3 runtime=$4
[[ -x "$package/LinXTerm" && -f "$package/qt.conf" ]] || { echo 'Give the build that carries its own Qt.' >&2; exit 1; }
[[ -f "$tool" && -f "$runtime" ]] || { echo 'appimagetool and its runtime are needed.' >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/LinXTerm.AppDir
cp -R "$package" "$app"
rm -f "$app/DEB-DEPENDS.txt"
mkdir -p "$app/usr/lib"
# Libraries the system is expected to have, as AppImage's own exclude list has them: the C library
# and its parts, the graphics drivers' entry points, and the display and sound servers' clients.
# Everything else the programs load from the system comes along, so that they run where it is not
# installed, as FreeRDP is not on most systems.
system_library() {
    case "$1" in
        ld-linux*|libc.so*|libm.so*|libdl.so*|libpthread.so*|librt.so*|libresolv.so*|libutil.so*|libanl.so*|libnsl.so*|libBrokenLocale.so*|libmvec.so*) return 0;;
        libGL.so*|libGLX*|libGLdispatch*|libEGL.so*|libOpenGL.so*|libgbm.so*|libdrm.so*|libvulkan.so*) return 0;;
        libX11.so*|libX11-xcb.so*|libxcb*.so*|libXext.so*|libXau.so*|libXdmcp.so*|libxkbcommon*.so*|libwayland-*.so*) return 0;;
        libasound.so*|libpulse*.so*|libjack.so*|libpipewire*.so*) return 0;;
        libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libexpat.so*|libz.so*|libgcc_s.so*|libstdc++.so*) return 0;;
        libdbus-1.so*|libsystemd.so*|libudev.so*|libuuid.so*|libcom_err.so*|libgpg-error.so*) return 0;;
    esac
    return 1
}
programs() { echo "$app/LinXTerm"; echo "$app/LinXTerm-MCP"; echo "$app/qt/libexec/QtWebEngineProcess"; find "$app/qt/lib" "$app/qt/plugins" "$app/qt/qml" -name '*.so*' -type f; [[ -x "$app/linxterm-smb" ]] && echo "$app/linxterm-smb"; true; }
# Repeated until nothing new comes: a library brought in can need others in turn.
for round in 1 2 3 4; do
    added=0
    while read -r library; do
        base=$(basename "$library")
        system_library "$base" && continue
        [[ -e "$app/usr/lib/$base" || -e "$app/qt/lib/$base" ]] && continue
        cp -L "$library" "$app/usr/lib/$base"
        added=1
    done < <({ programs; find "$app/usr/lib" -name '*.so*' -type f; } | while read -r file; do LD_LIBRARY_PATH="$app/qt/lib:$app/usr/lib" ldd "$file" 2>/dev/null | awk '$3 ~ /^\// {print $3}'; done | sort -u | grep -v "^$app/")
    [[ $added = 1 ]] || break
done
missing=$({ programs; find "$app/usr/lib" -name '*.so*' -type f; } | while read -r file; do LD_LIBRARY_PATH="$app/qt/lib:$app/usr/lib" ldd "$file" 2>/dev/null | grep 'not found' || true; done | sort -u)
[[ -z "$missing" ]] || { echo "Not found: $missing" >&2; exit 1; }
# They go beside Qt's own, where the programs look for them by themselves. A search path in the
# environment would reach every program started in a terminal too, and the system's ssh then loads
# this AppImage's older OpenSSL and stops (seen on Kubuntu 26.04).
brought=$(ls "$app/usr/lib" | wc -l)
mv "$app/usr/lib/"* "$app/qt/lib/"
rmdir "$app/usr/lib" "$app/usr"
python3 - "$app/LinXTerm" "$app/qt/libexec/QtWebEngineProcess" <<'SEARCH'
# Makes each program's library folder count for the libraries its libraries need in turn:
# DT_RUNPATH (29) serves a program's own, DT_RPATH (15) those as well. Only the entry's kind changes.
import struct, sys
for name in sys.argv[1:]:
    with open(name, 'r+b') as file:
        data = file.read()
        assert data[:6] == b'\x7fELF\x02\x01', name + ' is not a 64-bit Linux program'
        start, = struct.unpack_from('<Q', data, 32)
        size, count = struct.unpack_from('<HH', data, 54)
        changed = 0
        for n in range(count):
            kind, _, offset, _, _, length = struct.unpack_from('<IIQQQQ', data, start + n * size)
            if kind != 2:
                continue
            for entry in range(offset, offset + length, 16):
                tag, = struct.unpack_from('<q', data, entry)
                if tag == 0:
                    break
                assert tag != 15, name + ' already has an older kind of library folder'
                if tag == 29:
                    file.seek(entry)
                    file.write(struct.pack('<q', 15))
                    changed += 1
        assert changed == 1, name + ' names no library folder of its own'
SEARCH
for program in "$app/LinXTerm" "$app/qt/libexec/QtWebEngineProcess"; do
    while read -r name found; do
        system_library "$name" && continue
        [[ "$found" == "$app/"* ]] || { echo "$(basename "$program") takes $name from ${found:-nowhere}" >&2; exit 1; }
    done < <(env -u LD_LIBRARY_PATH ldd "$program" | awk '$2 == "=>" {print $1, ($3 ~ /^\// ? $3 : "")}' | while read -r name found; do echo "$name ${found:+$(readlink -f "$found")}"; done)
done
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
# Starts LinXTerm from inside its AppImage. Its programs find the libraries beside them by themselves.
here=$(dirname "$(readlink -f "$0")")
# Tells LinXTerm it runs from an AppImage, whose own folder changes at every start.
export LINXTERM_APPIMAGE="${APPIMAGE:-}"
exec "$here/LinXTerm" "$@"
RUN
chmod +x "$app/AppRun"
cat > "$app/linxterm.desktop" <<'ENTRY'
[Desktop Entry]
Type=Application
Name=LinXTerm
GenericName=Terminal and remote desktop
Comment=Terminals, SSH, RDP, VNC and files
Exec=LinXTerm
Icon=linxterm
Terminal=false
Categories=Network;System;TerminalEmulator;
StartupWMClass=LinXTerm
ENTRY
[[ -f "$app/linxterm.svg" ]] || { echo 'The package has no icon.' >&2; exit 1; }
ln -sf linxterm.svg "$app/.DirIcon"
rm -f "$output"
# appimagetool is itself an AppImage: unpacked to run, so that no FUSE is needed to build.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tool" --no-appstream --runtime-file "$runtime" "$app" "$output" > "$work/tool.log" 2>&1 || { cat "$work/tool.log" >&2; exit 1; }
chmod +x "$output"
echo "AppImage at $output, $(du -h "$output" | cut -f1), $brought libraries brought along"
