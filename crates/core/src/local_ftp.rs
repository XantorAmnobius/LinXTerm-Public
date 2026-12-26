//! A small FTP server on this computer, for devices and programs that fetch or send files only by FTP.
//! It serves one folder, in passive mode only, and accepts a data connection only from the address
//! that holds the control connection, so it cannot be used to reach a third machine or have another
//! one take a transfer. Without a password it is read-only and takes any user name; files are
//! accepted only with the password a person typed when starting it, which is never saved. FTP is not
//! encrypted: the password and the files can be read on the network.
use super::local_servers::{confine, note, root_of, Log, Running};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MOST_CLIENTS: usize = 16;
const MOST_LINE: usize = 4096;
const IDLE: Duration = Duration::from_secs(300);
const DATA_WAIT: Duration = Duration::from_secs(15);
const MOST_TRIES: usize = 3;

pub struct Login {
    /// What files are accepted with. `None` is read-only, for anyone.
    pub password: Option<zeroize::Zeroizing<String>>,
    pub allow_write: bool,
}

pub fn start_ftp(folder: &str, port: u16, everyone: bool, login: Login) -> Result<Running, String> {
    if login.allow_write && login.password.as_ref().is_none_or(|p| p.is_empty()) {
        return Err("Accepting files over FTP needs a password.".into());
    }
    if login
        .password
        .as_ref()
        .is_some_and(|p| p.chars().count() < 8)
    {
        return Err("Use a password of at least 8 characters.".into());
    }
    let root = root_of(folder)?;
    let listener = TcpListener::bind(super::local_servers::address(everyone, port))
        .map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (stop, log): (Arc<AtomicBool>, Log) = Default::default();
    let (halt, journal) = (stop.clone(), log.clone());
    let login = Arc::new(login);
    let worker = std::thread::spawn(move || {
        let clients = Arc::new(AtomicUsize::new(0));
        while !halt.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    if clients.load(Ordering::SeqCst) >= MOST_CLIENTS {
                        let _ = stream.write_all(b"421 Too many connections.\r\n");
                        continue;
                    }
                    let _ = stream.set_nonblocking(false);
                    clients.fetch_add(1, Ordering::SeqCst);
                    let (count, journal, root, login, halt) = (
                        clients.clone(),
                        journal.clone(),
                        root.clone(),
                        login.clone(),
                        halt.clone(),
                    );
                    std::thread::spawn(move || {
                        let mut session = Session {
                            root,
                            cwd: "/".into(),
                            login,
                            signed_in: None,
                            user: String::new(),
                            tries: 0,
                            passive: None,
                            rest: 0,
                            rename_from: None,
                            peer,
                            log: journal,
                            halt,
                        };
                        let _ = session.run(stream);
                        count.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Err(error) => {
                    std::thread::sleep(crate::reach::pause_after(&error, Duration::from_millis(30)))
                }
            }
        }
    });
    Ok(Running::new(stop, worker, port, folder, log))
}

struct Session {
    root: PathBuf,
    /// The folder the client is in, as it sees it: `/` is the served folder.
    cwd: String,
    login: Arc<Login>,
    /// Signed in, and whether files may be written.
    signed_in: Option<bool>,
    user: String,
    tries: usize,
    passive: Option<TcpListener>,
    rest: u64,
    rename_from: Option<PathBuf>,
    peer: SocketAddr,
    log: Log,
    halt: Arc<AtomicBool>,
}

/// A client's path as one inside the served folder, `..` going no higher than its top.
fn virtual_path(cwd: &str, argument: &str) -> String {
    let mut parts: Vec<&str> = if argument.starts_with('/') {
        Vec::new()
    } else {
        cwd.split('/').filter(|p| !p.is_empty()).collect()
    };
    for part in argument.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn equal(a: &str, b: &str) -> bool {
    // The same time whatever the guess, so that a password cannot be found a letter at a time.
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut differ = a.len() ^ b.len();
    for (index, byte) in a.iter().enumerate() {
        differ |= usize::from(byte ^ b.get(index % b.len().max(1)).copied().unwrap_or(0));
    }
    differ == 0
}

fn civil(seconds: u64) -> (i64, u32, u32, u64, u64, u64) {
    let days = (seconds / 86_400) as i64;
    let of_day = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        year,
        month,
        day,
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60,
    )
}

