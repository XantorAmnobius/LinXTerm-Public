param(
    [string]$QtRoot = $env:LINXTERM_QT,
    [Parameter(Mandatory = $true)][string]$Destination
)
$ErrorActionPreference = 'Stop'
if (-not $QtRoot) { throw 'Set LINXTERM_QT, or pass -QtRoot, to the Qt kit folder, such as C:/Qt/6.12.1/msvc2022_64.' }
$project = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$destinationPath = if ([IO.Path]::IsPathRooted($Destination)) { [IO.Path]::GetFullPath($Destination) } else { [IO.Path]::GetFullPath((Join-Path $PWD $Destination)) }
if (Test-Path -LiteralPath $destinationPath) { throw "Destination already exists: $destinationPath" }
if (-not (Test-Path -LiteralPath "$project/target/release/linxterm.exe")) { throw 'Build the desktop first.' }
New-Item -ItemType Directory -Path $destinationPath | Out-Null
Copy-Item -LiteralPath "$project/target/release/linxterm.exe" -Destination "$destinationPath/LinXTerm.exe"
Copy-Item -LiteralPath "$project/target/release/linxterm-cli.exe" -Destination "$destinationPath/LinXTerm-MCP.exe"
Copy-Item -LiteralPath "$project/target/release/linxterm-mcp-launcher.exe" -Destination "$destinationPath/LinXTerm-MCP-Launcher.exe"
Copy-Item -LiteralPath "$project/target/release/linxterm-gui-launcher.exe" -Destination "$destinationPath/LinXTerm-Launcher.exe"
# The setup program without a package is the uninstaller.
Copy-Item -LiteralPath "$project/target/release/linxterm-setup.exe" -Destination "$destinationPath/Uninstall-LinXTerm.exe"
Copy-Item -LiteralPath "$project/target/release/linxterm-files.exe" -Destination "$destinationPath/linxterm-files.exe"
Copy-Item -LiteralPath "$project/target/smb-bridge/release/linxterm-smb.exe" -Destination "$destinationPath/linxterm-smb.exe"
Copy-Item -LiteralPath "$project/scripts/install-user.ps1" -Destination "$destinationPath/Install-LinXTerm.ps1"
$version = (Get-Content -LiteralPath "$project/scripts/version.txt" -Raw).Trim()
[IO.File]::WriteAllText("$destinationPath/VERSION","$version`n",[Text.UTF8Encoding]::new($false))
Copy-Item -LiteralPath "$project/LICENSE" -Destination "$destinationPath/LICENSE.txt"
$env:PATH = "$QtRoot/bin;" + $env:PATH
& "$QtRoot/bin/windeployqt.exe" --release --no-translations --no-opengl-sw --compiler-runtime --skip-plugin-types qmltooling --qmldir "$project/crates/desktop/qml" "$destinationPath/LinXTerm.exe"
if ($LASTEXITCODE -ne 0) { throw 'Qt deployment failed.' }
# Basic's dynamic menu delegates also load the Controls module itself.
Get-ChildItem -LiteralPath "$QtRoot/qml/QtQuick/Controls" -File | Copy-Item -Destination "$destinationPath/qml/QtQuick/Controls"
Copy-Item -LiteralPath "$QtRoot/plugins/platforms/qoffscreen.dll" -Destination "$destinationPath/platforms/qoffscreen.dll"
# SVG artwork is a runtime image-format dependency, invisible to the QML import scanner.
New-Item -ItemType Directory -Path "$destinationPath/imageformats" -Force | Out-Null
Copy-Item -LiteralPath "$QtRoot/plugins/imageformats/qsvg.dll" -Destination "$destinationPath/imageformats/qsvg.dll"
Copy-Item -LiteralPath "$QtRoot/bin/Qt6Svg.dll" -Destination "$destinationPath/Qt6Svg.dll"
# Microsoft's C++ runtime, beside the programs. It must be at least as new as the compiler that built
# them, so this takes the newest that any installed Visual Studio brings, and says so when it is too old.
$studios = @(& "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -products * -property installationPath)
$runtime = $studios | ForEach-Object { Get-ChildItem -Path "$_/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue } |
    Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
if (-not $runtime) { throw 'Locate the MSVC x64 redistributable runtime before packaging.' }
$compiler = $studios | ForEach-Object { Get-ChildItem -Path "$_/VC/Tools/MSVC" -Directory -ErrorAction SilentlyContinue } |
    Sort-Object { [version]$_.Name } | Select-Object -Last 1
Get-ChildItem -LiteralPath $runtime.FullName -Filter '*.dll' | Copy-Item -Destination $destinationPath
Write-Output "C++ runtime $($runtime.Parent.Parent.Name), compiler $($compiler.Name)"
if ([version]$runtime.Parent.Parent.Name -lt [version]$compiler.Name) {
    Write-Warning 'The C++ runtime is older than the compiler: update Visual Studio in its installer before publishing this package.'
}
@'
[Paths]
Prefix=.
Plugins=.
QmlImports=qml
'@ | Set-Content -LiteralPath "$destinationPath/qt.conf" -Encoding ascii
# The same page as docs/getting-started.md, with its links as they are from here.
$start = [IO.File]::ReadAllText("$project/docs/getting-started.md").Replace('](mcp.md)', '](docs/mcp.md)').Replace('](images/', '](docs/images/').Replace('](../CHANGELOG.md)', '](CHANGELOG.md)')
[IO.File]::WriteAllText("$destinationPath/START-HERE.md", $start, [Text.UTF8Encoding]::new($false))
Copy-Item -LiteralPath "$project/docs" -Destination "$destinationPath/docs" -Recurse
Copy-Item -LiteralPath "$project/CHANGELOG.md" -Destination "$destinationPath/CHANGELOG.md"
Write-Output "Package staged at $destinationPath"
