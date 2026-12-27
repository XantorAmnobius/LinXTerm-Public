#!/bin/bash
# Builds LinXTerm for a Mac with Apple silicon, and makes LinXTerm.app and a disk image of it.
#   scripts/package-macos.sh <folder>
# Needs Rust, Apple's command line tools, and:
#   QMAKE                       the qmake of a Qt for macOS with Qt WebEngine
#   LINXTERM_FREERDP_DIR        what scripts/build-freerdp-macos.sh made
#   LINXTERM_QT_LICENSES        the licence texts of that Qt, as an earlier package has them in licenses/qt-<version>
#   LINXTERM_FILES_HELPER_EXE   the Windows build of linxterm-files.exe, for file panels of remote desktops
# The app is signed for this computer only ("ad hoc"), unless LINXTERM_SIGN_IDENTITY names a certificate. macOS
# opens such an app where it was built; on another Mac a person has to allow it first.
set -euo pipefail
[ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] || { echo "This is for a Mac with Apple silicon." >&2; exit 2; }
[ $# = 1 ] || { sed -n 2,10p "$0" >&2; exit 2; }
project=$(cd "$(dirname "$0")/.." && pwd)
: "${QMAKE:?}" "${LINXTERM_FREERDP_DIR:?}" "${LINXTERM_QT_LICENSES:?}" "${LINXTERM_FILES_HELPER_EXE:?}"
qt=$("$QMAKE" -query QT_INSTALL_PREFIX); qt_version=$("$QMAKE" -query QT_VERSION)
target=${CARGO_TARGET_DIR:-$project/target}; identity=${LINXTERM_SIGN_IDENTITY:--}
[ -d "$qt/lib/QtWebEngineCore.framework" ] || { echo "The Qt at $qt has no Qt WebEngine." >&2; exit 2; }
[ -f "$LINXTERM_FILES_HELPER_EXE" ] && [ -d "$LINXTERM_QT_LICENSES" ] || { echo "The Windows file helper or Qt's licence texts are missing." >&2; exit 2; }
mkdir -p "$1"; out=$(cd "$1" && pwd); app=$out/LinXTerm.app; log=$out/package.log; : > "$log"
[ ! -e "$app" ] || { echo "$app exists already; move it away first." >&2; exit 2; }
# One place holds the version, for every system's package.
version=$(tr -d '[:space:]' < "$project/scripts/version.txt")
case $version in [0-9]*.[0-9]*) ;; *) echo "The version could not be read." >&2; exit 1;; esac
step() {
    local say=$1 begun=$SECONDS; shift
    printf '%s... ' "$say"
    "$@" >> "$log" 2>&1 || { echo failed; tail -20 "$log" >&2; exit 1; }
    echo "done, $((SECONDS-begun)) s"
}

# The oldest macOS that this Qt supports: 13 for Qt 6.11, 14.4 for 6.12. Not stripped: macOS 27 refuses to load the
# libraries that Rust's own strip leaves when they are made for an older macOS ("mis-aligned LINKEDIT string pool").
oldest=$(sed -n 's/^ *set(QT_SUPPORTED_MIN_MACOS_VERSION "\([0-9.]*\)").*/\1/p' "$qt/lib/cmake/Qt6/Qt6ConfigExtras.cmake" | head -1)
[ -n "$oldest" ] || { echo "The Qt at $qt does not say which macOS it needs." >&2; exit 1; }
case $oldest in *.*) ;; *) oldest=$oldest.0;; esac
export MACOSX_DEPLOYMENT_TARGET=$oldest CARGO_PROFILE_RELEASE_STRIP=none CARGO_TARGET_DIR=$target
# Compilers write the paths of what they build into programs, and a path in a home folder names its account. The
# linker adds those of every object file, for debuggers: -S leaves them out and keeps the names of functions.
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$HOME=/build -Clink-arg=-Wl,-S"
export CFLAGS="${CFLAGS:+$CFLAGS }-ffile-prefix-map=$HOME=/build" CXXFLAGS="${CXXFLAGS:+$CXXFLAGS }-ffile-prefix-map=$HOME=/build"
cd "$project"
step "Building LinXTerm" cargo build --release --locked -p linxterm -p linxterm-cli
step "Building the file share helper" cargo build --release --locked --manifest-path crates/smb-bridge/Cargo.toml --target-dir "$target/smb-bridge"
step "Building the browser hook" cargo build --release --locked --manifest-path crates/browser-hook/Cargo.toml --target-dir "$target/browser-hook"

