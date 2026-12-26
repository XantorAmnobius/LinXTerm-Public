//! linxterm-smb: a Windows computer's file shares, served as SFTP on standard input and output.
//!
//! LinXTerm starts it for one file panel and talks to it over pipes; it opens no port. The first
//! line on standard input is JSON naming the computer, port, share and account, with the
//! password, which therefore never appears on a command line. It answers one line, `OK` or
//! `ERR <reason>`, then speaks SFTP until standard input ends.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod shares;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The settings line is short; anything longer is not LinXTerm talking.
const MOST_SETTINGS: usize = 8192;

async fn settings(input: &mut tokio::io::Stdin) -> Result<shares::Target, String> {
    // Byte by byte, so nothing after the line is taken from the SFTP stream.
    let mut line = Vec::new();
    loop {
        let byte = input
            .read_u8()
            .await
            .map_err(|_| "No settings were given.".to_string())?;
        if byte == b'\n' {
            break;
        }
        if line.len() >= MOST_SETTINGS {
            return Err("The settings line is too long.".into());
        }
        line.push(byte);
    }
    serde_json::from_slice(&line).map_err(|e| format!("The settings are not valid: {e}"))
}

#[tokio::main]
async fn main() {
    let mut input = tokio::io::stdin();
    let mut output = tokio::io::stdout();
    let answer = match settings(&mut input).await {
        Ok(target) => shares::Shares::connect(target).await,
        Err(error) => Err(error),
    };
    let shares = match answer {
        Ok(shares) => shares,
        Err(error) => {
            let reason = error.replace(['\r', '\n'], " ");
            let _ = output.write_all(format!("ERR {reason}\n").as_bytes()).await;
            let _ = output.flush().await;
            std::process::exit(1);
        }
    };
    if output.write_all(b"OK\n").await.is_err() || output.flush().await.is_err() {
        std::process::exit(1);
    }
    // The server runs as a task of its own and drops the stream when the client goes; the
    // bridge ends then.
    let (done, ended) = tokio::sync::oneshot::channel::<()>();
    let stream = Watched {
        inner: tokio::io::join(input, output),
        _done: done,
    };
    russh_sftp::server::run(stream, shares).await;
    let _ = ended.await;
}

/// A stream that tells, by being dropped, that the SFTP server has finished with it.
struct Watched<S> {
    inner: S,
    _done: tokio::sync::oneshot::Sender<()>,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Watched<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Watched<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
