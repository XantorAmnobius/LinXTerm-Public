use super::*;
use russh::{
    client,
    keys::{
        self, agent::client::AgentClient, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate,
    },
};
use tokio::io::{AsyncRead, AsyncWrite};

pub(super) struct Verifier {
    shared: Arc<Shared>,
    host: String,
    port: u16,
    known_hosts: PathBuf,
}
impl client::Handler for Verifier {
    type Error = russh::Error;
    /// Only a port this connection asked for is accepted; dropping `reply` rejects the rest.
    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> std::result::Result<(), Self::Error> {
        let expected = {
            let inner = self.shared.inner.lock().unwrap();
            inner
                .snapshot
                .forwards
                .iter()
                .any(|f| f.kind == "remote" && u32::from(f.port) == connected_port)
        };
        if expected {
            reply.accept().await;
            let _ = self.shared.forward_incoming.send(forward::Incoming {
                channel,
                port: connected_port,
            });
        }
        Ok(())
    }
    async fn check_server_key(
        &mut self,
        offered: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let result=async {
            if offered.certificate().is_some(){return Err("SFTP host certificates/CA policy are not supported yet. Use a server offering a pinned public host key.".into());}
            let key=offered.public_key();
            if let Ok(metadata)=std::fs::metadata(&self.known_hosts) {
                if metadata.len()>8*1024*1024{return Err("The known_hosts file exceeds the 8 MiB safety limit.".into());}
                let text=std::fs::read_to_string(&self.known_hosts).map_err(|e|format!("Cannot read known_hosts: {e}"))?;
                for line in text.lines().filter(|l|l.split_whitespace().next()==Some("@revoked")) {
                    if line.split_whitespace().nth(3).and_then(|v|keys::parse_public_key_base64(v).ok()).is_some_and(|v|v==key){return Err("The SFTP server's host key is revoked. Connection refused.".into());}
                }
            } else if let Err(error)=std::fs::metadata(&self.known_hosts) {if error.kind()!=std::io::ErrorKind::NotFound{return Err(format!("Cannot read the SSH known_hosts file: {error}"));}}
            let recorded=super::known_hosts::recorded(&self.known_hosts,&self.host,self.port)?;
            let remember=|shared:&Shared|{if let Ok(text)=key.to_openssh(){let mut parts=text.split(' ');if let (Some(kind),Some(data))=(parts.next(),parts.next()){shared.inner.lock().unwrap().host_key=Some(format!("{kind} {data}"));}}};
            if recorded.contains(&key){remember(&self.shared);return Ok(true);}
            if !recorded.is_empty(){return Err("The SFTP host key differs from the saved SSH host key. Connection refused before authentication; verify the change with the administrator.".into());}
            let fingerprint=key.fingerprint(HashAlg::Sha256).to_string();
            let answer=self.shared.prompt("host_key",&format!("{}:{}",self.host,self.port),"This computer does not know this SSH server's key yet. Compare its fingerprint with the one the server's administrator gives. Remembering it saves it in known_hosts, as ssh does; accepting it once does not.",&fingerprint,false).await?;
            // The person's own choice: agents' answers never get here with it.
            if answer.as_str()=="accept_always"{super::known_hosts::remember(&self.known_hosts,&self.host,self.port,&key)?;}
            let accepted=matches!(answer.as_str(),"accept_once"|"accept_always");
            if accepted{remember(&self.shared);}
            Ok(accepted)
        }.await;
        result.map_err(|error: String| {
            self.shared.update(|s| s.message = error.clone());
            russh::Error::IO(std::io::Error::other(error))
        })
    }
}
/// The library's own key exchanges in its order, then the ones OpenSSH also offers and the library
/// leaves out: a server that allows only NIST curves or the larger groups answers `ssh`, so the
/// Files panel must reach it too. The names that are no key exchange stay last.
fn key_exchanges(standard: &[russh::kex::Name]) -> Vec<russh::kex::Name> {
    use russh::kex;
    let is_flag = |name: &&kex::Name| {
        let text: &str = name.as_ref();
        text.starts_with("ext-info-") || text.starts_with("kex-strict-")
    };
    let mut all: Vec<_> = standard.iter().filter(|n| !is_flag(n)).copied().collect();
    for name in [
        kex::ECDH_SHA2_NISTP256,
        kex::ECDH_SHA2_NISTP384,
        kex::ECDH_SHA2_NISTP521,
        kex::DH_G16_SHA512,
        kex::DH_G18_SHA512,
        kex::DH_G17_SHA512,
        kex::DH_G15_SHA512,
    ] {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all.extend(standard.iter().filter(is_flag).copied());
    all
}
fn config(
    session: &Session,
    host: &str,
    port: u16,
    known_hosts: &std::path::Path,
) -> Arc<client::Config> {
    let Settings::Ssh { options, .. } = &session.settings else {
        unreachable!()
    };
    let mut config = client::Config::default();
    config.keepalive_interval = Some(Duration::from_secs(u64::from(
        options
            .server_alive_interval
            .max(crate::options::STANDARD_KEEPALIVE),
    )));
    config.keepalive_max = 3;
    config.preferred.kex = std::borrow::Cow::Owned(key_exchanges(&config.preferred.kex));
    config.preferred.compression = std::borrow::Cow::Owned(if options.compression {
        vec![russh::compression::ZLIB_LEGACY, russh::compression::NONE]
    } else {
        vec![russh::compression::NONE]
    });
    // Match OpenSSH's known-host algorithm preference. A server can legitimately
    // offer several host keys; prefer an independently pinned algorithm without
    // accepting a different key or weakening the verifier below.
    if let Ok(recorded) = super::known_hosts::recorded(known_hosts, host, port) {
        if !recorded.is_empty() {
            let mut algorithms = config.preferred.key.to_vec();
            algorithms.sort_by_key(|algorithm| {
                !recorded.iter().any(|key| {
                    let saved = key.algorithm();
                    saved == *algorithm
                        || (matches!(saved, keys::Algorithm::Rsa { .. })
                            && matches!(algorithm, keys::Algorithm::Rsa { .. }))
                })
            });
            config.preferred.key = std::borrow::Cow::Owned(algorithms);
        }
    }
    Arc::new(config)
}
async fn over_stream<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    stream: S,
    session: &Session,
    host: String,
    port: u16,
    known_hosts: PathBuf,
    shared: Arc<Shared>,
) -> Result<client::Handle<Verifier>> {
    let config = config(session, &host, port, &known_hosts);
    let verifier = Verifier {
        shared: shared.clone(),
        host,
        port,
        known_hosts,
    };
    tokio::select! {_=shared.cancelled()=>Err("Connection cancelled.".into()), result=tokio::time::timeout(Duration::from_secs(200),client::connect_stream(config,stream,verifier))=>result.map_err(|_|"SSH handshake timed out.".to_string())?.map_err(|e|e.to_string())}
}
async fn tcp(
    host: &str,
    port: u16,
    session: &Session,
    shared: &Shared,
) -> Result<tokio::net::TcpStream> {
    let Settings::Ssh { options, .. } = &session.settings else {
        unreachable!()
    };
    let seconds = if options.connect_timeout == 0 {
        15
    } else {
        options.connect_timeout
    };
    if let Some(proxy) = &options.proxy {
        let password = if proxy.needs_password() {
            Some(
                shared
                    .prompt("proxy_password", &proxy.host, &proxy.prompt(), "", false)
                    .await?,
            )
        } else {
            None
        };
        let connect =
            crate::proxy::connect(proxy, host, port, password.as_ref().map(|p| p.as_str()));
        return tokio::select! {
            _ = shared.cancelled() => Err("Connection cancelled.".into()),
            result = tokio::time::timeout(Duration::from_secs(u64::from(seconds)), connect) => {
                result.map_err(|_| "The proxy did not connect in time.".to_string())?
            }
        }
        .map(patient);
    }
    tokio::select! {_=shared.cancelled()=>Err("Connection cancelled.".into()), result=tokio::time::timeout(Duration::from_secs(u64::from(seconds)),tokio::net::TcpStream::connect((host,port)))=>result.map_err(|_|"SFTP connection timed out.".to_string())?.map_err(|e|format!("Cannot reach {host}:{port}: {e}"))}.map(patient)
}

