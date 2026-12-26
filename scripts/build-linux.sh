#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export QMAKE="${QMAKE:-/usr/bin/qmake6}"
cargo build --workspace --locked --release
# The file share bridge has its own lock, apart from the workspace; package-linux.sh takes it from here.
cargo build --manifest-path crates/smb-bridge/Cargo.toml --locked --release --target-dir "${LINXTERM_SMB_TARGET_DIR:-${CARGO_TARGET_DIR:-target}/smb-bridge}"
