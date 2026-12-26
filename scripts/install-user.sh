#!/usr/bin/env bash
set -euo pipefail
package=$(cd "$(dirname "$0")" && pwd)
prefix="${XDG_DATA_HOME:-$HOME/.local/share}/LinXTerm"
enable=false
add_menu=false
version=
while (($#)); do
    case "$1" in
        --prefix) prefix=$2; shift 2;;
        --version) version=$2; shift 2;;
        --enable-agent-access) enable=true; shift;;
        --menu) add_menu=true; shift;;
        *) echo 'Use --prefix ABS_DIR, --version NAME, --menu or --enable-agent-access.' >&2; exit 2;;
    esac
done
[[ "$prefix" == /* ]] || { echo 'The install prefix must be absolute.' >&2; exit 2; }
prefix=$(realpath -m -- "$prefix")
version=${version:-$(cat "$package/VERSION")}
[[ "$version" =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$ ]] || { echo 'Invalid runtime version.' >&2; exit 2; }
menu=()
$add_menu && menu=(--menu)
"$package/LinXTerm-MCP" install --package "$package" --root "$prefix" --version "$version" "${menu[@]}" > /dev/null
if $enable; then "$prefix/versions/$version/LinXTerm-MCP" agent-config --enable; fi
"$prefix/versions/$version/LinXTerm-MCP" mcp-config > "$prefix/codex-linxterm.toml"
printf 'Installed LinXTerm %s at %s\n' "$version" "$prefix"
printf 'To let AI apps use LinXTerm: Settings, Agent access, Set up AI apps. By hand, in TOML as Codex reads it: %s/codex-linxterm.toml\n' "$prefix"
printf 'No settings of an AI app were changed.\n'