/// Windows gives up on a TCP connection after about 20 seconds of data the other side has not
/// acknowledged. A download keeps requests in flight, so a short network drop during it ended the
/// file connection. The SSH keep-alive above decides
/// instead: it ends a connection that stopped answering after its missed answers.
fn patient(stream: tokio::net::TcpStream) -> tokio::net::TcpStream {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Networking::WinSock::{setsockopt, IPPROTO_TCP, TCP_MAXRT};
        let seconds: u32 = 300;
        // SAFETY: the socket is open for the duration of the call, and the value is a u32 as TCP_MAXRT expects.
        unsafe {
            setsockopt(
                stream.as_raw_socket() as usize,
                IPPROTO_TCP,
                TCP_MAXRT,
                (&seconds as *const u32).cast(),
                std::mem::size_of::<u32>() as i32,
            );
        }
    }
    stream
}
pub(super) async fn connect(
    session: &Session,
    known_hosts: Option<PathBuf>,
    shared: Arc<Shared>,
) -> Result<(client::Handle<Verifier>, Option<client::Handle<Verifier>>)> {
    let Settings::Ssh { options, .. } = &session.settings else {
        unreachable!()
    };
    let known = known_hosts.unwrap_or_else(|| {
        std::env::home_dir()
            .unwrap_or_default()
            .join(".ssh/known_hosts")
    });
    if !known.is_absolute() {
        return Err("Cannot locate an absolute SSH known_hosts path.".into());
    }
    let host = session.host.trim_matches(['[', ']']).to_string();
    let username = shared.inner.lock().unwrap().snapshot.username.clone();
    let (mut handle, gateway) = if options.jump_host.is_empty() {
        let stream = tcp(&host, session.port, session, &shared).await?;
        (
            over_stream(
                stream,
                session,
                host.clone(),
                session.port,
                known,
                shared.clone(),
            )
            .await?,
            None,
        )
    } else {
        let (jump_user, jump_host, jump_port) = parse_jump(&options.jump_host, &username)?;
        let stream = tcp(&jump_host, jump_port, session, &shared).await?;
        let mut gateway = over_stream(
            stream,
            session,
            jump_host.clone(),
            jump_port,
            known.clone(),
            shared.clone(),
        )
        .await?;
        authenticate(
            &mut gateway,
            session,
            &jump_user,
            &jump_host,
            jump_port,
            &shared,
        )
        .await?;
        let channel = bounded(
            &shared,
            gateway.channel_open_direct_tcpip(&host, u32::from(session.port), "127.0.0.1", 0),
        )
        .await?;
        (
            over_stream(
                channel.into_stream(),
                session,
                host.clone(),
                session.port,
                known,
                shared.clone(),
            )
            .await?,
            Some(gateway),
        )
    };
    authenticate(
        &mut handle,
        session,
        &username,
        &host,
        session.port,
        &shared,
    )
    .await?;
    Ok((handle, gateway))
}
pub(super) fn parse_jump(value: &str, default_user: &str) -> Result<(String, String, u16)> {
    let (user, endpoint) = value.split_once('@').unwrap_or((default_user, value));
    let (host, port) = if let Some(rest) = endpoint.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').ok_or("Invalid jump host.")?;
        (
            host,
            if tail.is_empty() {
                22
            } else {
                tail.strip_prefix(':')
                    .ok_or("Invalid jump host port.")?
                    .parse()
                    .map_err(|_| "Invalid jump host port.")?
            },
        )
    } else if endpoint.matches(':').count() == 1 {
        let (host, port) = endpoint.rsplit_once(':').unwrap();
        (host, port.parse().map_err(|_| "Invalid jump host port.")?)
    } else {
        (endpoint, 22)
    };
    if host.is_empty() || port == 0 {
        return Err("Invalid jump host.".into());
    }
    Ok((user.into(), host.into(), port))
}
async fn key_auth(
    handle: &mut client::Handle<Verifier>,
    path: &std::path::Path,
    explicit: bool,
    user: &str,
    host: &str,
    shared: &Shared,
) -> Result<bool> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 1024 * 1024 {
        return Err("The identity file exceeds 1 MiB.".into());
    }
    let secret = Zeroizing::new(
        std::fs::read_to_string(path).map_err(|e| format!("Cannot read identity file: {e}"))?,
    );
    let key = match keys::decode_secret_key(&secret, None) {
        Ok(key) => key,
        Err(keys::Error::KeyIsEncrypted) if explicit => {
            let cached = shared
                .credentials
                .as_ref()
                .and_then(|c| c.get(&crate::credentials::key_key(&path.to_string_lossy())));
            let pass = if let Some(value) = cached {
                value
            } else {
                shared
                    .prompt(
                        "passphrase",
                        host,
                        &format!("Passphrase for {}", path.display()),
                        "",
                        false,
                    )
                    .await?
            };
            keys::decode_secret_key(&secret, Some(&pass))
                .map_err(|_| "Cannot unlock the selected private key.".to_string())?
        }
        Err(_) if !explicit => return Ok(false),
        Err(e) => return Err(format!("Cannot load the selected private key: {e}")),
    };
    let hash = bounded(shared, handle.best_supported_rsa_hash())
        .await?
        .flatten();
    Ok(bounded(
        shared,
        handle.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)),
    )
    .await?
    .success())
}
async fn agent_auth(
    handle: &mut client::Handle<Verifier>,
    user: &str,
    shared: &Shared,
) -> Result<bool> {
    #[cfg(unix)]
    let agent = bounded(shared, AgentClient::connect_env()).await;
    #[cfg(windows)]
    let agent = bounded(
        shared,
        AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent"),
    )
    .await;
    let Ok(mut agent) = agent else {
        return Ok(false);
    };
    let identities = bounded(shared, agent.request_identities()).await?;
    let hash = bounded(shared, handle.best_supported_rsa_hash())
        .await?
        .flatten();
    for identity in identities.into_iter().take(3) {
        let keys::agent::AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        if bounded(
            shared,
            handle.authenticate_publickey_with(user, key, hash, &mut agent),
        )
        .await?
        .success()
        {
            return Ok(true);
        }
    }
    Ok(false)
}
async fn authenticate(
    handle: &mut client::Handle<Verifier>,
    session: &Session,
    user: &str,
    host: &str,
    port: u16,
    shared: &Shared,
) -> Result<()> {
    let auth = bounded(shared, handle.authenticate_none(user)).await?;
    if auth.success() {
        return Ok(());
    }
    let russh::client::AuthResult::Failure {
        remaining_methods, ..
    } = auth
    else {
        unreachable!()
    };
    let Settings::Ssh { identity_file, .. } = &session.settings else {
        unreachable!()
    };
    if remaining_methods.contains(&russh::MethodKind::PublicKey) {
        if let Some(path) = identity_file {
            if key_auth(handle, std::path::Path::new(path), true, user, host, shared).await? {
                return Ok(());
            }
        }
        if agent_auth(handle, user, shared).await.unwrap_or(false) {
            return Ok(());
        }
        if identity_file.is_none() {
            if let Some(root) = std::env::home_dir() {
                for name in ["id_ed25519", "id_ecdsa", "id_rsa"] {
                    let path = root.join(".ssh").join(name);
                    if path.is_file()
                        && key_auth(handle, &path, false, user, host, shared)
                            .await
                            .unwrap_or(false)
                    {
                        return Ok(());
                    }
                }
            }
        }
    }
    if remaining_methods.contains(&russh::MethodKind::Password) {
        if let Some(password) = shared
            .credentials
            .as_ref()
            .and_then(|c| c.get(&crate::credentials::password_key(host, port, user)))
        {
            if bounded(
                shared,
                handle.authenticate_password(user, password.as_str()),
            )
            .await?
            .success()
            {
                return Ok(());
            }
        }
        for attempt in 0..3 {
            let password = shared
                .prompt(
                    "password",
                    host,
                    &format!(
                        "{}Password for {user}@{host}",
                        if attempt == 0 {
                            ""
                        } else {
                            "Authentication failed. "
                        }
                    ),
                    "",
                    false,
                )
                .await?;
            if bounded(
                shared,
                handle.authenticate_password(user, password.as_str()),
            )
            .await?
            .success()
            {
                return Ok(());
            }
        }
    }
    if remaining_methods.contains(&russh::MethodKind::KeyboardInteractive) {
        let mut response = bounded(
            shared,
            handle.authenticate_keyboard_interactive_start(user, None),
        )
        .await?;
        for _ in 0..8 {
            match response {
                client::KeyboardInteractiveAuthResponse::Success => return Ok(()),
                client::KeyboardInteractiveAuthResponse::Failure { .. } => break,
                client::KeyboardInteractiveAuthResponse::InfoRequest {
                    name,
                    instructions,
                    prompts,
                } => {
                    if prompts.len() > 8 {
                        return Err(
                            "The server requested too many authentication responses.".into()
                        );
                    }
                    let mut answers = vec![];
                    for prompt in prompts {
                        answers.push(
                            shared
                                .prompt(
                                    "keyboard_interactive",
                                    host,
                                    &format!("{name}\n{instructions}\n{}", prompt.prompt),
                                    "",
                                    prompt.echo,
                                )
                                .await?
                                .to_string(),
                        );
                    }
                    response = bounded(
                        shared,
                        handle.authenticate_keyboard_interactive_respond(answers),
                    )
                    .await?;
                }
            }
        }
    }
    Err("SFTP authentication failed. Check the username, key or password and reconnect.".into())
}
