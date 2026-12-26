#!/usr/bin/env bash
# Makes the Ubuntu 24.04 build that carries a current Qt and browser engine, from the standard
# package and a program built against that Qt.
#   package-linux-current-qt.sh STANDARD_PACKAGE DESTINATION QT_DIR PROGRAM
set -euo pipefail
standard=$1 destination=$2 qt=$3 program=$4
[[ -f "$program" && -x "$qt/libexec/QtWebEngineProcess" && -f "$standard/DEB-DEPENDS.txt" ]] || { echo 'Missing the program, Qt or the standard package.' >&2; exit 1; }
if [[ -e "$destination" ]]; then echo "Destination already exists: $destination" >&2; exit 1; fi
version=$("$qt/bin/qmake" -query QT_VERSION)
cp -R "$standard" "$destination"
cp "$program" "$destination/LinXTerm"
chmod +x "$destination/LinXTerm"
# Qt looks for this beside the program, and everything it loads is found from it.
printf '[Paths]\nPrefix=qt\n' > "$destination/qt.conf"
printf '%s\n' "$version" > "$destination/QT-VERSION"
bundle=$destination/qt
mkdir -p "$bundle/lib" "$bundle/plugins" "$bundle/libexec" "$bundle/translations/qtwebengine_locales"
for kind in platforms platforminputcontexts imageformats iconengines xcbglintegrations tls networkinformation wayland-decoration-client wayland-graphics-integration-client wayland-shell-integration; do
    if [[ -d "$qt/plugins/$kind" ]]; then cp -R "$qt/plugins/$kind" "$bundle/plugins/"; fi
done
cp -R "$qt/qml" "$bundle/qml"
cp -R "$qt/resources" "$bundle/resources"
cp "$qt/libexec/QtWebEngineProcess" "$bundle/libexec/"
for locale in en-US.pak en-GB.pak; do cp "$qt/translations/qtwebengine_locales/$locale" "$bundle/translations/qtwebengine_locales/"; done
find "$bundle/qml" \( -name '*.a' -o -name '*.prl' -o -name '*.debug' \) -type f -delete
# LinXTerm's hook on the engine's requests, built against this Qt: through it LinXTerm applies the
# blocking rules of extensions, which the engine itself does not.
hook_target=${CARGO_TARGET_DIR:-$(dirname "$0")/../target}/browser-hook
QMAKE="$qt/bin/qmake" cargo build --release --quiet --locked --manifest-path "$(dirname "$0")/../crates/browser-hook/Cargo.toml" --target-dir "$hook_target"
cp "$hook_target/release/liblinxterm_browser_hook.so" "$bundle/lib/"
programs() { echo "$destination/LinXTerm"; echo "$bundle/libexec/QtWebEngineProcess"; echo "$bundle/lib/liblinxterm_browser_hook.so"; find "$bundle/plugins" "$bundle/qml" -name '*.so' -type f; }
# Whatever those load from this Qt comes along, under the name it is asked for.
programs | while read -r file; do LD_LIBRARY_PATH=$qt/lib ldd "$file" | awk -v q="$qt/lib/" 'index($3,q)==1{print $3}'; done | sort -u | while read -r library; do
    cp -L "$library" "$bundle/lib/"
done
missing=$(programs | while read -r file; do ldd "$file" | grep 'not found' || true; done | sort -u)
[[ -z "$missing" ]] || { echo "Not found from the package: $missing" >&2; exit 1; }
# What the .deb needs from the system: the standard list without Qt, and whatever this Qt uses.
# Only what these files link to directly: anything further is that package's own dependency.
packages() {
    { programs; find "$bundle/lib" -type f; } | while read -r file; do objdump -p "$file" | awk '$1=="NEEDED"{print $2}'; done | sort -u | while read -r needed; do
        [[ -e "$bundle/lib/$needed" ]] && continue
        # Reads everything: stopping early would kill ldconfig with a broken pipe, which ends this script.
        library=$(ldconfig -p | awk -v n="$needed" '$1==n && /x86-64/ && !found {print $NF; found=1}')
        [[ -n "$library" ]] || continue
        real=$(realpath "$library")
        dpkg -S "$real" 2>/dev/null || dpkg -S "${real#/usr}" 2>/dev/null || true
    done | cut -d: -f1 | sort -u
}
{ tr ',' '\n' < "$standard/DEB-DEPENDS.txt" | sed 's/^ *//;s/ *$//' | grep -v '^libqt6' | grep -v '^$' ; packages | grep -v '^libqt6' ; } | awk '{name=$1} !seen[name]++' | paste -sd, | sed 's/,/, /g' > "$destination/DEB-DEPENDS.txt"
mkdir -p "$destination/licenses"
series=${version%.*}
engine=$(sed -n 's/.*\.VERSION = //p' "$qt/mkspecs/modules/qt_lib_webenginecore.pri")
# From Qt 6.12 the engine has versions, and source archives, of its own.
[ "$engine" = "$version" ] || engine_source="https://download.qt.io/archive/qtwebengine/${engine%.*}/$engine/"
cat > "$destination/licenses/Qt-current-README.txt" <<NOTE
This build of LinXTerm carries unmodified Qt $version in its qt folder, dynamically linked, with Qt WebEngine $engine.
Qt is Copyright The Qt Company Ltd. and other contributors, and is licensed under the LGPLv3 or GPLv3.
Qt WebEngine contains Chromium and the third-party code Chromium uses, under their own licenses.
The notices for that code, and the corresponding source, are in the Qt source archives:
https://download.qt.io/archive/qt/$series/$version/${engine_source:+
$engine_source}
The libraries in the qt folder can be replaced with compatible builds of the same Qt version.
NOTE
echo "Ubuntu 24.04 build with Qt $version staged at $destination, $(du -sh "$destination" | cut -f1)"
