//! Copies the servers make themselves, so that the files do not pass through this computer: within
//! one server with `cp`, and from one server to another with that server's own `scp`. A person
//! chooses it for each copy. The server signs in to the other with a key of its own; LinXTerm gives
//! it nothing secret, only the other server's host key that LinXTerm has already checked, so that
//! the server talks to the same machine LinXTerm does.
use super::*;
use russh::ChannelMsg;

/// The other server, as this computer reaches it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CopyTarget {
    pub host: String,
    #[serde(default = "ssh_port")]
    pub port: u16,
    pub user: String,
    /// A key file on the copying server, for signing in to the other; empty for its usual keys.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub identity: String,
    /// The other server's host key as LinXTerm checked it ("type base64"); empty to leave it to
    /// the copying server's own known hosts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host_key: String,
}

fn ssh_port() -> u16 {
    22
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Characters a destination may have when the other server's scp is old enough to read the path
/// with its shell.
fn plain(path: &str) -> bool {
    path.chars()
        .all(|c| c.is_ascii_alphanumeric() || "._/+=,@%~-".contains(c))
}

impl CopyTarget {
    pub(super) fn validate(&self) -> Result<()> {
        let host = self.host.trim_start_matches('[').trim_end_matches(']');
        if host.is_empty()
            || host.len() > 253
            || host.starts_with('-')
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c))
        {
            return Err("The other server's name cannot be passed to scp.".into());
        }
        if self.port == 0 {
            return Err("The other server's port is missing.".into());
        }
        if self.user.is_empty()
            || self.user.len() > 64
            || self.user.starts_with('-')
            || !self
                .user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-\\".contains(c))
        {
            return Err("Give the account on the other server.".into());
        }
        if self.identity.contains(['\0', '\n', '\r']) || self.identity.len() > 4096 {
            return Err("The key file's path cannot be used.".into());
        }
        if !self.host_key.is_empty() {
            let mut parts = self.host_key.split(' ');
            let ok = matches!(
                (parts.next(), parts.next(), parts.next()),
                (Some(kind), Some(key), None)
                    if !kind.is_empty() && kind.len() < 64
                        && kind.chars().all(|c| c.is_ascii_alphanumeric() || "@.-".contains(c))
                        && !key.is_empty() && key.len() < 16384
                        && key.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
            );
            if !ok {
                return Err("The other server's host key is not in the form type and key.".into());
            }
        }
        Ok(())
    }
    /// The host as scp needs it: an IPv6 address in brackets.
    fn host_for_scp(&self) -> String {
        let bare = self.host.trim_start_matches('[').trim_end_matches(']');
        if bare.contains(':') {
            format!("[{bare}]")
        } else {
            bare.to_string()
        }
    }
    /// A known_hosts line naming the host as scp will.
    fn known_line(&self) -> String {
        let bare = self.host.trim_start_matches('[').trim_end_matches(']');
        let name = if self.port == 22 {
            bare.to_string()
        } else {
            format!("[{bare}]:{}", self.port)
        };
        format!("{name} {}", self.host_key)
    }
}

/// Exit statuses of the scripts, beside the tools' own.
const NO_TOOL: u32 = 127;
const NOT_PLAIN: u32 = 126;

/// Run by `sh` on the copying server. The tool runs in the background so that its process can be
/// stopped, and the temporary known-hosts file is removed however it ends.
pub(super) fn script(sources: &[String], destination: &str, to: Option<&CopyTarget>) -> String {
    let names = sources
        .iter()
        .map(|s| quote(s))
        .collect::<Vec<_>>()
        .join(" ");
    let inner = match to {
        None => format!(
            "command -v cp >/dev/null 2>&1 || exit {NO_TOOL}; cp -R -p -- {names} {} & echo $!; wait $!",
            quote(destination)
        ),
        Some(target) => {
            let mut options = String::from(
                "-r -p -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=20",
            );
            options.push_str(&format!(" -P {}", target.port));
            if !target.identity.is_empty() {
                options.push_str(&format!(
                    " -i {} -o IdentitiesOnly=yes",
                    quote(&target.identity)
                ));
            }
            let known = if target.host_key.is_empty() {
                String::new()
            } else {
                format!(
                    "k=$(mktemp) || exit 1; printf '%s\\n' {} > \"$k\"; ",
                    quote(&target.known_line())
                )
            };
            let use_known = if target.host_key.is_empty() {
                ""
            } else {
                " -o UserKnownHostsFile=\"$k\" -o GlobalKnownHostsFile=/dev/null"
            };
            // scp from OpenSSH 8.7 on takes -s, which sends the path as it is; an older scp hands
            // it to the other server's shell, so only a plain path goes that way.
            let remote = format!("{}@{}:", target.user, target.host_for_scp());
            let plain_destination = plain(destination);
            format!(
                "command -v scp >/dev/null 2>&1 || exit {NO_TOOL}; umask 077; \
                 if scp -s 2>&1 | grep -qi 'option -- s'; then m=; {check} else m=-s; fi; \
                 {known}scp $m {options}{use_known} -- {names} {remote}{dest} & echo $!; wait $!; s=$?; \
                 {cleanup}exit $s",
                check = if plain_destination {
                    String::new()
                } else {
                    format!("exit {NOT_PLAIN};")
                },
                dest = quote(destination),
                cleanup = if target.host_key.is_empty() {
                    ""
                } else {
                    "rm -f \"$k\"; "
                },
            )
        }
    };
    format!("sh -c {}", quote(&inner))
}

