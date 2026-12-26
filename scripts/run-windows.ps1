param([string]$QtRoot = $env:LINXTERM_QT)
$ErrorActionPreference = 'Stop'
if (-not $QtRoot) { throw 'Set LINXTERM_QT, or pass -QtRoot, to the Qt kit folder, such as C:/Qt/6.12.1/msvc2022_64.' }
$env:PATH = "$QtRoot/bin;" + $env:PATH
$env:QML_IMPORT_PATH = "$QtRoot/qml"
$env:QT_PLUGIN_PATH = "$QtRoot/plugins"
$appPath = Join-Path $PSScriptRoot '../target/debug/linxterm.exe'
if (-not (Test-Path -LiteralPath $appPath)) { throw 'Build LinXTerm with scripts/build-windows.ps1 first.' }
& $appPath
