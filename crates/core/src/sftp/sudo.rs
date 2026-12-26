//! Browsing as root: the server's own `sftp-server`, started through `sudo` on a plain exec channel.
//!
//! `sudo -s` in a terminal changes that shell alone, so a file connection has to ask for itself.
//! Everything else on the connection speaks the same protocol as usual. Only the person starts
//! this, and a sudo password stays in memory just long enough to hand over.
use super::{bounded, Result, Shared};
use russh::ChannelMsg;
use zeroize::Zeroizing;

/// Where systems keep it. `sshd_config` is usually readable only by root, so it cannot be asked.
const SERVER_PATHS: [&str; 6] = [
    "/usr/lib/openssh/sftp-server",
    "/usr/libexec/openssh/sftp-server",
    "/usr/libexec/sftp-server",
    "/usr/lib/ssh/sftp-server",
    "/usr/lib/misc/sftp-server",
    "/usr/sbin/sftp-server",
];
const MOST_ATTEMPTS: usize = 3;
const MOST_ERROR_CHARS: usize = 240;

/// Starts the first one found. A shell can do this before anything reads from the channel.
pub fn server_script() -> String {
    format!(
        r#"for p in {}; do [ -x "$p" ] && exec "$p"; done; echo 'sftp-server was not found' >&2; exit 127"#,
        SERVER_PATHS.join(" ")
    )
}

fn without_password() -> String {
    format!("sudo -n -- sh -c '{}'", server_script())
}

fn with_password() -> String {
    format!("sudo -S -p '' -- sh -c '{}'", server_script())
}

/// What the server said, safe to show: it is remote text, and may hold anything.
fn clean(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let line: String = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MOST_ERROR_CHARS)
        .collect();
    line
}

/// Whether another password could help, as opposed to sudo refusing this user or this channel.
fn wrong_password(message: &str) -> bool {
    let message = message.to_lowercase();
    message.is_empty()
        || message.contains("try again")
        || message.contains("incorrect password")
        || message.contains("authentication failed")
}

/// Runs one short command, and returns its exit status and error text.
async fn check(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
    command: &str,
    input: Option<&str>,
) -> Result<(Option<u32>, String)> {
    let mut channel = bounded(shared, handle.channel_open_session()).await?;
    bounded(shared, channel.exec(true, command)).await?;
    if let Some(input) = input {
        let line = Zeroizing::new(format!("{input}\n"));
        bounded(shared, channel.data(line.as_bytes())).await?;
    }
    bounded(shared, channel.eof()).await?;
    let mut status = None;
    let mut errors = Vec::new();
    let collect = async {
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::ExtendedData { data, .. } if errors.len() < 4096 => {
                    errors.extend_from_slice(&data)
                }
                ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), collect)
        .await
        .map_err(|_| "sudo did not answer in time.".to_string())?;
    Ok((status, clean(&errors)))
}

/// Opens the channel that the file connection then runs on. Reports why rather than falling back,
/// so that nobody believes they are working as root when they are not.
pub(super) async fn open(
    handle: &russh::client::Handle<super::transport::Verifier>,
    shared: &Shared,
    who: &str,
    host: &str,
) -> Result<russh::Channel<russh::client::Msg>> {
    let (status, message) = check(handle, shared, "sudo -n true", None).await?;
    if status == Some(127) {
        return Err("This server has no sudo command.".into());
    }
    let mut password = None;
    if status != Some(0) {
        // A password is not the problem when sudo says this user may not use it at all.
        if !message.is_empty() && refused(&message) {
            return Err(format!("sudo refused: {message}"));
        }
        let mut attempt = 0;
        loop {
            let prefix = if attempt == 0 {
                ""
            } else {
                "That password was not accepted. "
            };
            let answer = shared
                .prompt(
                    "sudo_password",
                    host,
                    &format!("{prefix}Sudo password for {who}@{host}, to browse files as root"),
                    "",
                    false,
                )
                .await?;
            shared.update(|s| s.message = "Checking with sudo…".into());
            let (status, message) =
                check(handle, shared, "sudo -S -p '' -v", Some(&answer)).await?;
            if status == Some(0) {
                password = Some(answer);
                break;
            }
            attempt += 1;
            if !wrong_password(&message) {
                return Err(format!("sudo refused: {message}"));
            }
            if attempt >= MOST_ATTEMPTS {
                return Err("sudo did not accept the password.".into());
            }
        }
        // Accepting it can leave sudo not needing it again, and then it must not be sent, because
        // the file server would read it as the start of its own protocol.
        let (status, _) = check(handle, shared, "sudo -n true", None).await?;
        if status == Some(0) {
            password = None;
        }
    }
    let channel = bounded(shared, handle.channel_open_session()).await?;
    let command = if password.is_some() {
        with_password()
    } else {
        without_password()
    };
    bounded(shared, channel.exec(true, command)).await?;
    if let Some(password) = password {
        let line = Zeroizing::new(format!("{}\n", password.as_str()));
        bounded(shared, channel.data(line.as_bytes())).await?;
    }
    Ok(channel)
}

fn refused(message: &str) -> bool {
    let message = message.to_lowercase();
    [
        "not in the sudoers",
        "not allowed",
        "may not run",
        "must have a tty",
        "tty to run",
        "no tty present",
    ]
    .iter()
    .any(|phrase| message.contains(phrase))
}

/// Without a file server on the far side, the first protocol step fails without saying why.
pub(super) fn start_failed(error: &str) -> String {
    format!(
        "The file server did not start through sudo ({error}). This user may only be allowed certain commands, or this server may keep sftp-server somewhere else."
    )
}
