param(
    [string]$Package = $PSScriptRoot,
    [string]$InstallationRoot = (Join-Path $env:LOCALAPPDATA 'Programs/LinXTerm'),
    [string]$Version,
    [switch]$EnableAgentAccess
)
$ErrorActionPreference='Stop'
$source=(Resolve-Path -LiteralPath $Package).Path
$root=[IO.Path]::GetFullPath($InstallationRoot)
if($root.Equals($source,[StringComparison]::OrdinalIgnoreCase) -or $root.StartsWith($source+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Choose an installation directory outside the package.'}
if(-not $Version){$Version=(Get-Content -Raw -LiteralPath (Join-Path $source 'VERSION')).Trim()}
if($Version -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$'){throw 'Invalid runtime version name.'}
$destination=Join-Path (Join-Path $root 'versions') $Version
$result=& (Join-Path $source 'LinXTerm-MCP.exe') install --package $source --root $root --version $Version
if($LASTEXITCODE -ne 0){throw 'LinXTerm could not be installed.'}
if($EnableAgentAccess){
    & (Join-Path $destination 'LinXTerm-MCP.exe') agent-config --enable
    if($LASTEXITCODE -ne 0){throw 'The runtime installed, but agent access could not be enabled.'}
}
$configuration=& (Join-Path $destination 'LinXTerm-MCP.exe') mcp-config
if($LASTEXITCODE -ne 0){throw 'The runtime installed, but configuration generation failed.'}
[IO.File]::WriteAllText((Join-Path $root 'codex-linxterm.toml'),($configuration -join "`n")+"`n",[Text.UTF8Encoding]::new($false))
Write-Output "Installed LinXTerm $Version at $root"
Write-Output "To let AI apps use LinXTerm: Settings, Agent access, Set up AI apps. By hand, in TOML as Codex reads it: $(Join-Path $root 'codex-linxterm.toml')"
Write-Output 'No settings of an AI app were changed.'
