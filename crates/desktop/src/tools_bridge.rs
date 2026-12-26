//! The utilities in the Tools panel that do their work in LinXTerm: local servers, port verify, a
//! name lookup and comparing files. All run for a person in the window, and agents have no path here.
use super::*;
use linxterm_core::{local_servers, net_tools};
use serde_json::{json, Value};

const MOST_COMPARED_FILE: u64 = 8 * 1024 * 1024;

fn read_for_compare(path: &str) -> Result<String, String> {
    let text = linxterm_core::workspace::read_text(std::path::Path::new(path), MOST_COMPARED_FILE);
    text.map_err(|error| format!("{path}: {error}"))
}

impl qobject::SessionManager {
    /// The agent's view of the local servers and the X server: global read access, and never a
    /// change. Log lines name clients and paths, so they are marked untrusted.
    pub(super) fn tools_for_agent(
        mut self: Pin<&mut Self>,
        arguments: &Value,
    ) -> Result<Value, String> {
        if self.rust().live.desktop_permission().is_none() {
            return Err("Enable global agent read access in the window to read its tools.".into());
        }
        if !arguments.as_object().is_some_and(|o| o.is_empty()) {
            return Err("Pass no arguments.".into());
        }
        let servers: Vec<Value> = self
            .rust()
            .local_servers
            .iter()
            .map(|(kind, s)| {
                let log = s.log();
                let recent = log[log.len().saturating_sub(20)..].to_vec();
                json!({"kind":kind,"port":s.port,"folder":s.folder,"fingerprint":s.fingerprint,"log":recent})
            })
            .collect();
        // Macros by name and size only: what they type can hold anything.
        let macros: Vec<Value> = self
            .rust()
            .workspace
            .macros
            .iter()
            .map(|m| json!({"id":m.id,"name":m.name,"hotkey":m.hotkey,"steps":m.steps.len()}))
            .collect();
        let running_macro = self.rust().playing_target.to_string();
        let tunnels = self.as_mut().tunnels("tunnels_list", &json!({}))?;
        let saved_tunnels: Vec<Value> = tunnels["sessions"]
            .as_array()
            .map(|sessions| {
                sessions
                    .iter()
                    .map(|s| {
                        json!({
                            "session_id":s["id"],
                            "session":s["name"],
                            "host":s["host"],
                            "connected":s["connected"],
                            "tunnels":s["tunnels"].as_array().map(|list| list.iter().map(|t| json!({
                                "name":t["name"],
                                "forward":t["forward"],
                                "external":t["external"],
                                "state":t["state"],
                                "error":t["error"],
                                "port":t["port"],
                            })).collect::<Vec<_>>()).unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let x_server = self.x11_view();
        Ok(json!({
            "local_servers":servers,
            "x_server":x_server,
            "macros":macros,
            "macro_running_on":(!running_macro.is_empty()).then_some(running_macro),
            "saved_tunnels":saved_tunnels,
            "highlighting":self.rust().workspace.preferences.highlighting,
            "editor_languages":self.editor_languages_for_agent(),
            "listening":linxterm_core::listening::listening().ok(),
            "listening_complete":linxterm_core::listening::COMPLETE,
            "untrusted":true
        }))
    }

    pub(super) fn local_tools(
        mut self: Pin<&mut Self>,
        action: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        let text = |key: &str| payload[key].as_str().unwrap_or("").to_string();
        match action {
            "localtool_server_start" => {
                let kind = text("kind");
                let port = payload["port"].as_u64().unwrap_or(0);
                if port == 0 || port > 65535 {
                    return Err("Enter a port from 1 to 65535.".into());
                }
                let everyone = payload["everyone"].as_bool().unwrap_or(false);
                if self.rust().local_servers.contains_key(&kind) {
                    return Err("That server is already running.".into());
                }
                let running = match kind.as_str() {
                    "http" => local_servers::start_http(&text("folder"), port as u16, everyone)?,
                    "tftp" => local_servers::start_tftp(
                        &text("folder"),
                        port as u16,
                        everyone,
                        payload["allow_write"].as_bool().unwrap_or(false),
                    )?,
                    "ftp" => {
                        let password = text("password");
                        local_servers::start_ftp(
                            &text("folder"),
                            port as u16,
                            everyone,
                            local_servers::Login {
                                password: (!password.is_empty())
                                    .then(|| zeroize::Zeroizing::new(password)),
                                allow_write: payload["allow_write"].as_bool().unwrap_or(false),
                            },
                        )?
                    }
                    "ssh" => {
                        let key = linxterm_core::local_ssh::host_key(
                            &self.agent_directory()?.join("local-ssh-host-key"),
                        )?;
                        local_servers::start_ssh(
                            &text("folder"),
                            port as u16,
                            everyone,
                            local_servers::SshOptions {
                                account: local_servers::Account {
                                    user: text("user").trim().to_string(),
                                    password: zeroize::Zeroizing::new(text("password")),
                                },
                                allow_write: payload["allow_write"].as_bool().unwrap_or(false),
                                shell: payload["shell"].as_bool().unwrap_or(false),
                            },
                            key,
                        )?
                    }
                    "telnet" => local_servers::start_telnet(
                        port as u16,
                        everyone,
                        local_servers::Account {
                            user: text("user").trim().to_string(),
                            password: zeroize::Zeroizing::new(text("password")),
                        },
                    )?,
                    _ => return Err("Choose a server.".into()),
                };
                let port = running.port;
                self.as_mut().rust_mut().live.note_workspace_event(
                    json!({"event":"local_server","kind":kind,"port":port,"state":"running"}),
                );
                self.as_mut().rust_mut().local_servers.insert(kind, running);
                Ok(json!({"port":port}))
            }
            "localtool_server_stop" => {
                let kind = text("kind");
                if let Some(stopped) = self.as_mut().rust_mut().local_servers.remove(&kind) {
                    let port = stopped.port;
                    drop(stopped);
                    self.as_mut().rust_mut().live.note_workspace_event(
                        json!({"event":"local_server","kind":kind,"port":port,"state":"stopped"}),
                    );
                }
                Ok(json!({}))
            }
            "localtool_server_status" => {
                let servers: Vec<Value> = self
                    .rust()
                    .local_servers
                    .iter()
                    .map(|(kind, s)| json!({"kind":kind,"port":s.port,"folder":s.folder,"fingerprint":s.fingerprint,"log":s.log()}))
                    .collect();
                Ok(json!({"servers":servers}))
            }
            "localtool_listening" => {
                use linxterm_core::listening;
                Ok(json!({"listeners":listening::listening()?,"complete":listening::COMPLETE}))
            }
            // The text and hex editors, the certificate check and the subnet calculator.
            "localtool_text_open" => {
                use linxterm_core::office_tools;
                let encoding = payload["encoding"].as_str().filter(|e| !e.is_empty());
                Ok(json!(office_tools::open_text(
                    std::path::Path::new(text("path").trim()),
                    encoding
                )?))
            }
            "localtool_text_save" => {
                use linxterm_core::office_tools;
                let line_ending = serde_json::from_value(payload["line_ending"].clone())
                    .map_err(|_| "Choose the line ending.".to_string())?;
                let version = office_tools::save_text(
                    std::path::Path::new(text("path").trim()),
                    &text("text"),
                    &text("version"),
                    &text("encoding"),
                    line_ending,
                    payload["bom"].as_bool().unwrap_or(false),
                )?;
                Ok(json!({"version":version}))
            }
            "localtool_hex_open" => Ok(json!(linxterm_core::office_tools::open_hex(
                std::path::Path::new(text("path").trim())
            )?)),
            "localtool_hex_save" => {
                let changes: Vec<(u64, u8)> = serde_json::from_value(payload["changes"].clone())
                    .map_err(|_| "No byte has changed.".to_string())?;
                let version = linxterm_core::office_tools::save_hex(
                    std::path::Path::new(text("path").trim()),
                    &text("version"),
                    &changes,
                )?;
                Ok(json!({"version":version}))
            }
            "localtool_hex_parse" => {
                Ok(json!({"bytes":linxterm_core::office_tools::parse_hex(&text("text"))?}))
            }
            "localtool_subnet" => Ok(json!(linxterm_core::office_tools::subnet(&text("text"))?)),
            "localtool_cert_start" => {
                let host = text("host");
                let port = payload["port"].as_u64().unwrap_or(443).min(65535) as u16;
                linxterm_core::net_tools::checked_host(host.trim())?;
                let (sender, receiver) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ =
                        sender.send(linxterm_core::office_tools::check_certificate(&host, port));
                });
                self.as_mut().rust_mut().certificate_check = Some(receiver);
                Ok(json!({}))
            }
            "localtool_cert_status" => {
                let answer = self.rust().certificate_check.as_ref().map(|r| r.try_recv());
                match answer {
                    None => Ok(json!({"done":false,"idle":true})),
                    Some(Err(std::sync::mpsc::TryRecvError::Empty)) => Ok(json!({"done":false})),
                    Some(Err(_)) => {
                        self.as_mut().rust_mut().certificate_check = None;
                        Err("The check ended without an answer.".into())
                    }
                    Some(Ok(result)) => {
                        self.as_mut().rust_mut().certificate_check = None;
                        Ok(json!({"done":true,"check":result?}))
                    }
                }
            }
            "localtool_view" => {
                let path = text("path");
                if path.trim().is_empty() {
                    return Err("Choose a file.".into());
                }
                Ok(json!(linxterm_core::viewer::view(
                    std::path::Path::new(path.trim()),
                    payload["offset"].as_u64().unwrap_or(0)
                )?))
            }
            "localtool_scan_start" => {
                let ports = net_tools::parse_ports(&text("ports"))?;
                let scan = net_tools::Scan::start(&text("host"), ports)?;
                self.as_mut().rust_mut().port_scan = Some(scan);
                Ok(json!({}))
            }
            "localtool_scan_mode" => {
                Ok(json!({"full":net_tools::FULL_PORT_SCAN,"most":net_tools::MOST_PORTS}))
            }
            "localtool_scan_status" => match &self.rust().port_scan {
                Some(scan) => Ok(json!(scan.status())),
                None => Ok(json!({"done":true,"total":0,"tried":0,"open":[]})),
            },
            "localtool_scan_stop" => {
                if let Some(scan) = &self.rust().port_scan {
                    scan.stop();
                }
                Ok(json!({}))
            }
            "localtool_lookup" => Ok(json!({"addresses":net_tools::lookup(&text("name"))?})),
            "localtool_wake" => Ok(json!({"said":net_tools::wake(
                &text("mac"),
                &text("target"),
                payload["port"].as_u64().unwrap_or(9).min(65535) as u16,
            )?})),
            "localtool_ping" | "localtool_trace" => {
                let host = net_tools::checked_host(&text("host"))?;
                let (title, program, mut arguments) = if action == "localtool_ping" {
                    (
                        format!("Ping {host}"),
                        if cfg!(windows) { "ping.exe" } else { "ping" },
                        vec![if cfg!(windows) { "-n" } else { "-c" }, "4"],
                    )
                } else {
                    let (program, arguments) = net_tools::route_tracer().ok_or(
                        "Neither traceroute nor tracepath is installed here. Install one, such as the traceroute package.",
                    )?;
                    (format!("Route to {host}"), program, arguments)
                };
                arguments.push(&host);
                let terminal =
                    linxterm_core::terminal::Terminal::command(program, &arguments, 30, 100)
                        .map_err(|error| format!("{program} could not be started: {error}"))?;
                Ok(json!(self.as_mut().insert_terminal(
                    title,
                    "local".into(),
                    terminal,
                    None
                )))
            }
            "localtool_compare" => {
                let left = read_for_compare(&text("left"))?;
                let right = read_for_compare(&text("right"))?;
                let lines = net_tools::compare(&left, &right)?;
                let changed = lines.iter().filter(|l| l.kind != "same").count();
                Ok(json!({"lines":lines,"changed":changed}))
            }
            _ => Err("Unknown tool.".into()),
        }
    }
}
