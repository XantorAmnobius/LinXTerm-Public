//! Compiles the hook against the Qt that QMAKE names, which must carry Qt WebEngine.
use std::process::Command;

fn query(qmake: &str, name: &str) -> String {
    let out = Command::new(qmake)
        .args(["-query", name])
        .output()
        .expect("Set QMAKE to a Qt with WebEngine");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=src/hook.cpp");
    println!("cargo:rerun-if-env-changed=QMAKE");
    let qmake = std::env::var("QMAKE").unwrap_or_else(|_| "qmake6".into());
    let headers = query(&qmake, "QT_INSTALL_HEADERS");
    let libs = query(&qmake, "QT_INSTALL_LIBS");
    let mut cc = cc::Build::new();
    cc.cpp(true).file("src/hook.cpp").include(&headers);
    for module in [
        "QtCore",
        "QtGui",
        "QtNetwork",
        "QtQml",
        "QtWebEngineCore",
        "QtWebEngineQuick",
    ] {
        cc.include(format!("{headers}/{module}"));
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        cc.flag("/std:c++17")
            .flag("/Zc:__cplusplus")
            .flag("/permissive-")
            .flag("/EHsc")
            .flag("/utf-8");
    } else {
        cc.flag("-std=c++17").flag("-fPIC");
    }
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if mac {
        // A Mac's Qt is a set of frameworks, each with its own headers.
        cc.flag(format!("-F{libs}"));
    }
    cc.define("QT_NO_DEBUG", None);
    cc.compile("linxterm_browser_hook_cpp");
    if mac {
        println!("cargo:rustc-link-search=framework={libs}");
    } else {
        println!("cargo:rustc-link-search=native={libs}");
    }
    for lib in ["Core", "WebEngineCore", "WebEngineQuick"] {
        if mac {
            println!("cargo:rustc-link-lib=framework=Qt{lib}");
        } else {
            println!("cargo:rustc-link-lib=Qt6{lib}");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // Found beside the Qt it was built for.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-rpath,$ORIGIN");
    }
}
