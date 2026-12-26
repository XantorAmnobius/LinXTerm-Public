//! A download fetched by the connected system itself, with curl or wget, for large public files that
//! need not pass through this computer. It cannot use a browser's sign-ins, and a person starts it.
use super::*;
use russh::ChannelMsg;

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Run by `sh`, whichever shell the account logs in with. The tool runs in the background so that
/// its process can be stopped. What it fetched is moved into place only once it has all arrived.
fn script(url: &str, temporary: &str) -> String {
    let (url, part) = (quote(url), quote(temporary));
    let inner = format!(
        "if command -v curl >/dev/null 2>&1; then curl -fsSL --proto '=http,https' -o {part} -- {url} & \
         elif command -v wget >/dev/null 2>&1; then wget -q -O {part} -- {url} & \
         else exit 127; fi; echo $!; wait $!"
    );
    format!("sh -c {}", quote(&inner))
}

fn tidy(errors: &[u8]) -> String {
    String::from_utf8_lossy(errors)
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .take(400)
        .collect()
}

pub(super) async fn run(
    handle: &russh::client::Handle<super::transport::Verifier>,
    raw: &RawSftpSession,
    shared: &Shared,
    url: &str,
    folder: &str,
    name: &str,
) -> Result<()> {
    let address = crate::browser::parse_address(url)?;
    let safe = crate::browser::safe_file_name(name);
    let destination = remote_join(folder, &safe)?;
    if transfer::existing(raw, shared, &destination)
        .await?
        .is_some()
    {
        return Err(format!(
            "{safe} is already in that folder, so nothing was fetched."
        ));
    }
    let temporary = remote_join(folder, &transfer::temporary_name())?;
    let mut channel = bounded(shared, handle.channel_open_session()).await?;
    bounded(shared, channel.exec(true, script(&address.url, &temporary))).await?;
    bounded(shared, channel.eof()).await?;
    let mut pid = String::new();
    let mut errors = Vec::new();
    let mut status = None;
    let mut measure = tokio::time::interval(Duration::from_secs(1));
    let stopped = loop {
        tokio::select! { biased;
            _ = shared.cancelled() => break true,
            message = channel.wait() => match message {
                Some(ChannelMsg::Data { data }) if pid.len() < 32 => pid.push_str(&String::from_utf8_lossy(&data)),
                Some(ChannelMsg::ExtendedData { data, .. }) if errors.len() < 4096 => errors.extend_from_slice(&data),
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                Some(ChannelMsg::Close) | None => break false,
                _ => {}
            },
            _ = measure.tick() => {
                if let Ok(Some(attrs)) = tokio::time::timeout(Duration::from_secs(5), transfer::existing(raw, shared, &temporary)).await.unwrap_or(Ok(None)).map(Ok::<_, String>).unwrap_or(Ok(None)) {
                    transfer::progress(shared, attrs.size.unwrap_or(0), None);
                }
            },
        }
    };
    let remove = |path: String| async move {
        let _ = tokio::time::timeout(Duration::from_secs(5), raw.remove(path)).await;
    };
    if stopped {
        // The cancel flag would stop these requests too, so they go straight to the connection.
        let number: String = pid.trim().chars().filter(char::is_ascii_digit).collect();
        if !number.is_empty() {
            if let Ok(mut other) = handle.channel_open_session().await {
                let _ = other.exec(true, format!("kill {number}")).await;
                let _ = other.eof().await;
                let _ = tokio::time::timeout(Duration::from_secs(3), async {
                    while other.wait().await.is_some() {}
                })
                .await;
            }
        }
        remove(temporary).await;
        return Err("The fetch was stopped; what had arrived was removed.".into());
    }
    match status {
        Some(0) => {}
        Some(127) => {
            remove(temporary).await;
            return Err("Neither curl nor wget is installed on that system.".into());
        }
        other => {
            remove(temporary).await;
            let text = tidy(&errors);
            return Err(if text.trim().is_empty() {
                format!("The system could not fetch it (exit {other:?}).")
            } else {
                format!("The system could not fetch it: {}", text.trim())
            });
        }
    }
    if let Err(error) = bounded(shared, raw.rename(temporary.clone(), destination)).await {
        remove(temporary).await;
        return Err(error);
    }
    let shown = shared.inner.lock().unwrap().snapshot.path.clone();
    if shown == folder {
        list(raw, shared, folder).await?;
    }
    Ok(())
}
