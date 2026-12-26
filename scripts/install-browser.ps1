# Installs the LinXTerm browser component for this Windows user, beside installed versions of LinXTerm.
# It is kept apart from them, so that a later version of LinXTerm on the same Qt finds it too.
param(
    [string]$Package = $PSScriptRoot,
    [string]$InstallationRoot = (Join-Path $env:LOCALAPPDATA 'Programs/LinXTerm')
)
$ErrorActionPreference = 'Stop'
$source = Join-Path (Resolve-Path -LiteralPath $Package).Path 'browser'
if (-not (Test-Path -LiteralPath (Join-Path $source 'QtWebEngineProcess.exe'))) { throw 'This is not a LinXTerm browser component.' }
$root = [IO.Path]::GetFullPath($InstallationRoot)
if (-not (Test-Path -LiteralPath (Join-Path $root 'current-version'))) { throw "LinXTerm is not installed at $root. Install it first." }
$qt = (Get-Content -Raw -LiteralPath (Join-Path $source 'QT-VERSION')).Trim()
if ($qt -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'This component does not say which Qt it is for.' }
$components = Join-Path $root 'components'
$destination = Join-Path $components "browser-$qt"
$staged = "$destination.new"
New-Item -ItemType Directory -Path $components -Force | Out-Null
if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged -Recurse -Force }
Copy-Item -LiteralPath $source -Destination $staged -Recurse
if (Test-Path -LiteralPath $destination) { Remove-Item -LiteralPath $destination -Recurse -Force }
Move-Item -LiteralPath $staged -Destination $destination
Write-Output "Installed the LinXTerm browser component at $destination"
