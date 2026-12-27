#!/bin/bash
# Builds FreeRDP and the OpenSSL it needs for LinXTerm on macOS (Apple silicon), into a folder of its own.
#   scripts/build-freerdp-macos.sh <folder>
# Afterwards LINXTERM_FREERDP_DIR=<folder>/out builds LinXTerm with remote desktops. Nothing is installed
# in the system. Needs only Apple's command line tools: CMake is fetched into the folder too.
set -euo pipefail
[ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] || { echo "This is for a Mac with Apple silicon." >&2; exit 2; }
[ $# = 1 ] || { sed -n 2,5p "$0" >&2; exit 2; }
mkdir -p "$1"; root=$(cd "$1" && pwd); out=$root/out; log=$root/build.log
jobs=${LINXTERM_BUILD_JOBS:-$(sysctl -n hw.ncpu)}
# The oldest macOS that any Qt LinXTerm has been built with supports; package-macos.sh reads the present one's.
export MACOSX_DEPLOYMENT_TARGET=13.0

cmake_version=4.5.2 openssl_version=3.5.10 freerdp_version=3.35.0
fetch() { # name, address, SHA-256
    local file=$root/downloads/$1
    mkdir -p "$root/downloads"
    [ -f "$file" ] || { curl -fsSL --proto '=https' -o "$file.part" "$2" && mv "$file.part" "$file"; }
    [ "$(shasum -a 256 "$file" | cut -d' ' -f1)" = "$3" ] || { echo "$file is not the file it should be; remove it and try again." >&2; exit 1; }
}
fetch "cmake-$cmake_version.tar.gz" "https://github.com/Kitware/CMake/releases/download/v$cmake_version/cmake-$cmake_version-macos-universal.tar.gz" \
    55d0cc30ab949dfa074a84cce5b90b45554ed035e032cd6470bc8dae09e86778
fetch "openssl-$openssl_version.tar.gz" "https://github.com/openssl/openssl/releases/download/openssl-$openssl_version/openssl-$openssl_version.tar.gz" \
    809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
fetch "freerdp-$freerdp_version.tar.gz" "https://github.com/FreeRDP/FreeRDP/releases/download/$freerdp_version/freerdp-$freerdp_version.tar.gz" \
    573106e98d0a5cc74d7321ac0966bc0a73a5e02f2c0acca72a2de30fbe39acb8

# Every folder made here is emptied first, so that a second run starts as the first one did.
rm -rf "$root/tools" "$root/src" "$root/freerdp-build" "$root/stage" "$out"
mkdir -p "$root/tools" "$root/src" "$out"
for one in "tools cmake-$cmake_version" "src openssl-$openssl_version" "src freerdp-$freerdp_version"; do
    tar -xzf "$root/downloads/${one#* }.tar.gz" -C "$root/${one%% *}"
done
cmake=$(echo "$root"/tools/cmake-*/CMake.app/Contents/bin/cmake)
: > "$log"
step() { local name=$1; shift; echo "$name"; "$@" >> "$log" 2>&1 || { echo "$name failed; the end of $log:" >&2; tail -30 "$log" >&2; exit 1; }; }

# The certificates and settings in /etc/ssl are macOS's own and only the system can change them. A folder of
# this build must never be where a program looks for its settings.
# Both libraries write the folder they are meant for into themselves. That is not this one, which would carry the name of
# the account that builds them to everyone, but one in macOS's own sealed folder, where nobody can put anything.
prefix=/System/LinXTerm
cd "$root/src/openssl-$openssl_version"
step "OpenSSL $openssl_version: configure" ./Configure darwin64-arm64-cc shared no-tests no-docs no-apps no-module no-ssl3 no-comp \
    --prefix="$prefix" --libdir=lib --openssldir=/etc/ssl
step "OpenSSL $openssl_version: build" make -j"$jobs" build_sw
step "OpenSSL $openssl_version: install" make install_sw DESTDIR="$root/stage"
cp -R "$root/stage$prefix/." "$out/"; rm -rf "$root/stage"
rm -f "$out"/lib/libssl.a "$out"/lib/libcrypto.a
install_name_tool -id @rpath/libcrypto.3.dylib "$out/lib/libcrypto.3.dylib"
install_name_tool -id @rpath/libssl.3.dylib -change "$prefix/lib/libcrypto.3.dylib" @rpath/libcrypto.3.dylib "$out/lib/libssl.3.dylib"

# Only the client library. LinXTerm asks for no H.264, so no video library is added, and sound goes to macOS's own
# system. Without Kerberos and Entra ID sign-in, which need libraries of their own.
step "FreeRDP $freerdp_version: configure" "$cmake" -S "$root/src/freerdp-$freerdp_version" -B "$root/freerdp-build" \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
    -DCMAKE_INSTALL_NAME_DIR=@rpath -DCMAKE_PREFIX_PATH="$out" -DOPENSSL_ROOT_DIR="$out" \
    -DCMAKE_IGNORE_PREFIX_PATH="/opt/homebrew;/usr/local;/opt/local" \
    -DBUILD_SHARED_LIBS=ON -DBUILTIN_CHANNELS=ON -DWITH_CLIENT_COMMON=ON -DWITH_CLIENT=OFF -DWITH_SERVER=OFF -DWITH_SAMPLE=OFF \
    -DWITH_X11=OFF -DWITH_FUSE=OFF -DCHANNEL_URBDRC=OFF -DWITH_MANPAGES=OFF -DWITH_WINPR_TOOLS=OFF -DWITH_CCACHE=OFF -DWITH_CLANG_FORMAT=OFF \
    -DWITH_FFMPEG=OFF -DWITH_SWSCALE=OFF -DWITH_OPUS=OFF -DWITH_APPLE_VIDEOTOOLBOX=ON -DWITH_CLIPRDR_FILE_APPLE=OFF \
    -DWITH_KRB5=OFF -DWITH_JSON_DISABLED=ON -DWITH_AAD=OFF -DWITH_INTERNAL_MD4=ON -DWITH_INTERNAL_RC4=ON -DWITH_INTERNAL_MD5=ON
step "FreeRDP $freerdp_version: build" "$cmake" --build "$root/freerdp-build" --parallel "$jobs"
step "FreeRDP $freerdp_version: install" env DESTDIR="$root/stage" "$cmake" --install "$root/freerdp-build"
cp -R "$root/stage$prefix/." "$out/"; rm -rf "$root/stage"

mkdir -p "$out/licenses"
cp "$root/src/openssl-$openssl_version/LICENSE.txt" "$out/licenses/OpenSSL.txt"
cp "$root/src/freerdp-$freerdp_version/LICENSE" "$out/licenses/FreeRDP.txt"
printf 'FreeRDP %s\nOpenSSL %s\n' "$freerdp_version" "$openssl_version" > "$out/VERSIONS.txt"
echo "Done: LINXTERM_FREERDP_DIR=$out"
