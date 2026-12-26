//! For the build scripts of LinXTerm's programs, Windows only: each program gets its publisher,
//! copyright, description and version, which File Explorer's Details and Task Manager show, and its
//! icon. The version is the one in scripts/version.txt, so that every program has the same one, as
//! signing asks.
use std::path::{Path, PathBuf};

/// Gives `(program, description)` their details. `more` is resource text for all of them, such as a
/// manifest; the paths in it are read from the desktop's `assets` folder.
pub fn embed(programs: &[(&str, &str)], more: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let assets = root.join("crates/desktop/assets");
    let named = root.join("scripts/version.txt");
    for file in [
        &root.join("crates/windows_details.rs"),
        &named,
        &assets.join("linxterm.ico"),
        &assets.join("linxterm.manifest"),
    ] {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RC");
    let version = std::fs::read_to_string(&named).expect("scripts/version.txt");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for (program, description) in programs {
        let source = out.join(format!("{program}.rc"));
        std::fs::write(
            &source,
            resource(version.trim(), program, description, more),
        )
        .unwrap();
        let output = out.join(format!("{program}.res"));
        let status = std::process::Command::new(resource_compiler())
            .current_dir(&assets)
            .arg("/nologo")
            .arg("/fo")
            .arg(&output)
            .arg(&source)
            .status()
            .expect("Install the Windows SDK resource compiler or set RC to rc.exe");
        assert!(
            status.success(),
            "{program}: its Windows details did not compile"
        );
        println!("cargo:rustc-link-arg-bin={program}={}", output.display());
    }
}

fn resource(version: &str, program: &str, description: &str, more: &str) -> String {
    let numeric = version.split('-').next().unwrap_or_default();
    let mut parts: Vec<u32> = numeric
        .split('.')
        .take(4)
        .map(|part| {
            part.parse()
                .expect("scripts/version.txt starts with numbers")
        })
        .collect();
    parts.resize(4, 0);
    let numbers = parts
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"101 ICON "linxterm.ico"
{more}
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "LinXTerm Project"
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{numeric}"
      VALUE "InternalName", "{program}"
      VALUE "LegalCopyright", "Copyright (c) 2026 Xantor Amnobius. MIT License."
      VALUE "ProductName", "LinXTerm"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}

fn resource_compiler() -> PathBuf {
    if let Some(chosen) = std::env::var_os("RC") {
        return PathBuf::from(chosen);
    }
    let kits =
        std::env::var_os("ProgramFiles(x86)").unwrap_or_else(|| "C:/Program Files (x86)".into());
    let mut found: Vec<PathBuf> = std::fs::read_dir(Path::new(&kits).join("Windows Kits/10/bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|program| program.is_file())
        .collect();
    found.sort();
    found.pop().unwrap_or_else(|| "rc.exe".into())
}
