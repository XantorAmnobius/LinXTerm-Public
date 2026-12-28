#[path = "../windows_details.rs"]
mod windows_details;

use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    println!("cargo:rerun-if-changed=src/rdp_native.h");
    println!("cargo:rerun-if-changed=src/app_idle.h");
    println!("cargo:rerun-if-changed=src/app_trace.h");
    println!("cargo:rerun-if-changed=src/rdp_agent.h");
    println!("cargo:rerun-if-changed=src/agent_notes.h");
    println!("cargo:rerun-if-changed=src/rdp_display.h");
    println!("cargo:rerun-if-changed=src/vnc_display.h");
    println!("cargo:rerun-if-changed=src/native_glass.h");
    println!("cargo:rerun-if-changed=src/syntax_highlight.h");
    println!("cargo:rerun-if-changed=src/terminal_grid.h");
    println!("cargo:rerun-if-changed=src/fun_surface.h");
    println!("cargo:rerun-if-changed=src/fun_pictures.h");
    println!("cargo:rerun-if-changed=src/space_art.h");
    println!("cargo:rerun-if-changed=src/space_scene.h");
    println!("cargo:rerun-if-changed=src/leet_art.h");
    println!("cargo:rerun-if-changed=src/leet_scene.h");
    println!("cargo:rerun-if-changed=src/shipping_art.h");
    println!("cargo:rerun-if-changed=src/shipping_scene.h");
    println!("cargo:rerun-if-changed=src/support_art.h");
    println!("cargo:rerun-if-changed=src/reboot_art.h");
    println!("cargo:rerun-if-changed=src/reboot_scene.h");
    println!("cargo:rerun-if-changed=src/dns_art.h");
    println!("cargo:rerun-if-changed=src/dns_scene.h");
    println!("cargo:rerun-if-changed=src/pebkac_art.h");
    println!("cargo:rerun-if-changed=src/pebkac_scene.h");
    println!("cargo:rerun-if-changed=src/picnic_art.h");
    println!("cargo:rerun-if-changed=src/picnic_scene.h");
    println!("cargo:rerun-if-changed=src/fubar_art.h");
    println!("cargo:rerun-if-changed=src/fubar_scene.h");
    println!("cargo:rerun-if-changed=src/holiday_art.h");
    println!("cargo:rerun-if-changed=src/holiday_scene.h");
    println!("cargo:rerun-if-changed=src/id10t_art.h");
    println!("cargo:rerun-if-changed=src/id10t_scene.h");
    println!("cargo:rerun-if-changed=src/layer8_art.h");
    println!("cargo:rerun-if-changed=src/layer8_scene.h");
    println!("cargo:rerun-if-changed=src/aquarium_art.h");
    println!("cargo:rerun-if-changed=src/aquarium_scene.h");
    println!("cargo:rerun-if-changed=src/bug_art.h");
    println!("cargo:rerun-if-changed=src/bug_scene.h");
    println!("cargo:rerun-if-changed=src/code_scene.h");
    println!("cargo:rerun-if-changed=src/crt_scene.h");
    println!("cargo:rerun-if-changed=src/dialup_desk.h");
    println!("cargo:rerun-if-changed=src/melt_scene.h");
    println!("cargo:rerun-if-changed=src/dialog_keys.h");
    println!("cargo:rerun-if-changed=src/pointer_dot.h");
    println!("cargo:rerun-if-changed=src/browser_blocker.h");
    println!("cargo:rerun-if-changed=src/vnc_bridge.rs");
    println!("cargo:rerun-if-changed=src/browser_bridge.rs");
    println!("cargo:rerun-if-changed=qml-browser/BrowserEngine.qml");
    println!("cargo:rerun-if-changed=qml-browser/BrowserProfiles.qml");
    println!("cargo:rerun-if-changed=qml-browser/BrowserKeptProfile.qml");
    println!("cargo:rerun-if-changed=qml-browser/BrowserExtensionPopup.qml");
    println!("cargo:rerun-if-changed=qml-browser/VpnSignInPage.qml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        for library in ["ole32", "oleaut32", "user32", "gdi32", "uuid"] {
            println!("cargo:rustc-link-lib={library}");
        }
    }
    println!("cargo:rerun-if-changed=src/window_tools.h");
    println!("cargo:rerun-if-changed=src/browser_page.h");
    println!("cargo:rerun-if-changed=src/chrome_native.h");
    println!("cargo:rerun-if-changed=src/chrome_bridge.rs");
    println!("cargo:rerun-if-changed=src/app_branding.h");
    println!("cargo:rerun-if-changed=src/app_start.h");
    println!("cargo:rerun-if-changed=src/workspace_bridge.rs");
    println!("cargo:rerun-if-changed=src/sftp_bridge.rs");
    println!("cargo:rerun-if-changed=src/ssh_bridge.rs");
    println!("cargo:rerun-if-changed=src/agent_bridge.rs");
    // How old a browser engine carried by this build is, counted from here.
    let today = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86400);
    println!("cargo:rustc-env=LINXTERM_BUILD_DAY={today}");
    windows_details::embed(&[("linxterm", "LinXTerm")], "1 24 \"linxterm.manifest\"");
    write_symbols();
    let builder = CxxQtBuilder::new_qml_module(
        QmlModule::new("app.linxterm")
            .qml_file("qml/Main.qml")
            .qml_file("qml/WorkspaceWindow.qml")
            .qml_file("qml/WorkspaceHub.qml")
            .qml_file("qml/TerminalPane.qml")
            .qml_file("qml/FullscreenChrome.qml")
            .qml_file("qml/AgentCursor.qml")
            .qml_file("qml/WindowPlacement.qml")
            .qml_file("qml/PasswordsDialog.qml")
            .qml_file("qml/ReportsDialog.qml")
            .qml_file("qml/ThemeBackdrop.qml")
            .qml_file("qml/ThemeShadow.qml")
            .qml_file("qml/ThemeGlass.qml")
            .qml_file("qml/ThemeBuilder.qml")
            .qml_file("qml/IconMenuItem.qml")
            .qml_file("qml/IconMenu.qml")
            .qml_file("qml/IdentitiesDialog.qml")
            .qml_file(QmlFile::from("qml/Density.qml").singleton(true))
            .qml_file(QmlFile::from("qml/Typography.qml").singleton(true))
            .qml_file(QmlFile::from("qml/Theme.qml").singleton(true))
            .qml_file(QmlFile::from("qml/Tracer.qml").singleton(true))
            .qml_file(QmlFile::from("qml/MacKeys.qml").singleton(true))
            .qml_file(QmlFile::from("qml/WebPages.qml").singleton(true))
            .qml_file("qml/WebPlace.qml")
            .qml_file("qml/UiLabel.qml")
            .qml_file("qml/UiText.qml")
            .qml_file("qml/UiButton.qml")
            .qml_file("qml/UiCheckBox.qml")
            .qml_file("qml/UiRadioButton.qml")
            .qml_file("qml/UiTextField.qml")
            .qml_file("qml/UiComboBox.qml")
            .qml_file("qml/UiSpinBox.qml")
            .qml_file("qml/UiToolButton.qml")
            .qml_file("qml/UiDialog.qml")
            .qml_file("qml/MacroEditor.qml")
            .qml_file("qml/ConfigurationDialog.qml")
            .qml_file("qml/RdpView.qml")
            .qml_file("qml/VncView.qml")
            .qml_file("qml/DatabaseView.qml")
            .qml_file("qml/DatabaseTree.qml")
            .qml_file("qml/BrowserPane.qml")
            .qml_file("qml/BrowserPages.qml")
            .qml_file("qml/BrowserAddress.qml")
            .qml_file("qml/ChromeTab.qml")
            .qml_file("qml/ToolDialogs.qml")
            .qml_file("qml/TabColorsDialog.qml")
            .qml_file("qml/ApprovalPrompt.qml")
            .qml_file("qml/AgentPrompt.qml")
            .qml_file("qml/AskedText.qml")
            .qml_file("qml/RiskMeter.qml")
            .qml_file("qml/ApprovalRules.qml")
            .qml_file("qml/HighlightDialog.qml")
            .qml_file("qml/AgentSetup.qml")
            .qml_file("qml/InstallWizard.qml")
            .qml_file("qml/TunnelManager.qml")
            .qml_file("qml/VpnDialog.qml")
            .qml_file("qml/ShareTabDialog.qml")
            .qml_file("qml/JoinTabDialog.qml")
            .qml_file("qml/PackagesDialog.qml")
            .qml_file("qml/UpdatesDialog.qml")
            .qml_file("qml/TraceDialog.qml")
            .qml_file("qml/LayoutsDialog.qml")
            .qml_file("qml/SftpPanel.qml")
            .qml_file("qml/FileManager.qml")
            .qml_file("qml/DiskUsageDialog.qml")
            .qml_file("qml/ProcessesDialog.qml")
            .qml_file("qml/LocalPicker.qml")
            .qml_file("qml/UiFileDialog.qml")
            .qml_file("qml/AppLockWindow.qml")
            .qml_file("qml/SecuritySettings.qml")
            .qml_file("qml/WorkspacesDialog.qml")
            .qml_file("qml/ShortcutField.qml")
            .qml_file("qml/AuditDialog.qml")
            .qml_file("qml/EditorLanguagesDialog.qml")
            .qml_file("qml/EditorCompare.qml")
            .qml_file("qml/EditorCompareWith.qml")
            .qml_file("qml/EditorHelp.qml")
            .qml_file("qml/EditorHelpDialog.qml")
            .qml_file("qml/UiFolderDialog.qml")
            .qml_file("qml/TransferQueueView.qml")
            .qml_file("qml/UiProgressBar.qml")
            .qml_file("qml/FilePropertiesDialog.qml")
            .qml_file("qml/FolderTerminalDialog.qml")
            .qml_file("qml/AgentGuideDialog.qml")
            .qml_file("qml/RiskSettingsDialog.qml")
            .qml_file("qml/DatabaseObjectEditor.qml")
            .qml_file("qml/FunOverlay.qml")
            .qml_file("qml/HammerEffect.qml")
            .qml_file("qml/FunNotice.qml")
            .qml_file("qml/FunSettings.qml")
            .qml_file("qml/DuplicateSessions.qml")
            .qml_file("qml/PasswordImport.qml")
            .qml_file("qml/RemoteEditor.qml")
            .qml_file("qml/EditorDocument.qml")
            .qml_file("qml/TunnelDialog.qml")
            .qml_file("qml/ImportSessionsDialog.qml")
            .qml_file("qml/MonitoringStrip.qml")
            .qml_file("qml/AgentAccess.qml")
            .qml_file("qml/FolderSymbol.qml")
            .qml_file("qml/FileIcon.qml")
            .qml_file("qml/IconButton.qml")
            .qml_file("qml/IconTab.qml")
            .qml_file("qml/IconLabel.qml"),
    )
    .qrc("resources.qrc")
    .qt_module("Network")
    .qt_module("Quick")
    .qt_module("QuickControls2")
    .include_dir("src")
    .cpp_file("src/syntax_highlight.h")
    .cpp_file("src/terminal_grid.h")
    .cpp_file("src/fun_surface.h")
    .cpp_file("src/dialog_keys.h")
    .cpp_file("src/pointer_dot.h")
    .cpp_file("src/browser_blocker.h")
    .files(["src/model.rs"]);
    let builder = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rerun-if-changed=src/rdp_linux.cpp");
        let output = std::process::Command::new("pkg-config")
            .args([
                "--cflags",
                "--libs",
                "freerdp3",
                "freerdp-client3",
                "winpr3",
            ])
            .output()
            .expect("Install pkg-config and freerdp3-dev");
        assert!(
            output.status.success(),
            "Install freerdp3-dev for embedded Linux RDP"
        );
        let mut includes = Vec::new();
        for flag in String::from_utf8(output.stdout).unwrap().split_whitespace() {
            if let Some(path) = flag.strip_prefix("-I") {
                includes.push(path.to_owned());
            } else if let Some(path) = flag.strip_prefix("-L") {
                println!("cargo:rustc-link-search=native={path}");
            } else if let Some(lib) = flag.strip_prefix("-l") {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        // Only include directories from the system's pkg-config metadata are added.
        unsafe {
            builder.cpp_file("src/rdp_linux.cpp").cc_builder(move |cc| {
                for path in &includes {
                    cc.include(path);
                }
            })
        }
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/rdp_linux.cpp");
        println!("cargo:rerun-if-env-changed=LINXTERM_FREERDP_DIR");
        let folder = std::env::var("LINXTERM_FREERDP_DIR").expect(
            "Run scripts/build-freerdp-macos.sh and set LINXTERM_FREERDP_DIR to the folder it names",
        );
        println!("cargo:rustc-link-search=native={folder}/lib");
        for library in ["freerdp3", "freerdp-client3", "winpr3"] {
            println!("cargo:rustc-link-lib=dylib={library}");
        }
        // Where a build that is not packaged finds them; the app carries its own.
        println!("cargo:rustc-link-arg=-Wl,-rpath,{folder}/lib");
        // Leaves room in the program for the places its libraries have in the app.
        println!("cargo:rustc-link-arg=-Wl,-headerpad_max_install_names");
        // Only the include directories of that folder are added.
        unsafe {
            builder.cpp_file("src/rdp_linux.cpp").cc_builder(move |cc| {
                cc.include(format!("{folder}/include/freerdp3"));
                cc.include(format!("{folder}/include/winpr3"));
            })
        }
    } else if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rerun-if-changed=src/rdp_channel_windows.cpp");
        // Qt compiles some QML bindings to C++ with their text as UTF-8. Without this, MSVC reads
        // that text in the machine's legacy codepage and shows garbled characters. Only this
        // standard compiler flag is added.
        unsafe {
            builder
                .cpp_file("src/rdp_channel_windows.cpp")
                .cc_builder(|cc| {
                    cc.flag("/utf-8");
                })
        }
    } else {
        builder
    };
    println!("cargo:rerun-if-changed=src/rdp_linux.h");
    builder.build();
}

/// The symbols a theme's icons may replace, for the theme builder: one per icon carried, on every
/// platform.
fn write_symbols() {
    let mut symbols: Vec<String> = std::fs::read_dir("assets/icons")
        .expect("assets/icons")
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".svg")
                .map(String::from)
        })
        .collect();
    symbols.sort();
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("symbols.rs"),
        format!("&{symbols:?}"),
    )
    .expect("symbols.rs");
    println!("cargo:rerun-if-changed=assets/icons");
}
