//! Starting LinXTerm's file share bridge (`linxterm-smb`) for one file panel.
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Where to sign in. Held for this connection only and never saved.
#[derive(serde::Serialize)]
pub struct ShareTarget {
    pub host: String,
    pub port: u16,
    /// The share to open first; without one, the bridge lists the computer's shares.
    pub share: Option<String>,
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for ShareTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShareTarget")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("share", &self.share)
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

pub type Stream = tokio::io::Join<tokio::process::ChildStdout, tokio::process::ChildStdin>;

/// The bridge's first answer is one short line.
const MOST_ANSWER: usize = 2048;

/// Starts the bridge, gives it the settings and waits for it to sign in. The stream then
/// speaks SFTP; dropping the child ends it.
pub async fn start(
    program: &Path,
    target: &ShareTarget,
) -> Result<(Stream, tokio::process::Child), String> {
    let mut command = tokio::process::Command::new(program);
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn().map_err(|e| {
        format!(
            "LinXTerm's file share bridge ({}) could not start: {e}",
            program.display()
        )
    })?;
    let mut input = child
        .stdin
        .take()
        .ok_or("The file share bridge has no input.")?;
    let mut output = child
        .stdout
        .take()
        .ok_or("The file share bridge has no output.")?;
    let mut line = serde_json::to_vec(target).map_err(|e| e.to_string())?;
    line.push(b'\n');
    let settings = input.write_all(&line).await.and(input.flush().await);
    // The copy with the password is not kept.
    line.iter_mut().for_each(|b| *b = 0);
    settings.map_err(|e| format!("The file share bridge stopped: {e}"))?;
    let mut answer = Vec::new();
    let read = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        loop {
            let byte = output.read_u8().await?;
            if byte == b'\n' || answer.len() >= MOST_ANSWER {
                return Ok::<_, std::io::Error>(());
            }
            answer.push(byte);
        }
    })
    .await;
    let answer = String::from_utf8_lossy(&answer).into_owned();
    match read {
        Err(_) => {
            return Err("The remote computer's file shares did not answer within a minute.".into())
        }
        Ok(Err(_)) if answer.is_empty() => {
            return Err("The file share bridge ended before it signed in.".into())
        }
        _ => {}
    }
    if answer != "OK" {
        let reason: String = answer
            .strip_prefix("ERR ")
            .unwrap_or("The file share bridge did not sign in.")
            .chars()
            .filter(|c| !c.is_control())
            .take(500)
            .collect();
        return Err(reason);
    }
    Ok((tokio::io::join(output, input), child))
}