fn modified(metadata: &std::fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn fact_time(seconds: u64) -> String {
    let (year, month, day, hour, minute, second) = civil(seconds);
    format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}")
}

/// One line of a Unix `ls -l` listing, which every FTP client reads.
fn list_line(name: &str, metadata: &std::fs::Metadata, now: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let at = modified(metadata);
    let (year, month, day, hour, minute, _) = civil(at);
    let when = if now.abs_diff(at) < 180 * 86_400 {
        format!("{hour:02}:{minute:02}")
    } else {
        format!(" {year}")
    };
    let (kind, mode) = if metadata.is_dir() {
        ('d', "rwxr-xr-x")
    } else {
        ('-', "rw-r--r--")
    };
    format!(
        "{kind}{mode} 1 ftp ftp {:>12} {} {day:>2} {when:>5} {name}",
        if metadata.is_dir() { 0 } else { metadata.len() },
        MONTHS[month as usize - 1]
    )
}

fn facts(name: &str, metadata: &std::fs::Metadata) -> String {
    let kind = if metadata.is_dir() { "dir" } else { "file" };
    let size = if metadata.is_dir() {
        String::new()
    } else {
        format!("size={};", metadata.len())
    };
    format!(
        "type={kind};{size}modify={}; {name}",
        fact_time(modified(metadata))
    )
}