/// The end of what the tools wrote, where their reason is.
fn tidy(errors: &[u8]) -> String {
    let text: Vec<char> = String::from_utf8_lossy(errors)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text[text.len().saturating_sub(400)..]
        .iter()
        .collect::<String>()
        .trim()
        .to_string()
}

fn base_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

pub(super) async fn run(
    handle: &russh::client::Handle<super::transport::Verifier>,
    raw: &RawSftpSession,
    shared: &Shared,
    sources: &[String],
    destination: &str,
    to: Option<&CopyTarget>,
) -> Result<()> {
    let count = sources.len();
    let what = if count == 1 {
        format!("“{}”", base_name(&sources[0]))
    } else {
        format!("{count} items")
    };
    if to.is_none() {
        for source in sources {
            let name = base_name(source);
            if name.is_empty() || name == "." || name == ".." {
                return Err("Choose files and folders, not the folder itself.".into());
            }
            let target = remote_join(destination, name)?;
            if target == *source
                || target.starts_with(&format!("{}/", source.trim_end_matches('/')))
            {
                return Err("A folder cannot go inside itself.".into());
            }
            if transfer::existing(raw, shared, &target).await?.is_some() {
                return Err(format!(
                    "{name} is already in that folder, so the server copied nothing. Copy through this computer to choose what happens to names already there."
                ));
            }
        }
    }
    shared.update(|s| {
        s.job.message = match to {
            None => format!("The server is copying {what}…"),
            Some(t) => format!("The server is sending {what} to {}…", t.host),
        };
        s.job.item_count = count as u64;
    });
    let mut channel = bounded(shared, handle.channel_open_session()).await?;
    bounded(shared, channel.exec(true, script(sources, destination, to))).await?;
    bounded(shared, channel.eof()).await?;
    let mut pid = String::new();
    let mut errors = Vec::new();
    let mut status = None;
    let stopped = loop {
        tokio::select! { biased;
            _ = shared.cancelled() => break true,
            message = channel.wait() => match message {
                Some(ChannelMsg::Data { data }) if pid.len() < 32 => pid.push_str(&String::from_utf8_lossy(&data)),
                Some(ChannelMsg::ExtendedData { data, .. }) => {errors.extend_from_slice(&data); if errors.len() > 16384 { errors.drain(..errors.len() - 8192); }}
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                Some(ChannelMsg::Close) | None => break false,
                _ => {}
            },
        }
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
        return Err(
            "The copy was stopped. What the server had copied by then stays where it arrived."
                .into(),
        );
    }
    let text = tidy(&errors);
    let result = match status {
        Some(0) => Ok(()),
        Some(NO_TOOL) => Err(match to {
            None => "This server has no cp, so it cannot copy by itself. Copy through this computer instead.".to_string(),
            Some(_) => "This server has no scp, so it cannot send files by itself. Copy through this computer instead.".to_string(),
        }),
        Some(NOT_PLAIN) => Err("This server's scp is older than OpenSSH 8.7, and would hand the destination to the other server's shell, so it is used only for plain folder names. Copy through this computer instead.".into()),
        _ if text.contains("not recognized") || text.contains("is not recognised") => Err(
            "This server has no POSIX shell (it may run Windows), so it cannot copy by itself. Copy through this computer instead.".into(),
        ),
        Some(255) | Some(1) if to.is_some() && (text.contains("Host key verification failed") || text.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")) => Err(format!(
            "This server does not reach the same {} that LinXTerm checked, or does not know its host key, so nothing was sent. Copy through this computer instead.",
            to.map(|t| t.host.as_str()).unwrap_or("")
        )),
        Some(255) | Some(1) if to.is_some() && (text.contains("Permission denied") || text.contains("publickey")) => Err(format!(
            "This server could not sign in to {} by itself: it needs a key of its own there. Copy through this computer instead.",
            to.map(|t| t.host.as_str()).unwrap_or("")
        )),
        other => Err(if text.is_empty() {
            format!("The server could not copy it (exit {other:?}).")
        } else {
            format!("The server could not copy it: {text}")
        }),
    };
    result?;
    shared.update(|s| {
        s.job.completed = count as u64;
        s.job.message = match to {
            None => format!("The server copied {what}."),
            Some(t) => format!("The server sent {what} to {}.", t.host),
        };
    });
    let shown = shared.inner.lock().unwrap().snapshot.path.clone();
    if to.is_none() && shown == destination {
        list(raw, shared, destination).await?;
    }
    Ok(())
}
