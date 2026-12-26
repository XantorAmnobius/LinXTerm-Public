#!/usr/bin/env bash
set -euo pipefail
project=$(cd "$(dirname "$0")/.." && pwd)
destination=${1:-"$project/target/LinXTerm-$(cat "$project/scripts/version.txt")-Linux-x64"}
binary=${CARGO_TARGET_DIR:-"$project/target"}/release/linxterm
if [[ -e "$destination" ]]; then echo "Destination already exists: $destination" >&2; exit 1; fi
mkdir -p "$destination"
cp "$binary" "$destination/LinXTerm"
cp "${CARGO_TARGET_DIR:-"$project/target"}/release/linxterm-cli" "$destination/LinXTerm-MCP"
cp "${CARGO_TARGET_DIR:-"$project/target"}/release/linxterm-mcp-launcher" "$destination/LinXTerm-MCP-Launcher"
cp "${CARGO_TARGET_DIR:-"$project/target"}/release/linxterm-gui-launcher" "$destination/LinXTerm-Launcher"
cp "${CARGO_TARGET_DIR:-"$project/target"}/release/linxterm-setup" "$destination/Uninstall-LinXTerm"
# The file share bridge is built on its own (see crates/smb-bridge), into target/smb-bridge.
cp "${LINXTERM_SMB_TARGET_DIR:-"${CARGO_TARGET_DIR:-"$project/target"}/smb-bridge"}/release/linxterm-smb" "$destination/linxterm-smb"
cp "$project/scripts/install-user.sh" "$destination/Install-LinXTerm.sh"
# The file helper runs on the Windows computer at the other end of an RDP tab, so even the
# Linux package carries its Windows build, made beforehand on Windows.
helper="${LINXTERM_FILES_HELPER_EXE:-$project/target/release/linxterm-files.exe}"
if [ -f "$helper" ]; then cp "$helper" "$destination/linxterm-files.exe"
else echo "Warning: no Windows file helper at $helper; RDP file panels will say it is missing." >&2; fi
cp "$project/scripts/version.txt" "$destination/VERSION"
chmod +x "$destination/LinXTerm-MCP-Launcher" "$destination/LinXTerm-Launcher" "$destination/Install-LinXTerm.sh" "$destination/Uninstall-LinXTerm"
cp "$project/scripts/install-linux-runtime.sh" "$destination/install-runtime.sh"
# The same page as docs/getting-started.md, with its links as they are from here.
sed -e 's#](mcp.md)#](docs/mcp.md)#' -e 's#](images/#](docs/images/#' -e 's#](../CHANGELOG.md)#](CHANGELOG.md)#' "$project/docs/getting-started.md" > "$destination/START-HERE.md"
cp -R "$project/docs" "$destination/docs"
cp "$project/CHANGELOG.md" "$destination/CHANGELOG.md"
cp "$project/crates/desktop/assets/linxterm.svg" "$destination/linxterm.svg"
cat >"$destination/start-linxterm.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
exec ./LinXTerm "$@"
SH
chmod +x "$destination/LinXTerm" "$destination/start-linxterm.sh" "$destination/install-runtime.sh"
chmod +x "$destination/LinXTerm-MCP" "$destination/linxterm-smb"
cp "$project/LICENSE" "$destination/LICENSE"
mkdir -p "$destination/licenses"
cp /usr/share/doc/libfreerdp3-3/copyright "$destination/licenses/FreeRDP-system-copyright.txt"
cp /usr/share/doc/libdbus-1-3/copyright "$destination/licenses/DBus-system-copyright.txt"
echo "FreeRDP $(pkg-config --modversion freerdp3), dynamically linked system libraries; install-runtime.sh installs the runtime packages." > "$destination/RDP-BACKEND.txt"
# The libraries the programs were linked against, by the build system's own reckoning, for the .deb.
shlibs=$(mktemp -d)
mkdir -p "$shlibs/debian"
printf 'Source: linxterm\n\nPackage: linxterm\nArchitecture: amd64\n' > "$shlibs/debian/control"
(cd "$shlibs" && dpkg-shlibdeps -O -e"$destination/LinXTerm" -e"$destination/LinXTerm-MCP") | sed -n 's/^shlibs:Depends=//p' > "$destination/DEB-DEPENDS.txt"
rm -rf "$shlibs"
[[ -s "$destination/DEB-DEPENDS.txt" ]] || { echo 'The .deb dependencies could not be worked out.' >&2; exit 1; }
echo "Ubuntu package staged at $destination"