impl Session {
    fn reply(&self, stream: &mut TcpStream, text: &str) -> std::io::Result<()> {
        stream.write_all(format!("{text}\r\n").as_bytes())
    }
    fn note(&self, text: String) {
        note(&self.log, format!("FTP {}: {text}", self.peer.ip()));
    }
    /// The real path a client's path names, if it stays inside the served folder.
    fn real(&self, argument: &str) -> Option<(String, PathBuf)> {
        let shown = virtual_path(&self.cwd, argument);
        let real = confine(&self.root, shown.trim_start_matches('/'))?;
        Some((shown, real))
    }
    fn run(&mut self, stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(IDLE))?;
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        self.reply(&mut writer, "220 LinXTerm FTP server ready.")?;
        let mut line = Vec::new();
        loop {
            if self.halt.load(Ordering::SeqCst) {
                return self.reply(&mut writer, "421 The server is stopping.");
            }
            line.clear();
            let read = (&mut reader)
                .take(MOST_LINE as u64)
                .read_until(b'\n', &mut line)?;
            if read == 0 {
                return Ok(());
            }
            if !line.ends_with(b"\n") {
                return self.reply(&mut writer, "500 Line too long.");
            }
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            let (verb, argument) = match text.split_once(' ') {
                Some((verb, argument)) => (verb.to_ascii_uppercase(), argument.to_string()),
                None => (text.to_ascii_uppercase(), String::new()),
            };
            if !self.command(&mut writer, &verb, &argument)? {
                return Ok(());
            }
        }
    }
    /// Answers one command; false ends the session.
    fn command(
        &mut self,
        out: &mut TcpStream,
        verb: &str,
        argument: &str,
    ) -> std::io::Result<bool> {
        let open = matches!(
            verb,
            "USER" | "PASS" | "QUIT" | "FEAT" | "SYST" | "NOOP" | "OPTS" | "AUTH"
        );
        if self.signed_in.is_none() && !open {
            self.reply(out, "530 Sign in first.")?;
            return Ok(true);
        }
        let writes = self.signed_in == Some(true);
        if verb != "RETR" && verb != "REST" {
            // A REST offset is for the RETR that follows it alone.
            if verb != "PASV" && verb != "EPSV" {
                self.rest = 0;
            }
        }
        if verb != "RNTO" {
            self.rename_from = self.rename_from.take().filter(|_| verb == "RNFR");
        }
        match verb {
            "USER" => {
                self.user = argument.chars().take(64).collect();
                self.signed_in = None;
                self.reply(out, "331 Now the password.")?;
            }
            "PASS" => match &self.login.password {
                None => {
                    self.signed_in = Some(false);
                    self.note(format!("signed in as {} (read only)", self.user));
                    self.reply(out, "230 Signed in. These files can be read, not changed.")?;
                }
                Some(password) if equal(argument, password) => {
                    self.signed_in = Some(self.login.allow_write);
                    self.note(format!("signed in as {}", self.user));
                    self.reply(out, "230 Signed in.")?;
                }
                Some(_) => {
                    self.tries += 1;
                    self.note("a wrong password".into());
                    std::thread::sleep(Duration::from_millis(500));
                    if self.tries >= MOST_TRIES {
                        self.reply(out, "421 Too many wrong passwords.")?;
                        return Ok(false);
                    }
                    self.reply(out, "530 That password is not right.")?;
                }
            },
            "QUIT" => {
                self.reply(out, "221 Goodbye.")?;
                return Ok(false);
            }
            "SYST" => self.reply(out, "215 UNIX Type: L8")?,
            "NOOP" => self.reply(out, "200 Still here.")?,
            "FEAT" => self.reply(
                out,
                "211-Features:\r\n EPSV\r\n PASV\r\n MDTM\r\n SIZE\r\n REST STREAM\r\n UTF8\r\n MLSD\r\n MLST type*;size*;modify*;\r\n211 End",
            )?,
            "OPTS" => self.reply(out, "200 UTF-8 is always on.")?,
            "AUTH" | "PBSZ" | "PROT" => {
                self.reply(out, "502 This server has no TLS: it is plain FTP.")?
            }
            "PORT" | "EPRT" => self.reply(out, "502 Use passive mode.")?,
            "TYPE" | "MODE" | "STRU" => self.reply(out, "200 Fine.")?,
            "PWD" | "XPWD" => self.reply(out, &format!("257 \"{}\"", self.cwd.replace('"', "\"\"")))?,
            "CWD" | "CDUP" => {
                let target = if verb == "CDUP" { ".." } else { argument };
                match self.real(target) {
                    Some((shown, real)) if real.is_dir() => {
                        self.cwd = shown;
                        self.reply(out, "250 Done.")?
                    }
                    _ => self.reply(out, "550 No such folder.")?,
                }
            }
            "PASV" | "EPSV" => {
                let local = out.local_addr()?.ip();
                match TcpListener::bind((local, 0)) {
                    Ok(listener) => {
                        let port = listener.local_addr()?.port();
                        self.passive = Some(listener);
                        if verb == "EPSV" {
                            self.reply(out, &format!("229 Entering Extended Passive Mode (|||{port}|)"))?
                        } else {
                            let IpAddr::V4(v4) = local else {
                                self.passive = None;
                                return self.reply(out, "522 Use EPSV here.").map(|_| true);
                            };
                            let [a, b, c, d] = v4.octets();
                            self.reply(
                                out,
                                &format!("227 Entering Passive Mode ({a},{b},{c},{d},{},{})", port >> 8, port & 255),
                            )?
                        }
                    }
                    Err(_) => self.reply(out, "425 No data port could be opened.")?,
                }
            }
            "REST" => match argument.trim().parse::<u64>() {
                Ok(offset) => {
                    self.rest = offset;
                    self.reply(out, &format!("350 Restarting at {offset}."))?
                }
                Err(_) => self.reply(out, "501 REST needs a number.")?,
            },
            "LIST" | "NLST" | "MLSD" => {
                // Options such as -a or -l are what ls takes; a listing here always shows everything.
                let target = argument
                    .split(' ')
                    .filter(|w| !w.starts_with('-'))
                    .collect::<Vec<_>>()
                    .join(" ");
                let Some((_, real)) = self.real(&target) else {
                    return self.reply(out, "550 No such folder.").map(|_| true);
                };
                let mut lines = Vec::new();
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                if real.is_dir() {
                    let Ok(entries) = std::fs::read_dir(&real) else {
                        return self.reply(out, "550 That folder cannot be read.").map(|_| true);
                    };
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let Some(metadata) = self.inside(&real.join(&name)) else {
                            continue;
                        };
                        lines.push(match verb {
                            "NLST" => name,
                            "MLSD" => facts(&name, &metadata),
                            _ => list_line(&name, &metadata, now),
                        });
                    }
                } else if let (Ok(metadata), "LIST" | "NLST") = (std::fs::metadata(&real), verb) {
                    let name = real.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    lines.push(if verb == "NLST" { name.clone() } else { list_line(&name, &metadata, now) });
                } else {
                    return self.reply(out, "550 No such folder.").map(|_| true);
                }
                lines.sort();
                let mut body = lines.join("\r\n");
                if !body.is_empty() {
                    body.push_str("\r\n");
                }
                self.send_data(out, body.as_bytes(), "listing")?;
            }
            "MLST" => match self.real(argument).and_then(|(shown, real)| Some((shown, self.inside(&real)?))) {
                Some((shown, metadata)) => self.reply(
                    out,
                    &format!("250-Facts\r\n {}\r\n250 End", facts(&shown, &metadata)),
                )?,
                None => self.reply(out, "550 No such file.")?,
            },
            "SIZE" | "MDTM" => match self.real(argument).and_then(|(_, real)| self.inside(&real)) {
                Some(metadata) if metadata.is_file() => {
                    if verb == "SIZE" {
                        self.reply(out, &format!("213 {}", metadata.len()))?
                    } else {
                        self.reply(out, &format!("213 {}", fact_time(modified(&metadata))))?
                    }
                }
                _ => self.reply(out, "550 No such file.")?,
            },
            "RETR" => {
                let offset = std::mem::take(&mut self.rest);
                match self.real(argument).filter(|(_, real)| real.is_file()) {
                    Some((shown, real)) => match std::fs::File::open(&real) {
                        Ok(file) => {
                            self.note(format!("sent {shown}"));
                            self.stream_out(out, file, offset)?
                        }
                        Err(_) => self.reply(out, "550 That file cannot be read.")?,
                    },
                    None => self.reply(out, "550 No such file.")?,
                }
            }
            "STOR" | "DELE" | "MKD" | "XMKD" | "RMD" | "XRMD" | "RNFR" | "RNTO" | "APPE" if !writes => {
                self.reply(out, "550 This server does not accept changes.")?
            }
            "STOR" => match self.real(argument).filter(|(_, real)| !real.is_dir()) {
                Some((shown, real)) => match std::fs::File::create(&real) {
                    Ok(file) => {
                        self.note(format!("received {shown}"));
                        self.stream_in(out, file)?
                    }
                    Err(_) => self.reply(out, "550 That file cannot be written.")?,
                },
                None => self.reply(out, "553 That name cannot be used.")?,
            },
            "DELE" => match self.real(argument).filter(|(_, real)| real.is_file()) {
                Some((shown, real)) if std::fs::remove_file(&real).is_ok() => {
                    self.note(format!("deleted {shown}"));
                    self.reply(out, "250 Deleted.")?
                }
                _ => self.reply(out, "550 That file could not be deleted.")?,
            },
            "MKD" | "XMKD" => match self.real(argument) {
                Some((shown, real)) if std::fs::create_dir(&real).is_ok() => {
                    self.note(format!("made {shown}"));
                    self.reply(out, &format!("257 \"{}\" made.", shown.replace('"', "\"\"")))?
                }
                _ => self.reply(out, "550 That folder could not be made.")?,
            },
            "RMD" | "XRMD" => match self.real(argument).filter(|(shown, _)| shown != "/") {
                Some((shown, real)) if std::fs::remove_dir(&real).is_ok() => {
                    self.note(format!("removed {shown}"));
                    self.reply(out, "250 Removed.")?
                }
                _ => self.reply(out, "550 That folder could not be removed.")?,
            },
            "RNFR" => match self.real(argument).filter(|(shown, real)| shown != "/" && real.exists()) {
                Some((_, real)) => {
                    self.rename_from = Some(real);
                    self.reply(out, "350 Now the new name.")?
                }
                None => self.reply(out, "550 No such file.")?,
            },
            "RNTO" => match (self.rename_from.take(), self.real(argument)) {
                (Some(from), Some((shown, to))) if !to.exists() && std::fs::rename(&from, &to).is_ok() => {
                    self.note(format!("renamed to {shown}"));
                    self.reply(out, "250 Renamed.")?
                }
                (None, _) => self.reply(out, "503 Send RNFR first.")?,
                _ => self.reply(out, "550 It could not be renamed.")?,
            },
            "ABOR" => {
                self.passive = None;
                self.reply(out, "226 Nothing to stop.")?
            }
            _ => self.reply(out, "502 Not supported here.")?,
        }
        Ok(true)
    }
    /// Details of a path, only if it and whatever it leads to stay in the served folder.
    fn inside(&self, path: &Path) -> Option<std::fs::Metadata> {
        let real = std::fs::canonicalize(path).ok()?;
        real.starts_with(&self.root)
            .then(|| std::fs::metadata(&real).ok())
            .flatten()
    }
    /// The data connection: from the control connection's own address, within a few seconds.
    fn data(&mut self) -> Option<TcpStream> {
        let listener = self.passive.take()?;
        listener.set_nonblocking(true).ok()?;
        let started = std::time::Instant::now();
        while started.elapsed() < DATA_WAIT {
            match listener.accept() {
                Ok((stream, from)) if from.ip() == self.peer.ip() => {
                    stream.set_nonblocking(false).ok()?;
                    stream.set_read_timeout(Some(IDLE)).ok()?;
                    stream.set_write_timeout(Some(IDLE)).ok()?;
                    return Some(stream);
                }
                Ok((_, from)) => self.note(format!("refused a data connection from {}", from.ip())),
                Err(error) => {
                    std::thread::sleep(crate::reach::pause_after(&error, Duration::from_millis(10)))
                }
            }
        }
        None
    }
    fn send_data(&mut self, out: &mut TcpStream, body: &[u8], what: &str) -> std::io::Result<()> {
        if self.passive.is_none() {
            return self.reply(out, "425 Use PASV or EPSV first.");
        }
        self.reply(out, &format!("150 Here is the {what}."))?;
        match self.data() {
            Some(mut data) => {
                let sent = data.write_all(body);
                drop(data);
                self.reply(
                    out,
                    if sent.is_ok() {
                        "226 Done."
                    } else {
                        "426 The transfer broke off."
                    },
                )
            }
            None => self.reply(out, "425 No data connection came."),
        }
    }
    fn stream_out(
        &mut self,
        out: &mut TcpStream,
        mut file: std::fs::File,
        offset: u64,
    ) -> std::io::Result<()> {
        if self.passive.is_none() {
            return self.reply(out, "425 Use PASV or EPSV first.");
        }
        if offset > 0 {
            use std::io::Seek;
            file.seek(std::io::SeekFrom::Start(offset))?;
        }
        self.reply(out, "150 Sending.")?;
        match self.data() {
            Some(mut data) => {
                let sent = std::io::copy(&mut file, &mut data);
                drop(data);
                self.reply(
                    out,
                    if sent.is_ok() {
                        "226 Sent."
                    } else {
                        "426 The transfer broke off."
                    },
                )
            }
            None => self.reply(out, "425 No data connection came."),
        }
    }
    fn stream_in(&mut self, out: &mut TcpStream, mut file: std::fs::File) -> std::io::Result<()> {
        if self.passive.is_none() {
            return self.reply(out, "425 Use PASV or EPSV first.");
        }
        self.reply(out, "150 Send it.")?;
        match self.data() {
            Some(mut data) => {
                let received = std::io::copy(&mut data, &mut file).and_then(|_| file.sync_all());
                self.reply(
                    out,
                    if received.is_ok() {
                        "226 Received."
                    } else {
                        "426 The transfer broke off."
                    },
                )
            }
            None => self.reply(out, "425 No data connection came."),
        }
    }
}
