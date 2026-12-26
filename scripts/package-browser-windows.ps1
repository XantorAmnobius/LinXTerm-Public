# Stages the optional browser component: the Qt WebEngine files the main package leaves out because
# of their size. Run after package-windows.ps1. Nothing in the main package links against these.
param(
    [string]$QtRoot = $env:LINXTERM_QT,
    [Parameter(Mandatory = $true)][string]$Base,
    [Parameter(Mandatory = $true)][string]$Destination
)
$ErrorActionPreference = 'Stop'
if (-not $QtRoot) { throw 'Set LINXTERM_QT, or pass -QtRoot, to the Qt kit folder, such as C:/Qt/6.12.1/msvc2022_64.' }
$project = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$basePath = (Resolve-Path -LiteralPath $Base).Path
$destinationPath = [IO.Path]::GetFullPath($Destination)
if (Test-Path -LiteralPath $destinationPath) { throw "Destination already exists: $destinationPath" }
if (-not (Test-Path -LiteralPath "$QtRoot/bin/Qt6WebEngineCore.dll")) { throw 'This Qt kit has no WebEngine.' }
$work = Join-Path ([IO.Path]::GetTempPath()) ("linxterm-browser-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    Copy-Item -LiteralPath "$basePath/LinXTerm.exe" -Destination "$work/LinXTerm.exe"
    $env:PATH = "$QtRoot/bin;" + $env:PATH
    & "$QtRoot/bin/windeployqt.exe" --release --no-translations --no-opengl-sw --no-compiler-runtime --qmldir "$project/crates/desktop/qml-browser" "$work/LinXTerm.exe" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Qt deployment failed.' }
    $browser = Join-Path $destinationPath 'browser'
    New-Item -ItemType Directory -Path $browser -Force | Out-Null
    $helperLibraries = 'Qt6Core.dll', 'Qt6Gui.dll', 'Qt6Network.dll', 'Qt6OpenGL.dll', 'Qt6Qml.dll', 'Qt6QmlMeta.dll', 'Qt6QmlModels.dll', 'Qt6QmlWorkerScript.dll', 'Qt6Quick.dll', 'icuuc.dll'
    # Only what the main package does not already have, apart from the libraries listed above.
    # The engine's sandboxed helper process gets no search path, so it loads only what is beside it.
    foreach ($file in Get-ChildItem -LiteralPath $work -Recurse -File) {
        $relative = $file.FullName.Substring($work.Length + 1)
        if ($relative -eq 'LinXTerm.exe') { continue }
        $beside = $file.DirectoryName -eq $work -and $file.Name -in $helperLibraries
        if (-not $beside -and (Test-Path -LiteralPath (Join-Path $basePath $relative))) { continue }
        $target = Join-Path $browser $relative
        New-Item -ItemType Directory -Path (Split-Path $target) -Force | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $target
    }
    foreach ($needed in 'Qt6WebEngineCore.dll', 'QtWebEngineProcess.exe', 'resources/qtwebengine_resources.pak', 'qml/QtWebEngine/qmldir') {
        if (-not (Test-Path -LiteralPath (Join-Path $browser $needed))) { throw "Qt deployment left out $needed" }
    }
    Get-ChildItem -Path "$basePath/*" -File -Include 'vcruntime*.dll', 'msvcp*.dll', 'concrt*.dll' | Copy-Item -Destination $browser
    # LinXTerm's hook on the engine's requests, built against this Qt: through it LinXTerm applies the
    # blocking rules of extensions, which the engine itself does not.
    $env:QMAKE = "$QtRoot/bin/qmake.exe"
    & cargo build --release --quiet --locked --manifest-path "$project/crates/browser-hook/Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw 'The browser hook did not build.' }
    Copy-Item -LiteralPath "$project/crates/browser-hook/target/release/linxterm_browser_hook.dll" -Destination $browser
    # The interface language files: the application itself is in English.
    $locales = Join-Path $browser 'translations/qtwebengine_locales'
    New-Item -ItemType Directory -Path $locales -Force | Out-Null
    foreach ($locale in 'en-US.pak', 'en-GB.pak') { Copy-Item -LiteralPath "$QtRoot/translations/qtwebengine_locales/$locale" -Destination $locales }
    Copy-Item -LiteralPath "$project/scripts/install-browser.ps1" -Destination "$destinationPath/Install-LinXTerm-Browser.ps1"
    $version = (Split-Path (Split-Path $QtRoot) -Leaf)
    [IO.File]::WriteAllText("$browser/QT-VERSION", "$version`n", [Text.UTF8Encoding]::new($false))
    # From Qt 6.12 the engine has versions of its own; before, it had Qt's.
    $engine = ((Get-Content -LiteralPath "$QtRoot/mkspecs/modules/qt_lib_webenginecore.pri") -match '\.VERSION = ')[0].Split('=')[1].Trim()
    $notices = Join-Path $destinationPath 'licenses'
    New-Item -ItemType Directory -Path $notices -Force | Out-Null
    foreach ($text in Get-ChildItem -LiteralPath "$basePath/licenses/qt-$version" -File -Filter '*GPL*' -ErrorAction SilentlyContinue) { Copy-Item -LiteralPath $text.FullName -Destination $notices }
    $source = if ($engine -eq $version) { "https://download.qt.io/archive/qt/$($version.Substring(0, $version.LastIndexOf('.')))/$version/submodules/qtwebengine-everywhere-src-$version.tar.xz" }
        else { "https://download.qt.io/archive/qtwebengine/$($engine.Substring(0, $engine.LastIndexOf('.')))/$engine/src/qtwebengine-everywhere-src-$engine.tar.xz" }
    [IO.File]::WriteAllText("$notices/README.txt", @"
This is the LinXTerm browser component: unmodified Qt WebEngine $engine, with Qt WebChannel and Qt Positioning $version, dynamically loaded.
Qt WebEngine is Copyright The Qt Company Ltd. and other contributors, and is licensed under the LGPLv3 or GPLv3.
It contains Chromium and the third-party code Chromium uses, under their own licenses.
The notices for that code, and the corresponding source, are in the Qt WebEngine source archive:
$source
The libraries here can be replaced with compatible builds of the same Qt version.
"@, [Text.UTF8Encoding]::new($false))
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Output "Browser component staged at $destinationPath"