work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
stage=$work/LinXTerm.app; contents=$stage/Contents; resources=$contents/Resources
mkdir -p "$contents/MacOS" "$contents/Frameworks" "$contents/PlugIns/platforms" "$resources/licenses"
cp "$target/release/linxterm" "$contents/MacOS/LinXTerm"
cp "$target/release/linxterm-cli" "$contents/MacOS/LinXTerm-MCP"
cp "$target/smb-bridge/release/linxterm-smb" "$contents/MacOS/linxterm-smb"
cp "$target/browser-hook/release/liblinxterm_browser_hook.dylib" "$contents/Frameworks/"
# Lets checks run the app with no screen, as the other packages do.
cp "$qt/plugins/platforms/libqoffscreen.dylib" "$contents/PlugIns/platforms/"
cp "$project/crates/desktop/assets/linxterm.icns" "$resources/"
cp "$LINXTERM_FILES_HELPER_EXE" "$resources/linxterm-files.exe"
cp "$project/LICENSE" "$project/CHANGELOG.md" "$resources/"
printf '%s\n' "$version" > "$resources/VERSION"
printf 'APPL????' > "$contents/PkgInfo"
# A version for the public has no candidate number, and is its own build number.
candidate=${version##*-candidate}; release=${version%%-*}
# What macOS shows when a program asks for one of these, or when something started in one of LinXTerm's
# terminals does: macOS counts that as LinXTerm asking, and ends it where no text is given.
uses() { printf '    <key>NS%sUsageDescription</key>\n    <string>%s</string>\n' "$1" "$2"; }
asks() { uses "$1" "A program in one of LinXTerm's terminals asks for $2."; }
{
cat <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>LinXTerm</string>
    <key>CFBundleIconFile</key>
    <string>linxterm</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.xantoramnobius.linxterm</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>LinXTerm</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$release</string>
    <key>CFBundleVersion</key>
    <string>$candidate</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>LSArchitecturePriority</key>
    <array>
        <string>arm64</string>
    </array>
    <key>LSMinimumSystemVersion</key>
    <string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSHumanReadableCopyright</key>
    <string>Copyright © 2026 Xantor Amnobius. MIT License.</string>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
PLIST
uses LocalNetwork "LinXTerm connects to the computers on your network that you choose."
uses Microphone "LinXTerm sends your microphone to a remote desktop when you switch that on for it. A program in one of its terminals can ask as well."
asks Camera "the camera"
asks AppleEvents "control of another app"
asks DesktopFolder "files on your desktop"
asks DocumentsFolder "files in your Documents folder"
asks DownloadsFolder "files in your Downloads folder"
asks RemovableVolumes "files on a removable disk"
asks NetworkVolumes "files on a network disk"
asks Contacts "your contacts"
asks CalendarsFullAccess "your calendar"
asks RemindersFullAccess "your reminders"
asks PhotoLibrary "your photos"
asks Bluetooth "Bluetooth"
printf '</dict>\n</plist>\n'
} > "$contents/Info.plist"
plutil -lint "$contents/Info.plist" >> "$log"

step "Putting Qt $qt_version and FreeRDP inside" "$qt/bin/macdeployqt" "$stage" -no-strip -no-codesign \
    -qmldir="$project/crates/desktop/qml" -qmldir="$project/crates/desktop/qml-browser" \
    -executable="$contents/MacOS/LinXTerm-MCP" -executable="$contents/MacOS/linxterm-smb" \
    -executable="$contents/Frameworks/liblinxterm_browser_hook.dylib" -libpath="$LINXTERM_FREERDP_DIR/lib"

# LinXTerm talks to databases itself, and gives no web page a position. Qt's plugins for both name libraries
# that are not here.
rm -rf "$contents/PlugIns/sqldrivers" "$contents/PlugIns/position"
install_name_tool -id @rpath/liblinxterm_browser_hook.dylib "$contents/Frameworks/liblinxterm_browser_hook.dylib" 2>> "$log"

# macdeployqt goes on when a program has no room for its new library folders, and says so only in its log.
! grep -q "larger updated load commands do not fit" "$log" || { echo "A program has no room for the folders of its libraries." >&2; exit 1; }
programs() { find "$1" -type f -print0 | xargs -0 file -h | awk '{i=index($0,":"); if (substr($0,i+1) ~ /^[ \t]*Mach-O/) print substr($0,1,i-1)}' | sed 's/ (for architecture [^)]*)$//' | sort -u; }
# Only libraries of the system and of the app itself may be named, and no folder of this computer.
programs "$stage" > "$work/programs"
while read -r file; do
    otool -l "$file" | awk '$1=="cmd"{c=$2} c=="LC_RPATH" && $1=="path"{print $2}' | sort -u | while read -r place; do
        case $place in /*) install_name_tool -delete_rpath "$place" "$file" 2>> "$log";; esac
    done
done < "$work/programs"
otool -l "$contents/MacOS/LinXTerm" | grep -q 'path @executable_path/../Frameworks ' || install_name_tool -add_rpath @executable_path/../Frameworks "$contents/MacOS/LinXTerm" 2>> "$log"
# Qt comes for Intel as well, which doubles its size.
step "Leaving out the Intel half" ditto --arch arm64 "$stage" "$work/thin.app"
stage=$work/thin.app; contents=$stage/Contents; resources=$contents/Resources
programs "$stage" > "$work/programs"
bad=$(while read -r file; do
    otool -L "$file" | sed 1d | awk '{print $1}' | grep -vE '^(/usr/lib/|/System/Library/|@rpath/|@executable_path/|@loader_path/)' | sed "s|^|${file#"$stage/"}: |" || true
    [ "$(lipo -archs "$file")" = arm64 ] || echo "${file#"$stage/"}: $(lipo -archs "$file")"
done < "$work/programs")
[ -z "$bad" ] || { echo "Still tied to this computer:" >&2; echo "$bad" >&2; exit 1; }
# Every library that is named with @rpath or @executable_path must be there.
missing=$(while read -r file; do otool -L "$file" | sed 1d | awk '{print $1}' | sed -n 's#^@[a-z_]*path/\(\.\./Frameworks/\)*##p'; done < "$work/programs" | sort -u | while read -r name; do
    [ -e "$contents/Frameworks/$name" ] || find "$contents" -name "$(basename "$name")" | grep -q . || echo "$name"
done)
[ -z "$missing" ] || { echo "Not in the app: $missing" >&2; exit 1; }

mkdir "$resources/licenses/qt-$qt_version"
find "$LINXTERM_QT_LICENSES" -maxdepth 1 -type f -exec cp {} "$resources/licenses/qt-$qt_version/" \;
cp -R "$qt/sbom" "$resources/licenses/qt-$qt_version/sbom"
cp -R "$LINXTERM_FREERDP_DIR/licenses" "$resources/licenses/freerdp"
cp "$LINXTERM_FREERDP_DIR/VERSIONS.txt" "$resources/licenses/freerdp/"
engine=$(sed -n 's/.*\.VERSION = //p' "$qt/mkspecs/modules/qt_lib_webenginecore.pri")
# From Qt 6.12 the engine has versions, and source archives, of its own.
[ "$engine" = "$qt_version" ] || engine_source="https://download.qt.io/archive/qtwebengine/${engine%.*}/$engine/"
cat > "$resources/licenses/README.txt" <<NOTE
LinXTerm $version carries unmodified Qt $qt_version, with Qt WebEngine $engine, and FreeRDP and OpenSSL, all dynamically linked,
in Contents/Frameworks. They can be replaced with compatible builds of the same versions.
Qt is Copyright The Qt Company Ltd. and other contributors, and is licensed under the LGPLv3 or GPLv3.
Qt WebEngine contains Chromium and the third-party code Chromium uses, under their own licenses.
The notices for that code, and the corresponding source, are in the Qt source archives:
https://download.qt.io/archive/qt/${qt_version%.*}/$qt_version/${engine_source:+
$engine_source}
The versions and sources of FreeRDP and OpenSSL are in freerdp/VERSIONS.txt.
Rust dependency notices are under rust/. The dependency index includes build-time crates.
This package does not restrict reverse engineering for debugging modifications to these libraries.
NOTE
step "Gathering the notices" /usr/bin/python3 scripts/add-notices.py "$resources" "${CARGO_HOME:-$HOME/.cargo}/registry/src" "$project"

named=$(LC_ALL=C grep -rlaF -- "$HOME/" "$stage" || true)
[ -z "$named" ] || { echo "The home folder of this account is named in:" >&2; echo "$named" >&2; exit 1; }
# From the inside out: each signature covers those within it.
extra=(); [ "$identity" = - ] || extra=(--options runtime --timestamp)
sign() { codesign --force --sign "$identity" ${extra[@]+"${extra[@]}"} "$@"; }
sign_all() {
    grep -v '\.framework/' "$work/programs" | grep -v '/Contents/MacOS/LinXTerm$' | while read -r file; do sign "$file" || return 1; done
    local engine=$contents/Frameworks/QtWebEngineCore.framework/Versions/A/Helpers/QtWebEngineProcess.app
    local rights=$engine/Contents/Resources/QtWebEngineProcess.entitlements
    if [ "$identity" != - ] && [ -f "$rights" ]; then sign --entitlements "$rights" "$engine"; else sign "$engine"; fi || return 1
    for framework in "$contents"/Frameworks/*.framework; do sign "$framework" || return 1; done
    sign "$stage" && codesign --verify --deep --strict "$stage"
}
step "Signing" sign_all
mv "$stage" "$app"
image=$out/LinXTerm-$version-macos-arm64.dmg
mkdir "$work/image"; cp -Rc "$app" "$work/image/"; ln -s /Applications "$work/image/Applications"
rm -f "$image"
step "Making the disk image" hdiutil create -volname LinXTerm -srcfolder "$work/image" -format ULMO "$image"
echo "$app, $(du -sh "$app" | cut -f1); $(basename "$image"), $(du -h "$image" | cut -f1)"
