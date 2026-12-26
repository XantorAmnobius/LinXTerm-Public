param([string]$QtRoot = $env:LINXTERM_QT)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath "$QtRoot/bin/qmake.exe")) { throw 'Set -QtRoot to a Qt 6 development kit built with MSVC 2022.' }
$env:QMAKE = "$QtRoot/bin/qmake.exe"
$env:PATH = "$QtRoot/bin;" + $env:PATH
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --workspace --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'LinXTerm build failed' }
    # The file share bridge has its own lock, apart from the workspace; its output stays in target/.
    cargo build --manifest-path crates/smb-bridge/Cargo.toml --locked --release --target-dir target/smb-bridge
    if ($LASTEXITCODE -ne 0) { throw 'File share bridge build failed' }
} finally { Pop-Location }
