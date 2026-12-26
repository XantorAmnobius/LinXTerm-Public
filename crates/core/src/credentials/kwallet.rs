//! KDE Wallet through its own `kwallet-query` program, for KDE desktops where the wallet does not
//! also offer the Secret Service. The password goes over standard input, never a command line.
use std::{
    io::Write,
    process::{Command, Stdio},
};
use zeroize::Zeroizing;

const FOLDER: &str = "LinXTerm";
const WALLET: &str = "kdewallet";

fn program() -> String {
    "kwallet-query".into()
}

pub(super) fn available() -> bool {
    cfg!(target_os = "linux")
        && Command::new(program())
            .arg("--help")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

pub(super) fn read(key: &str) -> Result<Option<Zeroizing<String>>, String> {
    let output = Command::new(program())
        .args(["-f", FOLDER, "-r", key, WALLET])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    // It reports a missing entry as a failure, and that cannot be told from a closed wallet.
    if !output.status.success() {
        return Ok(None);
    }
    let text = Zeroizing::new(String::from_utf8_lossy(&output.stdout).to_string());
    let value = text.trim_end_matches(['\r', '\n']);
    Ok((!value.is_empty()).then(|| Zeroizing::new(value.to_owned())))
}

pub(super) fn write(key: &str, value: &str) -> Result<(), String> {
    let mut child = Command::new(program())
        .args(["-f", FOLDER, "-w", key, WALLET])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("The wallet program did not start.")?
        .write_all(value.as_bytes())
        .map_err(|e| e.to_string())?;
    if child.wait().map_err(|e| e.to_string())?.success() {
        Ok(())
    } else {
        Err("KDE Wallet refused the password. Is the wallet open?".into())
    }
}
