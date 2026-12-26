//! The X server menu and toolbar button: an installed X server started on a free display with
//! LinXTerm's cookie, and the display SSH terminals forward X11 to. Started only when asked, and
//! stopped with LinXTerm. On Linux the desktop's own display is used as it is.
use super::*;
use linxterm_core::x11;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// An X server LinXTerm runs, or one it uses, and the display forwarded to.
pub(super) struct XServer {
    found: x11::Found,
    child: Option<std::process::Child>,
    proxy: Option<x11::Proxy>,
    server_display: Option<u32>,
}

impl Drop for XServer {
    fn drop(&mut self) {
        x11::set_forwarding_display(None);
        self.proxy.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn reachable(display: u32) -> bool {
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], 6000 + display as u16)),
        Duration::from_millis(300),
    )
    .is_ok()
}

impl qobject::SessionManager {
    pub(super) fn x11_action(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        match action {
            "x11_status" => Ok(self.x11_view()),
            "x11_stop" => {
                if let Some(stopped) = self.as_mut().rust_mut().x_server.take() {
                    let kind = stopped.found.kind.clone();
                    drop(stopped);
                    self.as_mut().rust_mut().live.note_workspace_event(
                        json!({"event":"x_server","kind":kind,"state":"stopped"}),
                    );
                }
                Ok(self.x11_view())
            }
            "x11_start" => {
                if self.rust().x_server.is_some() {
                    return Ok(self.x11_view());
                }
                let wanted = payload["kind"].as_str().unwrap_or("");
                let running = {
                    let found = x11::detect();
                    let chosen = found
                        .iter()
                        .find(|f| f.kind == wanted)
                        .or_else(|| found.first())
                        .cloned()
                        .ok_or(if cfg!(windows) {
                            "No X server is installed. LinXTerm can start VcXsrv, Xming or Cygwin/X once one is installed, or use X410 started by you."
                        } else if cfg!(target_os = "macos") {
                            "This Mac has no X display (DISPLAY is not set). Install XQuartz, then sign out of the Mac and in again."
                        } else {
                            "This desktop has no X display (DISPLAY is not set)."
                        })?;
                    self.as_mut().x11_launch(chosen)?
                };
                let kind = running.found.kind.clone();
                self.as_mut().rust_mut().x_server = Some(running);
                let display = x11::forwarding_display();
                self.as_mut().rust_mut().live.note_workspace_event(
                    json!({"event":"x_server","kind":kind,"display":display,"state":"running"}),
                );
                Ok(self.x11_view())
            }
            _ => Err("Unknown X server action.".into()),
        }
    }

    fn x11_launch(self: Pin<&mut Self>, found: x11::Found) -> Result<XServer, String> {
        match found.kind.as_str() {
            // The desktop's own display: SSH uses it as DISPLAY says, with its own xauth.
            "system" => Ok(XServer {
                found,
                child: None,
                proxy: None,
                server_display: None,
            }),
            // Started by the person; it accepts this computer's connections without a cookie.
            "x410" => {
                if !reachable(0) {
                    return Err("Start X410 first, allowing it to accept connections over TCP on display 0.".into());
                }
                self.x11_forward(
                    found,
                    None,
                    Some(0),
                    x11::Backend {
                        host: Some("127.0.0.1".into()),
                        display: 0,
                        cookie: None,
                    },
                )
            }
            kind => {
                let program = found
                    .program
                    .clone()
                    .ok_or("The X server's program is missing.")?;
                let display = x11::free_display(0).ok_or("No X display number is free.")?;
                let cookie = x11::new_cookie()?;
                let authority: PathBuf = self.agent_directory()?.join("x11").join("authority");
                x11::write_authority(&authority, display, &cookie)?;
                let arguments = x11::server_arguments(kind, display, &authority, None)?;
                let mut command = std::process::Command::new(&program);
                command
                    .args(&arguments)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                let mut child = command
                    .spawn()
                    .map_err(|e| format!("{} did not start: {e}", found.name))?;
                let deadline = Instant::now() + Duration::from_secs(15);
                while !reachable(display) {
                    if let Ok(Some(status)) = child.try_wait() {
                        return Err(format!("{} stopped at once ({status}).", found.name));
                    }
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        return Err(format!("{} did not open display :{display}.", found.name));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                let backend = x11::Backend {
                    host: Some("127.0.0.1".into()),
                    display,
                    cookie: Some(cookie.to_vec()),
                };
                self.x11_forward(found, Some(child), Some(display), backend)
            }
        }
    }

    /// The loopback display SSH forwards to, in front of `backend`.
    fn x11_forward(
        &self,
        found: x11::Found,
        child: Option<std::process::Child>,
        server_display: Option<u32>,
        backend: x11::Backend,
    ) -> Result<XServer, String> {
        let from = server_display.map_or(10, |d| d.max(9) + 1);
        let display = x11::free_display(from).ok_or("No X display number is free.")?;
        let proxy = match x11::Proxy::start(display, backend, None) {
            Ok(proxy) => proxy,
            Err(error) => {
                if let Some(mut child) = child {
                    let _ = child.kill();
                }
                return Err(error);
            }
        };
        x11::set_forwarding_display(Some(format!("127.0.0.1:{display}.0")));
        Ok(XServer {
            found,
            child,
            proxy: Some(proxy),
            server_display,
        })
    }

    pub(super) fn x11_view(&self) -> Value {
        let running = self.rust().x_server.as_ref().map(|x| {
            let (now, served) = x.proxy.as_ref().map_or((0, 0), |p| p.counts());
            json!({
                "kind": x.found.kind,
                "name": x.found.name,
                "server_display": x.server_display,
                "display": x11::forwarding_display().or_else(|| x.found.display.clone()),
                "started_here": x.child.is_some(),
                "programs": now,
                "connections": served,
            })
        });
        json!({"found": x11::detect(), "running": running})
    }
}
