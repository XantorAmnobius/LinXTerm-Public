//! Terminal folder reports are advisory remote data, never shell commands.
use serde::Serialize;
/// Explicitly copied/run by the user at an idle Bash prompt. No dotfiles are changed.
/// Preserve existing scalar/array PROMPT_COMMAND entries; installation is idempotent.
pub const BASH_SETUP: &str = r#"if [ -n "${BASH_VERSION-}" ]; then __linxterm_folder_report() { local p="$PWD"; p="${p//%/%25}"; p="${p// /%20}"; p="${p//#/%23}"; p="${p//\?/%3F}"; p="${p//;/%3B}"; printf '\033]7;file://%s%s\007' "$HOSTNAME" "$p"; }; if [[ ! "${PROMPT_COMMAND[*]-}" == *'__linxterm_folder_report'* ]]; then PROMPT_COMMAND+=(__linxterm_folder_report); fi; __linxterm_folder_report; else printf 'Folder reporting setup requires Bash.\n'; fi"#;
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub host: String,
    pub path: String,
    pub sequence: u64,
}
pub(crate) fn parse(value: &[u8]) -> Option<(String, String)> {
    if value.len() > 8192 {
        return None;
    }
    let value = std::str::from_utf8(value).ok()?.strip_prefix("file://")?;
    let slash = value.find('/')?;
    let host = &value[..slash];
    if host.len() > 255
        || host
            .chars()
            .any(|c| !c.is_ascii_alphanumeric() && !".-_:[]".contains(c))
    {
        return None;
    }
    let encoded = &value[slash..];
    // Query/fragment delimiters must be escaped by the reporting shell.
    if encoded.contains(['?', '#']) {
        return None;
    }
    let mut bytes = Vec::new();
    let mut input = encoded.bytes();
    while let Some(b) = input.next() {
        bytes.push(if b == b'%' {
            let a = (input.next()? as char).to_digit(16)?;
            let b = (input.next()? as char).to_digit(16)?;
            (a * 16 + b) as u8
        } else {
            b
        });
    }
    let path = String::from_utf8(bytes).ok()?;
    if !path.starts_with('/') || path.chars().any(char::is_control) {
        return None;
    }
    Some((host.to_ascii_lowercase(), path))
}
