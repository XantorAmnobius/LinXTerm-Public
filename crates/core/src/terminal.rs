//! Native PTY sessions. OpenSSH retains responsibility for SSH trust and authentication.
use crate::terminal_colors::{self, ColorScheme};
use crate::terminal_compat::{Segment, Stream};
use crate::terminal_input::{Mods, MouseAction, MouseButton, MouseEvent};
use crate::{ssh_arguments, Session};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};

/// What the writer thread sends to the terminal.
enum Input {
    Bytes(Vec<u8>),
    SerialBreak,
    /// A paste sent a line at a time, for programs that cannot keep up with it all at once.
    Paced(Vec<Vec<u8>>, std::time::Duration),
}

/// Applies to terminals opened after this is set: the parser's limit is fixed when it is made.
static SCROLLBACK_LINES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(10_000);
pub fn set_scrollback_lines(lines: u32) {
    SCROLLBACK_LINES.store(lines as usize, std::sync::atomic::Ordering::Relaxed);
}

enum Output {
    Bytes(Vec<u8>),
    Status(String),
    End(String, Option<u32>),
    ReaderClosed,
    /// A shared tab's guest: the screen takes the host's size, whatever the view's.
    Size(u16, u16),
}

pub struct Terminal {
    pub connection_generation: String,
    master: Option<Box<dyn MasterPty + Send>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    input: Option<SyncSender<Input>>,
    output: Receiver<Output>,
    parser: vt100::Parser<Replies>,
    stream: Stream,
    ready: bool,
    startup_input: Vec<Vec<u8>>,
    status: String,
    dirty: bool,
    pub ended: bool,
    pub exit_code: Option<u32>,
    process_exited: bool,
    reader_closed: bool,
    foreground: String,
    background: String,
    palette: [String; 16],
    paste_delay: std::time::Duration,
    /// Bracketed paste when the program asks for it, if the person turned it on.
    bracketed_paste: bool,
    log: Option<crate::terminal_log::TerminalLog>,
    serial_input: Option<crate::serial::InputOptions>,
    link: Option<std::sync::Arc<crate::net_terminal::Link>>,
    /// How many times output has arrived, and when it last did: what a tab's activity mark and
    /// its watch for silence go by.
    outputs: u64,
    last_output: Option<std::time::Instant>,
    no_reply: crate::no_reply::Watch,
    /// Words and patterns coloured on the screen. Display only.
    highlighter: Option<std::sync::Arc<crate::highlight::Highlighter>>,
    /// This tab shared with guests.
    share: Option<std::sync::Arc<crate::tab_sharing::Share>>,
    /// A guest's tab keeps the host's size.
    fixed_size: Option<(u16, u16)>,
    /// The last size a program in Windows' own console was told of.
    new_size: Option<NewSize>,
}

/// Windows' own console draws the whole screen again for each new size. A picture that arrives once the
/// screen has yet another height would push its lines into the history a second time, so the next
/// size waits for it: while a window's edge is dragged, sizes come faster than pictures.
#[derive(Clone, Copy)]
struct NewSize {
    at: std::time::Instant,
    outputs: u64,
}

impl NewSize {
    /// The longest wait, for a console that does not draw again.
    const WAIT: std::time::Duration = std::time::Duration::from_millis(250);
    /// A large picture comes in parts; this long after the last one it is there.
    const QUIET: std::time::Duration = std::time::Duration::from_millis(15);

    fn is_drawn(
        self,
        outputs: u64,
        last_output: Option<std::time::Instant>,
        now: std::time::Instant,
    ) -> bool {
        let quiet = last_output.is_none_or(|at| now.duration_since(at) >= Self::QUIET);
        (outputs != self.outputs && quiet) || now.duration_since(self.at) >= Self::WAIT
    }
}

/// What has happened in a terminal, for marking its tab when it is not in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Activity {
    /// Grows each time output arrives.
    pub outputs: u64,
    /// Grows each time the program rings the bell.
    pub bells: u64,
    /// Milliseconds since output last arrived; none before the first.
    pub quiet_ms: Option<u64>,
    pub ended: bool,
}

/// Ending a connection stands in for killing a child process.
#[derive(Debug, Clone)]
struct HangUp(std::sync::Arc<crate::net_terminal::Link>);

impl ChildKiller for HangUp {
    fn kill(&mut self) -> std::io::Result<()> {
        self.0.hang_up();
        Ok(())
    }
    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
        Box::new(self.clone())
    }
}

#[derive(Default)]
struct Replies {
    bytes: Vec<Vec<u8>>,
    directory: Option<crate::directory::Report>,
    directory_sequence: u64,
    foreground: String,
    background: String,
    /// What the program calls its window, made safe to show: no control characters, 200 at most.
    title: String,
    /// The program asked to hear when the terminal gains and loses focus (DECSET 1004).
    focus_reporting: bool,
    bells: u64,
}
fn shown_title(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect::<String>()
        .trim()
        .to_string()
}
/// `#rrggbb` as the 16-bit form programs read back.
fn color_report(value: &str) -> Option<String> {
    let digits = value
        .strip_prefix('#')
        .filter(|v| v.len() == 6 && v.is_ascii())?;
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    Some(format!("rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}"))
}
impl vt100::Callbacks for Replies {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = shown_title(title);
    }
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.bells = self.bells.saturating_add(1);
    }
    fn visual_bell(&mut self, _: &mut vt100::Screen) {
        self.bells = self.bells.saturating_add(1);
    }
    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        // Programs ask for the colors to choose a readable theme. Setting them is not supported.
        if let [number @ (b"10" | b"11"), b"?"] = params {
            let color = if *number == b"10" {
                &self.foreground
            } else {
                &self.background
            };
            if let Some(report) = color_report(color) {
                let number = String::from_utf8_lossy(number);
                self.bytes
                    .push(format!("\x1b]{number};{report}\x1b\\").into_bytes());
            }
            return;
        }
        if params.first() != Some(&b"7".as_slice()) {
            return;
        }
        let value = params[1..].join(&b';');
        if let Some((host, path)) = crate::directory::parse(&value) {
            self.directory_sequence = self.directory_sequence.saturating_add(1);
            self.directory = Some(crate::directory::Report {
                host,
                path,
                sequence: self.directory_sequence,
            });
        }
    }
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let parameter = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        if (c == 'h' || c == 'l')
            && i1 == Some(b'?')
            && params.iter().any(|p| p.first() == Some(&1004))
        {
            self.focus_reporting = c == 'h';
        } else if c == 'n' && parameter == 6 {
            let (row, col) = screen.cursor_position();
            let private = if i1 == Some(b'?') { "?" } else { "" };
            self.bytes
                .push(format!("\x1b[{private}{};{}R", row + 1, col + 1).into_bytes());
        } else if c == 'n' && parameter == 5 {
            self.bytes.push(b"\x1b[0n".to_vec());
        } else if c == 'c' && i1 == Some(b'>') {
            self.bytes.push(b"\x1b[>0;1;0c".to_vec());
        } else if c == 'c' {
            self.bytes.push(b"\x1b[?1;2c".to_vec());
        }
    }
}

#[derive(Serialize)]
pub struct Frame {
    pub html: String,
    /// The screen as cells, for drawing on a fixed grid: JSON, one array per row of runs
    /// `[text, cells per character, foreground, background, style]`, where style adds 1 for bold,
    /// 2 for italic and 4 for underline. A wide character is a run of its own, two cells wide;
    /// an empty cell is a space.
    pub cells: String,
    pub plain: String,
    pub row: u16,
    pub column: u16,
    pub cursor: bool,
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    /// The program wants mouse events, and whether it wants them with no button down.
    pub mouse: bool,
    pub mouse_motion: bool,
    /// 0-2 block, 3-4 underline, 5-6 bar, from the program. Blinking is not shown.
    pub cursor_style: u8,
    /// The program's title for its window, or empty: it never names the tab by itself.
    pub title: String,
    /// The program wants ESC [ I and ESC [ O when the terminal gains and loses focus.
    pub focus_reporting: bool,
    /// The program asked for keypad keys as application sequences (DECKPAM).
    pub application_keypad: bool,
    pub scrollback: usize,
    pub status: String,
    pub ended: bool,
}

/// A screen's rows and columns as plain numbers.
fn dimensions(screen: &vt100::Screen) -> (u16, u16) {
    let (rows, cols) = screen.size();
    (rows.get(), cols.get())
}

/// A row or column count for the parser, which takes no zero. LinXTerm's own sizes start at 2.
fn cells(count: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(count).unwrap_or(std::num::NonZeroU16::MIN)
}

/// The style as the number DECSCUSR gives it.
fn cursor_style(screen: &vt100::Screen) -> u8 {
    match screen.cursor_style() {
        vt100::CursorStyle::Default => 0,
        vt100::CursorStyle::BlinkBlock => 1,
        vt100::CursorStyle::SteadyBlock => 2,
        vt100::CursorStyle::BlinkUnderline => 3,
        vt100::CursorStyle::SteadyUnderline => 4,
        vt100::CursorStyle::BlinkVerticalBar => 5,
        vt100::CursorStyle::SteadyVerticalBar => 6,
    }
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminal {
    pub fn terminate(&mut self) {
        self.stop_share();
        drop(self.input.take());
        if !self.process_exited {
            let _ = self.killer.kill();
        }
        self.close_console();
    }
    /// ClosePseudoConsole can block while output drains, so it runs on its own thread. Waiting for
    /// it still matters: a process exiting during the close leaves a console host with no owner,
    /// spinning a CPU core until something kills it.
    fn close_console(&mut self) {
        if let Some(master) = self.master.take() {
            let (closed, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                drop(master);
                let _ = closed.send(());
            });
            let _ = wait.recv_timeout(CLOSE_WAIT);
        }
    }
    pub fn directory_report(&self) -> Option<crate::directory::Report> {
        self.parser.callbacks().directory.clone()
    }
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }
    pub fn local(rows: u16, cols: u16) -> Result<Self, String> {
        Self::spawn(local_shell(), rows, cols)
    }
    pub fn command(
        program: &str,
        arguments: &[&str],
        rows: u16,
        cols: u16,
    ) -> Result<Self, String> {
        let mut command = CommandBuilder::new(program);
        command.args(arguments);
        Self::spawn(command, rows, cols)
    }

    pub fn ssh(session: &Session, rows: u16, cols: u16) -> Result<Self, String> {
        Self::ssh_with_config(session, rows, cols, None)
    }

    pub fn ssh_with_config(
        session: &Session,
        rows: u16,
        cols: u16,
        config: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        Self::ssh_managed(session, rows, cols, config, None)
    }
    pub fn ssh_managed(
        session: &Session,
        rows: u16,
        cols: u16,
        config: Option<&std::path::Path>,
        broker: Option<(&crate::credentials::Broker, &std::path::Path)>,
    ) -> Result<Self, String> {
        session.routed()?;
        let arguments = ssh_arguments(session)?;
        let mut command = CommandBuilder::new(if cfg!(windows) { "ssh.exe" } else { "ssh" });
        if let Some(config) = config {
            if !config.is_absolute() {
                return Err("SSH configuration path must be absolute.".into());
            }
            command.arg("-F");
            command.arg(config);
        }
        if let Some((broker, helper)) = broker {
            if !helper.is_absolute() || !helper.is_file() {
                return Err("The LinXTerm sign-in helper is missing beside the app. Keep the package files together.".into());
            }
            command.env("SSH_ASKPASS", helper);
            command.env("SSH_ASKPASS_REQUIRE", "force");
            command.env("LINXTERM_ASKPASS_MODE", "1");
            command.env("LINXTERM_ASKPASS_ADDRESS", &broker.address);
            command.env("LINXTERM_ASKPASS_TOKEN", &broker.token);
            // A private post-authentication hook starts SFTP without parsing terminal output.
            let path = helper.to_string_lossy();
            if path.contains(['%', '\r', '\n', '"'])
                || (cfg!(windows)
                    && path.contains(['&', '|', '<', '>', '^', '!', '(', ')', '$', '`']))
            {
                return Err("The sign-in helper path contains unsupported characters.".into());
            }
            let quoted = if cfg!(windows) {
                format!("\"{path}\"")
            } else {
                format!("'{}'", path.replace('\'', "'\\''"))
            };
            command.args([
                "-o",
                "PermitLocalCommand=yes",
                "-o",
                &format!("LocalCommand={quoted} --ssh-connected --local-command-hook"),
            ]);
        }
        if let crate::Settings::Ssh { options, .. } = &session.settings {
            if let Some(proxy) = &options.proxy {
                let own = std::env::current_exe().map_err(|e| e.to_string())?;
                let helper = broker.map_or(own.as_path(), |(_, helper)| helper);
                let path = helper.to_string_lossy();
                if path.contains(['%', '\r', '\n', '"'])
                    || (cfg!(windows)
                        && path.contains(['&', '|', '<', '>', '^', '!', '(', ')', '$', '`']))
                {
                    return Err("The proxy helper's path contains unsupported characters.".into());
                }
                let quoted = if cfg!(windows) {
                    format!("\"{path}\"")
                } else {
                    format!("'{}'", path.replace('\'', "'\\''"))
                };
                // Every value here passed Proxy::validate, which allows no spaces or quotes.
                let user = if proxy.username.is_empty() {
                    "-"
                } else {
                    proxy.username.as_str()
                };
                command.args([
                    "-o".to_string(),
                    format!(
                        "ProxyCommand={quoted} proxy-connect {} {} {} {user} %h %p",
                        proxy.kind.name(),
                        proxy.host,
                        proxy.port
                    ),
                ]);
            }
        }
        let mut arguments = arguments;
        // X11 goes to LinXTerm's display while its X server runs. SSH has no xauth there to learn
        // the X server's cookie, so it forwards as trusted and LinXTerm's display puts the cookie
        // in; without one, DISPLAY stays as the system has it.
        if let crate::Settings::Ssh { options, .. } = &session.settings {
            if options.forward_x11 {
                if let Some(display) = crate::x11::forwarding_display() {
                    command.env("DISPLAY", display);
                    for argument in arguments.iter_mut().filter(|a| *a == "-X") {
                        *argument = "-Y".into();
                    }
                }
            }
        }
        command.args(arguments);
        Self::spawn(command, rows, cols)
    }

    /// Any session that is a terminal with no sign-in of LinXTerm's own.
    pub fn direct(session: &Session, rows: u16, cols: u16) -> Result<Self, String> {
        session.validate()?;
        session.routed()?;
        match &session.settings {
            crate::Settings::Telnet { .. }
            | crate::Settings::Rlogin { .. }
            | crate::Settings::Rsh { .. } => Self::network(session, rows, cols),
            crate::Settings::Serial { .. } => Self::serial(session, rows, cols),
            crate::Settings::Mosh { username } => {
                if !program_exists("mosh") {
                    return Err(format!(
                        "Mosh needs the mosh client, which was not found on this computer.{}",
                        if cfg!(windows) {
                            " There is no standard Windows build of it, so it is usually run inside WSL."
                        } else {
                            " It is usually in a package called mosh."
                        }
                    ));
                }
                let target = if username.is_empty() {
                    session.host.clone()
                } else {
                    format!("{username}@{}", session.host)
                };
                let port = format!("--ssh=ssh -p {}", session.port);
                Self::command("mosh", &[&port, "--", &target], rows, cols)
            }
            crate::Settings::Xdmcp {} => {
                // The X server is the program: its log shows here, and closing the tab stops it.
                let (program, arguments) = crate::x11::xdmcp_command(&session.host, session.port)?;
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                Self::command(&program, &arguments, rows, cols)
            }
            crate::Settings::Wsl { distribution } => {
                if !cfg!(windows) {
                    return Err("WSL sessions exist only on Windows.".into());
                }
                if distribution.is_empty() {
                    Self::command("wsl.exe", &["--cd", "~"], rows, cols)
                } else {
                    Self::command("wsl.exe", &["-d", distribution, "--cd", "~"], rows, cols)
                }
            }
            crate::Settings::Shell { program, folder } => {
                let mut command = if program.is_empty() {
                    local_shell()
                } else {
                    CommandBuilder::new(program)
                };
                if !folder.is_empty() {
                    command.cwd(folder);
                }
                Self::spawn(command, rows, cols)
            }
            _ => Err("This session does not open that way.".into()),
        }
    }

    fn serial(session: &Session, rows: u16, cols: u16) -> Result<Self, String> {
        let settings = session.settings.clone();
        let crate::Settings::Serial { input, .. } = &settings else {
            return Err("This session is not a serial port.".into());
        };
        let options = *input;
        let mut terminal = Self::background(rows, cols, move |link, output, input| {
            run_serial(&settings, link, output, input)
        })?;
        terminal.serial_input = Some(options);
        Ok(terminal)
    }

    /// Telnet, Rlogin or Rsh. Returns at once, and connects on its own thread, so a host that does
    /// not answer cannot hold up the window.
    pub fn network(session: &Session, rows: u16, cols: u16) -> Result<Self, String> {
        session.validate()?;
        let plan = crate::net_terminal::plan(session, rows.clamp(2, 250), cols.clamp(10, 400))
            .ok_or("This session is not a Telnet, Rlogin or Rsh session.")?;
        let (host, port) = (session.host.clone(), session.port);
        Self::background(rows, cols, move |link, output, input| {
            run_network(plan, &host, port, link, output, input)
        })
    }

    /// A tab that only shows what is sent to it, such as an FTP connection's conversation.
    pub fn activity_log(rows: u16, cols: u16) -> Result<(Self, SyncSender<Vec<u8>>), String> {
        let (sender, lines) = mpsc::sync_channel::<Vec<u8>>(256);
        let terminal = Self::background(rows, cols, move |link, output, input| {
            std::thread::spawn(move || while input.recv().is_ok() {});
            loop {
                if link.is_closed() {
                    break;
                }
                match lines.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(line) => {
                        let _ = output.send(Output::Bytes(line));
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            let _ = output.send(Output::End("Disconnected".into(), Some(0)));
            let _ = output.send(Output::ReaderClosed);
        })?;
        Ok((terminal, sender))
    }

    /// A terminal whose far end is run by a thread rather than a child process.
    fn background(
        rows: u16,
        cols: u16,
        run: impl FnOnce(&std::sync::Arc<crate::net_terminal::Link>, &SyncSender<Output>, Receiver<Input>)
            + Send
            + 'static,
    ) -> Result<Self, String> {
        let rows = rows.clamp(2, 250);
        let cols = cols.clamp(10, 400);
        let (output_tx, output) = mpsc::sync_channel(32);
        let (input, input_rx) = mpsc::sync_channel::<Input>(64);
        let link = std::sync::Arc::new(crate::net_terminal::Link::default());
        let thread_link = link.clone();
        std::thread::spawn(move || run(&thread_link, &output_tx, input_rx));
        let mut terminal = Self::assemble(
            new_generation()?,
            None,
            Box::new(HangUp(link.clone())),
            input,
            output,
            rows,
            cols,
            true,
        );
        terminal.link = Some(link);
        Ok(terminal)
    }

    fn spawn(mut command: CommandBuilder, rows: u16, cols: u16) -> Result<Self, String> {
        let connection_generation = new_generation()?;
        let rows = rows.clamp(2, 250);
        let cols = cols.clamp(10, 400);
        command.env("TERM", "xterm-256color");
        for (name, value) in crate::own_environment::for_others() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            }
        }
        let pair = native_pty_system()
            .openpty(size(rows, cols))
            .map_err(|e| e.to_string())?;
        crate::console_job::contain_console_hosts();
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        drop(pair.slave);
        let (output_tx, output) = mpsc::sync_channel(32);
        let exit_tx = output_tx.clone();
        std::thread::spawn(move || {
            let mut bytes = [0_u8; 16384];
            loop {
                match reader.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(n) => {
                        // Continue draining after the tab closes: ClosePseudoConsole needs this.
                        let _ = output_tx.send(Output::Bytes(bytes[..n].to_vec()));
                    }
                    Err(_) => break,
                }
            }
            let _ = output_tx.send(Output::ReaderClosed);
        });
        std::thread::spawn(move || {
            let (status, code) = match child.wait() {
                Ok(status) => (
                    format!("Process exited: {status}"),
                    Some(status.exit_code()),
                ),
                Err(error) => (format!("Process wait failed: {error}"), None),
            };
            let _ = exit_tx.send(Output::End(status, code));
        });
        let (input, input_rx) = mpsc::sync_channel::<Input>(64);
        let gap = if cfg!(windows) {
            CONSOLE_GAP
        } else {
            std::time::Duration::ZERO
        };
        std::thread::spawn(move || write_input_with_break(&mut writer, input_rx, gap, |_| false));
        Ok(Self::assemble(
            connection_generation,
            Some(pair.master),
            killer,
            input,
            output,
            rows,
            cols,
            !cfg!(windows),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        connection_generation: String,
        master: Option<Box<dyn MasterPty + Send>>,
        killer: Box<dyn ChildKiller + Send + Sync>,
        input: SyncSender<Input>,
        output: Receiver<Output>,
        rows: u16,
        cols: u16,
        ready: bool,
    ) -> Self {
        Self {
            connection_generation,
            master,
            killer,
            input: Some(input),
            output,
            parser: vt100::Parser::new_with_callbacks(
                cells(rows),
                cells(cols),
                SCROLLBACK_LINES.load(std::sync::atomic::Ordering::Relaxed),
                Replies {
                    foreground: "#dedede".into(),
                    background: "#202020".into(),
                    ..Replies::default()
                },
            ),
            stream: Stream::default(),
            ready,
            startup_input: Vec::new(),
            status: "Running".into(),
            dirty: true,
            ended: false,
            exit_code: None,
            process_exited: false,
            reader_closed: false,
            foreground: "#dedede".into(),
            background: "#202020".into(),
            palette: terminal_colors::SCHEMES[0].palette.map(String::from),
            paste_delay: std::time::Duration::ZERO,
            bracketed_paste: false,
            log: None,
            serial_input: None,
            link: None,
            outputs: 0,
            last_output: None,
            no_reply: crate::no_reply::Watch::default(),
            highlighter: None,
            share: None,
            fixed_size: None,
            new_size: None,
        }
    }

    /// What has happened here, for a tab that is not in view.
    pub fn activity(&self) -> Activity {
        Activity {
            outputs: self.outputs,
            bells: self.parser.callbacks().bells,
            quiet_ms: self
                .last_output
                .map(|at| u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX)),
            ended: self.ended,
        }
    }

    /// Typing that has had no output after it for a while; nothing once the terminal has ended.
    pub fn no_reply(&self) -> Option<crate::no_reply::NoReply> {
        if self.process_exited {
            return None;
        }
        self.no_reply.no_reply(std::time::Instant::now())
    }

    pub fn send(&mut self, text: &str, paste: bool) -> Result<(), String> {
        if self.process_exited || self.input.is_none() {
            return Err("This terminal has exited. Open a new session to reconnect.".into());
        }
        if text.len() > 1_048_576 {
            return Err("Paste is limited to 1 MiB.".into());
        }
        let bracketed = self.bracketed_paste && self.parser.screen().bracketed_paste();
        let bytes = if paste {
            paste_bytes(text, bracketed)
        } else {
            text.as_bytes().to_vec()
        };
        // A bracketed paste is one event for the program, so it has no lines to pace.
        let lines = paste && !bracketed && !self.paste_delay.is_zero() && self.ready;
        let serial_ending = self.serial_input.filter(|_| paste || text == "\r");
        let encode = |bytes| match serial_ending {
            Some(options) => options.line_ending.encode(bytes),
            None => bytes,
        };
        if lines && bytes.contains(&b'\r') {
            self.input
                .as_ref()
                .ok_or("This terminal has exited. Open a new session to reconnect.")?
                .try_send(Input::Paced(
                    paced_lines(&bytes).into_iter().map(encode).collect(),
                    self.paste_delay,
                ))
                .map_err(|e| format!("Terminal input could not be queued: {e}"))?;
        } else {
            self.queue(encode(bytes))?;
        }
        if self.serial_input.is_some_and(|options| options.local_echo) {
            let echoed = crate::serial::echo(text);
            if let Some(log) = &self.log {
                log.feed(echoed.as_bytes());
            }
            self.parser.process(echoed.as_bytes());
        }
        self.no_reply.typed(text, std::time::Instant::now());
        self.parser.screen_mut().set_scrollback(0);
        self.dirty = true;
        Ok(())
    }

    pub fn send_serial_break(&self) -> Result<(), String> {
        if self.serial_input.is_none() {
            return Err("Choose a serial terminal to send BREAK.".into());
        }
        self.input
            .as_ref()
            .ok_or("The serial port is closed.")?
            .try_send(Input::SerialBreak)
            .map_err(|e| format!("Serial BREAK could not be queued: {e}"))
    }

    fn queue(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if self.ready {
            self.input
                .as_ref()
                .ok_or("This terminal has exited. Open a new session to reconnect.")?
                .try_send(Input::Bytes(bytes))
                .map_err(|e| format!("Terminal input could not be queued: {e}"))?;
        } else {
            if self.startup_input.iter().map(Vec::len).sum::<usize>() + bytes.len() > 1_048_576 {
                return Err("Terminal is still starting; wait before sending more input.".into());
            }
            self.startup_input.push(bytes);
        }
        Ok(())
    }

    /// Tells the program that this terminal gained or lost the keyboard, if it asked to hear. This is
    /// not typing: it is not recorded, reaches no other terminal, and leaves the scrollback where it is.
    pub fn focus_event(&mut self, focused: bool) -> Result<bool, String> {
        if self.process_exited || self.input.is_none() || !self.parser.callbacks().focus_reporting {
            return Ok(false);
        }
        let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
        self.queue(report.to_vec()).map(|_| true)
    }

    /// Reports a mouse event if the program asked for it. Reports nothing once the terminal ends.
    pub fn mouse_event(&mut self, event: MouseEvent) -> Result<bool, String> {
        if self.process_exited || self.input.is_none() {
            return Ok(false);
        }
        let screen = self.parser.screen();
        let (rows, cols) = dimensions(screen);
        let event = MouseEvent {
            column: event.column.min(cols.saturating_sub(1)),
            row: event.row.min(rows.saturating_sub(1)),
            ..event
        };
        let encoded = crate::terminal_input::encode_mouse(
            screen.mouse_protocol_mode(),
            screen.mouse_protocol_encoding(),
            event,
        );
        match encoded {
            Some(bytes) => self.queue(bytes).map(|_| true),
            None => Ok(false),
        }
    }

    /// The program's mouse reporting first, then its own screen, then the scrollback.
    pub fn wheel(
        &mut self,
        up: bool,
        column: u16,
        row: u16,
        mods: Mods,
        report: bool,
    ) -> Result<(), String> {
        if !mods.shift && report {
            let action = if up {
                MouseAction::WheelUp
            } else {
                MouseAction::WheelDown
            };
            let event = MouseEvent {
                action,
                button: MouseButton::None,
                column,
                row,
                mods,
            };
            if self.mouse_event(event)? {
                return Ok(());
            }
        }
        // A full-screen program has no scrollback, so the wheel moves it the way its arrows do.
        if self.parser.screen().alternate_screen() {
            if !self.process_exited && self.input.is_some() {
                let application = self.parser.screen().application_cursor();
                let arrow = match (application, up) {
                    (false, true) => "\x1b[A",
                    (false, false) => "\x1b[B",
                    (true, true) => "\x1bOA",
                    (true, false) => "\x1bOB",
                };
                self.queue(arrow.repeat(WHEEL_LINES as usize).into_bytes())?;
            }
            return Ok(());
        }
        self.scroll(if up { WHEEL_LINES } else { -WHEEL_LINES });
        Ok(())
    }

    pub fn scroll(&mut self, lines: i32) {
        let offset = self.parser.screen().scrollback() as i64 + i64::from(lines);
        self.parser
            .screen_mut()
            .set_scrollback(offset.max(0) as usize);
        self.dirty = true;
    }

    /// The global settings as one session's terminal uses them; see `session_preferences`.
    pub fn apply_session_preferences(
        &mut self,
        preferences: &crate::workspace::Preferences,
        session: Option<&crate::TerminalOptions>,
    ) {
        self.apply_preferences(&session_preferences(preferences, session));
    }
    pub fn apply_preferences(&mut self, preferences: &crate::workspace::Preferences) {
        self.configure_colors(&preferences.foreground, &preferences.background);
        let scheme: &ColorScheme = terminal_colors::scheme(&preferences.color_scheme)
            .unwrap_or(&terminal_colors::SCHEMES[0]);
        self.palette = std::array::from_fn(|n| {
            preferences
                .palette
                .get(n)
                .cloned()
                .filter(|_| preferences.palette.len() == 16)
                .unwrap_or_else(|| scheme.palette[n].to_string())
        });
        self.paste_delay = std::time::Duration::from_millis(preferences.paste_delay_ms.into());
        self.bracketed_paste = preferences.bracketed_paste;
        self.highlighter = crate::highlight::shared(&preferences.highlighting);
        self.dirty = true;
    }
    pub fn start_log(
        &mut self,
        folder: &std::path::Path,
        stamp: &str,
        label: &str,
    ) -> Result<(), String> {
        if self.log.is_some() {
            return Err("This terminal is already being logged.".into());
        }
        self.log = Some(crate::terminal_log::TerminalLog::start(
            folder, stamp, label,
        )?);
        Ok(())
    }
    /// Waits until what was already read has reached the file.
    pub fn stop_log(&mut self) -> Option<crate::terminal_log::LogState> {
        let log = self.log.take()?;
        let state = log.state();
        drop(log);
        Some(state)
    }
    pub fn take_log_from(&mut self, previous: &mut Terminal) {
        self.log = previous.log.take();
    }
    pub fn log_state(&self) -> Option<crate::terminal_log::LogState> {
        self.log.as_ref().map(|log| log.state())
    }
    pub fn configure_colors(&mut self, foreground: &str, background: &str) {
        self.foreground = foreground.into();
        self.background = background.into();
        let replies = self.parser.callbacks_mut();
        replies.foreground = foreground.into();
        replies.background = background.into();
        self.dirty = true;
    }
    pub fn live_text(&mut self) -> String {
        let offset = self.parser.screen().scrollback();
        self.parser.screen_mut().set_scrollback(0);
        let text = self.parser.screen().contents();
        self.parser.screen_mut().set_scrollback(offset);
        text
    }
    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }
    pub fn transcript(&mut self) -> String {
        Self::transcript_screen(&mut self.parser)
    }
    fn transcript_screen(parser: &mut vt100::Parser<Replies>) -> String {
        let original = parser.screen().scrollback();
        let (rows, cols) = dimensions(parser.screen());
        parser.screen_mut().set_scrollback(usize::MAX);
        let mut remaining = parser.screen().scrollback();
        let mut lines = Vec::new();
        while remaining > 0 {
            parser.screen_mut().set_scrollback(remaining);
            let count = remaining.min(usize::from(rows));
            lines.extend(parser.screen().rows(0, cols).take(count));
            remaining -= count;
        }
        parser.screen_mut().set_scrollback(0);
        lines.extend(parser.screen().rows(0, cols));
        parser.screen_mut().set_scrollback(original);
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        lines.join("\n")
    }

    /// Shares this tab: see [`crate::tab_sharing`]. A tab shared already keeps its
    /// share.
    pub fn start_share(
        &mut self,
        bind: std::net::IpAddr,
        port: u16,
    ) -> Result<std::sync::Arc<crate::tab_sharing::Share>, String> {
        if self.ended || self.process_exited {
            return Err("This tab's connection has ended; there is nothing to share.".into());
        }
        if self.fixed_size.is_some() {
            return Err("This tab is itself another person's shared tab.".into());
        }
        if let Some(share) = self.share.as_ref().filter(|s| !s.is_stopped()) {
            return Ok(share.clone());
        }
        let share = crate::tab_sharing::Share::start(bind, port, dimensions(self.parser.screen()))?;
        self.share = Some(share.clone());
        Ok(share)
    }
    pub fn share(&self) -> Option<&std::sync::Arc<crate::tab_sharing::Share>> {
        self.share.as_ref()
    }
    pub fn stop_share(&mut self) {
        if let Some(share) = self.share.take() {
            share.stop();
        }
    }
    /// Another person's shared tab, joined with their invitation.
    pub fn shared_guest(
        invitation: &str,
        name: &str,
        rows: u16,
        cols: u16,
    ) -> Result<Self, String> {
        let invitation = crate::tab_sharing::Invitation::parse(invitation)?;
        let name = name.to_string();
        let mut terminal = Self::background(rows, cols, move |link, output, input| {
            run_guest(&invitation, &name, link, output, input)
        })?;
        terminal.status = "Joining".into();
        // A guest's tab follows the host's size, and never answers the host's programs itself:
        // the host's own tab does.
        terminal.fixed_size = Some((rows.clamp(2, 250), cols.clamp(10, 400)));
        Ok(terminal)
    }

    pub fn drain_output(&mut self) -> Result<(), String> {
        if let Some(share) = self.share.clone() {
            if share.is_stopped() {
                self.share = None;
            } else {
                let parser = &self.parser;
                let typed = share.pump(dimensions(parser.screen()), || {
                    parser.screen().state_formatted().into_bytes()
                });
                for bytes in typed {
                    if let Some(input) = &self.input {
                        let _ = input.try_send(Input::Bytes(bytes));
                    }
                }
            }
        }
        // Bound per-frame processing so busy commands cannot monopolize the GUI.
        for _ in 0..32 {
            match self.output.try_recv() {
                Ok(Output::Size(rows, cols)) => {
                    self.fixed_size = Some((rows, cols));
                    self.set_screen_size(rows, cols);
                    self.dirty = true;
                }
                Ok(Output::Bytes(bytes)) => {
                    if let Some(share) = &self.share {
                        share.output(&bytes);
                    }
                    for segment in self.stream.feed(&bytes) {
                        match segment {
                            Segment::Bytes(part) => {
                                if let Some(log) = &self.log {
                                    log.feed(&part);
                                }
                                self.parser.process(&part)
                            }
                            Segment::BackTab(count) => {
                                let (_, column) = self.parser.screen().cursor_position();
                                let target = back_tab(column, count);
                                self.parser
                                    .process(format!("\x1b[{}G", target + 1).as_bytes());
                            }
                        }
                    }
                    for reply in std::mem::take(&mut self.parser.callbacks_mut().bytes) {
                        if self.fixed_size.is_some() {
                            continue;
                        }
                        if let Some(input) = &self.input {
                            let _ = input.try_send(Input::Bytes(reply));
                        }
                        self.ready = true;
                    }
                    if self.ready {
                        for bytes in std::mem::take(&mut self.startup_input) {
                            if let Some(input) = &self.input {
                                input
                                    .try_send(Input::Bytes(bytes))
                                    .map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    self.dirty = true;
                    if !bytes.is_empty() {
                        self.outputs = self.outputs.saturating_add(1);
                        let now = std::time::Instant::now();
                        self.last_output = Some(now);
                        self.no_reply.output(now);
                    }
                }
                Ok(Output::Status(status)) => {
                    if !self.process_exited {
                        self.status = status;
                        self.dirty = true;
                    }
                }
                Ok(Output::End(status, code)) => {
                    self.exit_code = code;
                    self.status = status;
                    self.process_exited = true;
                    drop(self.input.take());
                    if let Some(master) = self.master.take() {
                        std::thread::spawn(move || drop(master));
                    }
                    self.link = None;
                    self.dirty = true;
                }
                Ok(Output::ReaderClosed) => {
                    self.reader_closed = true;
                    self.dirty = true;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        self.ended = self.process_exited && self.reader_closed;
        Ok(())
    }

    fn set_screen_size(&mut self, rows: u16, cols: u16) {
        // Moving lines back needs a sequence of its own, which cannot go inside another.
        let console = cfg!(windows) && self.master.is_some() && self.stream.between_sequences();
        resize_screen(&mut self.parser, rows, cols, console);
    }

    /// What changed on the screen, at this size. No rows or no columns keep the size it has.
    pub fn poll(&mut self, rows: u16, cols: u16) -> Result<Option<Frame>, String> {
        // What has come so far was drawn for the size the screen still has.
        self.drain_output()?;
        let asked = if rows == 0 || cols == 0 {
            dimensions(self.parser.screen())
        } else {
            (rows, cols)
        };
        let (rows, cols) = self.fixed_size.unwrap_or(asked);
        let rows = rows.clamp(2, 250);
        let cols = cols.clamp(10, 400);
        let now = std::time::Instant::now();
        let drawn = self
            .new_size
            .is_none_or(|size| size.is_drawn(self.outputs, self.last_output, now));
        if dimensions(self.parser.screen()) != (rows, cols) && drawn {
            if let Some(master) = &self.master {
                master.resize(size(rows, cols)).map_err(|e| e.to_string())?;
                self.set_screen_size(rows, cols);
                self.dirty = true;
                self.new_size = cfg!(windows).then_some(NewSize {
                    at: now,
                    outputs: self.outputs,
                });
            } else if let Some(link) = &self.link {
                link.resize(rows, cols);
                self.set_screen_size(rows, cols);
                self.dirty = true;
            }
        }
        if !self.dirty {
            return Ok(None);
        }
        self.dirty = false;
        let screen = self.parser.screen();
        let (row, column) = screen.cursor_position();
        Ok(Some(Frame {
            html: render_html_with(
                screen,
                &self.foreground,
                &self.background,
                &std::array::from_fn(|n| self.palette[n].as_str()),
            ),
            cells: render_cells(
                screen,
                &self.foreground,
                &self.background,
                &std::array::from_fn(|n| self.palette[n].as_str()),
                self.highlighter.as_deref(),
            ),
            plain: screen.contents(),
            row,
            column,
            cursor: !screen.hide_cursor() && screen.scrollback() == 0 && !self.ended,
            application_cursor: screen.application_cursor(),
            bracketed_paste: screen.bracketed_paste(),
            mouse: screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None,
            mouse_motion: screen.mouse_protocol_mode() == vt100::MouseProtocolMode::AnyMotion,
            cursor_style: cursor_style(screen),
            title: self.parser.callbacks().title.clone(),
            focus_reporting: self.parser.callbacks().focus_reporting,
            application_keypad: screen.application_keypad(),
            scrollback: screen.scrollback(),
            status: self.status.clone(),
            ended: self.ended,
        }))
    }
}

const WHEEL_LINES: i32 = 3;

/// Each piece ends at a Return, and text after the last one is a piece of its own.
fn paced_lines(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes
        .split_inclusive(|byte| *byte == b'\r')
        .map(<[u8]>::to_vec)
        .collect()
}

fn write_all(writer: &mut (impl Write + ?Sized), bytes: &[u8]) -> bool {
    writer.write_all(bytes).and_then(|_| writer.flush()).is_ok()
}

/// Gives a screen a new size. It keeps its newest lines by itself, also behind a full-screen program:
/// what no longer fits goes from the top into the history, and comes back when there is room again.
///
/// `console` is a program in Windows' own console (ConPTY). That one adds a taller screen's new rows
/// at the bottom and then draws the whole screen again, which would write over the lines that came
/// back, so there they go into the history again.
fn resize_screen(parser: &mut vt100::Parser<Replies>, rows: u16, cols: u16, console: bool) {
    if !console || rows <= dimensions(parser.screen()).0 {
        return parser.screen_mut().set_size(cells(rows), cells(cols));
    }
    let alternate = parser.screen().alternate_screen();
    if alternate {
        parser.process(b"\x1b[?47l");
    }
    let before = parser.screen().cursor_position().0;
    parser.screen_mut().set_size(cells(rows), cells(cols));
    let back = parser.screen().cursor_position().0.saturating_sub(before);
    if back > 0 {
        parser.process(format!("\x1b[{back}S\x1b[{back}A").as_bytes());
    }
    if alternate {
        parser.process(b"\x1b[?47h");
    }
}

/// Runs on the writer thread, and ends when the terminal closes its side, even during a paste,
/// because closing a console waits for its input to close.
pub(crate) fn local_shell() -> CommandBuilder {
    #[cfg(windows)]
    {
        let mut command = CommandBuilder::new("powershell.exe");
        command.args(["-NoLogo", "-NoProfile"]);
        command
    }
    #[cfg(not(windows))]
    CommandBuilder::new_default_prog()
}

/// So that a missing client is explained, rather than left to the terminal's own launch error.
fn program_exists(name: &str) -> bool {
    let names: Vec<String> = if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|extension| format!("{name}.{extension}"))
            .collect()
    } else {
        vec![name.to_string()]
    };
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|folder| names.iter().any(|name| folder.join(name).is_file()))
    })
}

fn run_serial(
    settings: &crate::Settings,
    link: &std::sync::Arc<crate::net_terminal::Link>,
    output: &SyncSender<Output>,
    input: Receiver<Input>,
) {
    let crate::Settings::Serial {
        device,
        baud,
        data_bits,
        parity,
        stop_bits,
        flow,
        ..
    } = settings
    else {
        return;
    };
    let say = |text: String| {
        let _ = output.send(Output::Bytes(text.into_bytes()));
    };
    let finish = |status: String, code: Option<u32>| {
        let _ = output.send(Output::End(status, code));
        let _ = output.send(Output::ReaderClosed);
    };
    let frame = crate::serial::framing(*data_bits, parity, *stop_bits);
    say(format!("Opening {device} at {baud} {frame}\u{2026}\r\n"));
    let opened = match crate::serial::open(device, *baud, *data_bits, parity, *stop_bits, flow) {
        Ok(opened) => opened,
        Err(error) => {
            say(format!("Could not open {device}: {error}\r\n"));
            return finish(format!("Could not open {device}: {error}"), None);
        }
    };
    say(format!("{device} is open.\r\n"));
    let mut writer = opened.writer;
    let mut reader = opened.reader;
    let writer_link = link.clone();
    let writer_output = output.clone();
    std::thread::spawn(move || {
        write_input_with_break(&mut writer, input, std::time::Duration::ZERO, |writer| {
            if writer_link.is_closed() {
                return false;
            }
            if let Err(error) = writer.set_break(true) {
                let _ = writer_output.send(Output::Status(format!(
                    "Could not send serial BREAK: {error}"
                )));
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
            if writer.set_break(false).is_err() {
                writer_link.hang_up();
                let _ = writer_output.send(Output::Bytes(
                    b"\r\nCould not clear serial BREAK. The port was closed.\r\n".to_vec(),
                ));
                return false;
            }
            let _ = writer_output.send(Output::Status("Serial BREAK sent.".into()));
            !writer_link.is_closed()
        });
    });
    let mut bytes = [0_u8; 4096];
    loop {
        if link.is_closed() {
            return finish("Disconnected".into(), Some(0));
        }
        match reader.read(&mut bytes) {
            Ok(0) => {}
            Ok(count) => {
                let _ = output.send(Output::Bytes(bytes[..count].to_vec()));
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(error) => {
                say(format!("\r\nThe serial port was lost: {error}\r\n"));
                return finish(format!("The serial port was lost: {error}"), None);
            }
        }
    }
}

fn new_generation() -> Result<String, String> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "Cannot generate terminal connection identity.")?;
    Ok(nonce.iter().map(|b| format!("{b:02x}")).collect())
}

/// Runs a whole plain TCP connection. What it says about itself goes through the terminal, so that
/// a failure is seen where the person is looking.
fn run_network(
    plan: crate::net_terminal::Plan,
    host: &str,
    port: u16,
    link: &crate::net_terminal::Link,
    output: &SyncSender<Output>,
    input: Receiver<Input>,
) {
    use crate::net_terminal::{connect, connect_through, read_all, Wire, WireWriter};
    let say = |text: String| {
        let _ = output.send(Output::Bytes(text.into_bytes()));
    };
    let finish = |status: String, code: Option<u32>| {
        let _ = output.send(Output::End(status, code));
        let _ = output.send(Output::ReaderClosed);
    };
    let name = plan.name;
    say(format!(
        "\x1b[2m{name} is not encrypted: anything typed here, including passwords, can be read on the network.\x1b[0m\r\nConnecting to {host}:{port}\u{2026}\r\n"
    ));
    if let Some(proxy) = &plan.proxy {
        say(format!(
            "Through the {} proxy {}:{}.\r\n",
            proxy.kind.name(),
            proxy.host,
            proxy.port
        ));
    }
    let opened = match &plan.proxy {
        Some(proxy) => connect_through(proxy, host, port),
        None => connect(host, port, plan.reserved_port),
    };
    let stream = match opened {
        Ok(stream) => stream,
        Err(error) => {
            say(format!("Could not connect: {error}\r\n"));
            return finish(format!("Could not connect: {error}"), None);
        }
    };
    link.attach(&stream);
    let wire = match stream.try_clone() {
        Ok(clone) => std::sync::Arc::new(Wire::new(clone, plan.protocol)),
        Err(error) => return finish(format!("Connection failed: {error}"), None),
    };
    link.set_wire(&wire);
    if let Err(error) = wire.greet() {
        say(format!("Connection failed: {error}\r\n"));
        return finish(format!("Connection failed: {error}"), None);
    }
    let writer = wire.clone();
    std::thread::spawn(move || write_input(&mut WireWriter(writer), input));
    let result = read_all(stream, &wire, link, |data| {
        let _ = output.send(Output::Bytes(data));
    });
    if link.is_closed() {
        return finish("Disconnected".into(), Some(0));
    }
    match result {
        Ok(()) => {
            say("\r\nThe connection was closed.\r\n".into());
            finish("The connection was closed".into(), Some(0));
        }
        Err(error) => {
            say(format!("\r\nThe connection was lost: {error}\r\n"));
            finish(format!("The connection was lost: {error}"), None);
        }
    }
}

/// The least time between two writes to a Windows console. What arrives less than a millisecond after the write
/// before it now and then stays in the console until the next key: a program in the terminal that reads as ssh.exe
/// does sees an Enter sent right behind its line only then. Seen on Windows 11 without LinXTerm too, about once
/// in 20,000 times, and once in 600 on a busy computer.
const CONSOLE_GAP: std::time::Duration = std::time::Duration::from_millis(5);

fn write_input(writer: &mut dyn Write, input: Receiver<Input>) {
    write_input_with_break(writer, input, std::time::Duration::ZERO, |_| false);
}

fn write_input_with_break<W: Write + ?Sized>(
    writer: &mut W,
    input: Receiver<Input>,
    gap: std::time::Duration,
    mut serial_break: impl FnMut(&mut W) -> bool,
) {
    use std::collections::VecDeque;
    use std::sync::mpsc::RecvTimeoutError;
    let mut waiting: VecDeque<Input> = VecDeque::new();
    let mut written: Option<std::time::Instant> = None;
    let mut write_all = |writer: &mut W, bytes: &[u8]| {
        if let Some(written) = written {
            std::thread::sleep(gap.saturating_sub(written.elapsed()));
        }
        let done = write_all(writer, bytes);
        written = Some(std::time::Instant::now());
        done
    };
    loop {
        let next = match waiting.pop_front() {
            Some(next) => next,
            None => match input.recv() {
                Ok(next) => next,
                Err(_) => return,
            },
        };
        match next {
            Input::SerialBreak => {
                if !serial_break(writer) {
                    return;
                }
            }
            Input::Bytes(mut bytes) => {
                // With a gap to keep, what is waiting already goes along, so that a fast mouse does not fill the
                // queue. Nothing joins an Escape: the console tells the key from a sequence by where a write ends.
                while !gap.is_zero() && waiting.is_empty() && bytes.last() != Some(&0x1b) {
                    match input.try_recv() {
                        Ok(Input::Bytes(more)) => bytes.extend(more),
                        Ok(other) => waiting.push_back(other),
                        Err(_) => break,
                    }
                }
                if !write_all(writer, &bytes) {
                    return;
                }
            }
            Input::Paced(lines, delay) => {
                let count = lines.len();
                'paste: for (index, line) in lines.into_iter().enumerate() {
                    if !write_all(writer, &line) {
                        return;
                    }
                    if index + 1 == count {
                        break;
                    }
                    let until = std::time::Instant::now() + delay;
                    loop {
                        let left = until.saturating_duration_since(std::time::Instant::now());
                        match input.recv_timeout(left) {
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                            // Ctrl+C reaches the program now, and ends the rest of the paste.
                            Ok(Input::Bytes(bytes)) if bytes.contains(&0x03) => {
                                if !write_all(writer, &bytes) {
                                    return;
                                }
                                break 'paste;
                            }
                            Ok(other) => waiting.push_back(other),
                        }
                    }
                }
            }
        }
    }
}

fn back_tab(column: u16, count: u16) -> u16 {
    let stops = column.saturating_sub(1) / 8;
    stops.saturating_sub(count.saturating_sub(1)) * 8
}

/// Line endings become Return, as typing them would. In a bracketed paste the text must not be
/// able to end the paste itself, or a pasted page could run a command, so escapes are removed.
fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let lines = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let safe: String = lines
            .chars()
            .filter(|c| !matches!(c, '\x1b' | '\u{9b}'))
            .collect();
        format!("\x1b[200~{safe}\x1b[201~").into_bytes()
    } else {
        lines.into_bytes()
    }
}

/// Normally far shorter. Bounded so that a stuck console cannot freeze closing a tab.
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// A guest's side of a shared tab: what the host's tab shows comes in, and what is typed goes out,
/// where the host drops it unless it let this guest type.
fn run_guest(
    invitation: &crate::tab_sharing::Invitation,
    name: &str,
    link: &std::sync::Arc<crate::net_terminal::Link>,
    output: &SyncSender<Output>,
    input: Receiver<Input>,
) {
    use crate::tab_sharing::{Heard, Joined};
    let say = |text: String| {
        let _ = output.send(Output::Status(text));
    };
    let end = |text: String| {
        let _ = output.send(Output::Bytes(format!("\r\n[{text}]\r\n").into_bytes()));
        let _ = output.send(Output::End(text, None));
        let _ = output.send(Output::ReaderClosed);
    };
    say(format!(
        "Connecting to {}:{}",
        invitation.host, invitation.port
    ));
    let mut joined = match Joined::connect(invitation, name) {
        Ok(joined) => joined,
        Err(e) => return end(e),
    };
    let mut can_type = false;
    let mut told = false;
    loop {
        if link.is_closed() {
            joined.close();
            return;
        }
        let heard = match joined.hear() {
            Ok(Some(heard)) => heard,
            Ok(None) => return end("The host closed the shared tab.".into()),
            Err(e) => return end(format!("The shared tab's connection failed: {e}")),
        };
        for item in heard {
            match item {
                Heard::Waiting(text) => say(text),
                Heard::Welcome {
                    rows,
                    cols,
                    can_type: typing,
                } => {
                    can_type = typing;
                    let _ = output.send(Output::Size(rows, cols));
                    say(if typing {
                        "Shared tab: you may type".into()
                    } else {
                        "Shared tab: watching".into()
                    });
                }
                Heard::Size { rows, cols } => {
                    let _ = output.send(Output::Size(rows, cols));
                }
                Heard::Screen(bytes) => {
                    let mut all = b"\x1b[0m\x1b[H\x1b[2J".to_vec();
                    all.extend(bytes);
                    let _ = output.send(Output::Bytes(all));
                }
                Heard::Output(bytes) => {
                    let _ = output.send(Output::Bytes(bytes));
                }
                Heard::Typing(typing) => {
                    can_type = typing;
                    told = false;
                    say(if typing {
                        "Shared tab: you may type".into()
                    } else {
                        "Shared tab: watching".into()
                    });
                }
                Heard::Refused(text) | Heard::End(text) => {
                    joined.close();
                    return end(text);
                }
            }
        }
        loop {
            match input.try_recv() {
                Ok(Input::Bytes(_) | Input::Paced(_, _)) if !can_type => {
                    if !told {
                        say("Watching only: the host has not let you type.".into());
                        told = true;
                    }
                }
                Ok(Input::Bytes(bytes)) => {
                    if let Err(e) = joined.send(&bytes) {
                        return end(format!("The shared tab's connection failed: {e}"));
                    }
                }
                Ok(Input::Paced(lines, _)) => {
                    if let Err(e) = joined.send(&lines.concat()) {
                        return end(format!("The shared tab's connection failed: {e}"));
                    }
                }
                Ok(Input::SerialBreak) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    joined.close();
                    return;
                }
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.stop_share();
        // Close input before the PTY; keep draining output on its reader thread.
        drop(self.input.take());
        if !self.process_exited {
            let _ = self.killer.kill();
        }
        self.close_console();
    }
}

fn color(
    value: vt100::Color,
    foreground: bool,
    theme: (&str, &str),
    palette: &[&str; 16],
) -> String {
    match value {
        vt100::Color::Default => if foreground { theme.0 } else { theme.1 }.into(),
        vt100::Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        vt100::Color::Idx(n) if n < 16 => palette[n as usize].into(),
        vt100::Color::Idx(n) if n >= 232 => {
            let v = 8 + (n - 232) * 10;
            format!("#{v:02x}{v:02x}{v:02x}")
        }
        vt100::Color::Idx(n) => {
            let v = n - 16;
            let component = |x| if x == 0 { 0 } else { 55 + 40 * x };
            format!(
                "#{:02x}{:02x}{:02x}",
                component(v / 36),
                component((v / 6) % 6),
                component(v % 6)
            )
        }
    }
}

/// Halfway to the background, which is how faint text looks in most terminals.
fn faded(foreground: &str, background: &str) -> String {
    let channels = |value: &str| -> Option<[u16; 3]> {
        let digits = value
            .strip_prefix('#')
            .filter(|v| v.len() == 6 && v.is_ascii())?;
        Some([
            u16::from_str_radix(&digits[0..2], 16).ok()?,
            u16::from_str_radix(&digits[2..4], 16).ok()?,
            u16::from_str_radix(&digits[4..6], 16).ok()?,
        ])
    };
    match (channels(foreground), channels(background)) {
        (Some(a), Some(b)) => format!(
            "#{:02x}{:02x}{:02x}",
            (a[0] + b[0]) / 2,
            (a[1] + b[1]) / 2,
            (a[2] + b[2]) / 2
        ),
        _ => foreground.into(),
    }
}

/// One cell's colours and style, as both renderers see them.
fn cell_style(
    cell: &vt100::Cell,
    foreground: &str,
    background: &str,
    palette: &[&str; 16],
) -> (String, String, u8) {
    let theme = (foreground, background);
    let (fg, bg) = if cell.inverse() {
        (
            color(cell.bgcolor(), false, theme, palette),
            color(cell.fgcolor(), true, theme, palette),
        )
    } else {
        (
            color(cell.fgcolor(), true, theme, palette),
            color(cell.bgcolor(), false, theme, palette),
        )
    };
    let fg = if cell.dim() { faded(&fg, &bg) } else { fg };
    let style =
        u8::from(cell.bold()) | (u8::from(cell.italic()) << 1) | (u8::from(cell.underline()) << 2);
    (fg, bg, style)
}

/// The global settings, with a session's own colour scheme in place of the global one, and its own
/// highlighting sets. A session scheme brings its own text and background colours and palette; a
/// session that chooses its own highlighting sets has exactly those on.
pub fn session_preferences(
    preferences: &crate::workspace::Preferences,
    session: Option<&crate::TerminalOptions>,
) -> crate::workspace::Preferences {
    let mut own = preferences.clone();
    if let Some(sets) = session.and_then(|s| s.highlight_sets.as_ref()) {
        own.highlighting = preferences.highlighting.with_sets(sets);
    }
    if let Some(scheme) = session
        .and_then(|s| s.color_scheme.as_deref())
        .and_then(terminal_colors::scheme)
    {
        own.foreground = scheme.foreground.into();
        own.background = scheme.background.into();
        own.color_scheme = scheme.id.into();
        own.palette.clear();
    }
    own
}

/// For each column of a row, the highlighting rule that matched it, if any: the row's text is
/// matched as it reads, a character at a time.
fn highlight_marks(
    screen: &vt100::Screen,
    row: u16,
    cols: u16,
    highlighter: &crate::highlight::Highlighter,
) -> Vec<Option<usize>> {
    let mut line = String::new();
    let mut column_of = Vec::new();
    for col in 0..cols {
        let cell = screen.cell(row, col).unwrap();
        if cell.is_wide_continuation() {
            continue;
        }
        let contents = cell.contents();
        let shown = if contents.is_empty() { " " } else { contents };
        for ch in shown.chars() {
            line.push(ch);
            column_of.push(col);
        }
    }
    let mut marks = vec![None; usize::from(cols)];
    for (index, mark) in highlighter.marks(&line).into_iter().enumerate() {
        if let Some(rule) = mark {
            marks[usize::from(column_of[index])].get_or_insert(rule);
        }
    }
    marks
}

fn render_cells(
    screen: &vt100::Screen,
    foreground: &str,
    background: &str,
    palette: &[&str; 16],
    highlighter: Option<&crate::highlight::Highlighter>,
) -> String {
    let (rows, cols) = dimensions(screen);
    let mut out: Vec<Vec<serde_json::Value>> = Vec::with_capacity(rows.into());
    for row in 0..rows {
        let marks = highlighter.map(|h| highlight_marks(screen, row, cols, h));
        let mut runs: Vec<serde_json::Value> = Vec::new();
        let mut text = String::new();
        let mut current: Option<(String, String, u8)> = None;
        let flush = |runs: &mut Vec<serde_json::Value>,
                     text: &mut String,
                     style: &Option<(String, String, u8)>| {
            if let (false, Some((fg, bg, flags))) = (text.is_empty(), style) {
                runs.push(serde_json::json!([std::mem::take(text), 1, fg, bg, flags]));
            }
        };
        for col in 0..cols {
            let cell = screen.cell(row, col).unwrap();
            if cell.is_wide_continuation() {
                continue;
            }
            let mut look = cell_style(cell, foreground, background, palette);
            if let (Some(h), Some(rule)) = (
                highlighter,
                marks.as_ref().and_then(|m| m[usize::from(col)]),
            ) {
                let own = cell.fgcolor() == vt100::Color::Default
                    && cell.bgcolor() == vt100::Color::Default
                    && !cell.inverse();
                if own || !h.keep_program_colors {
                    let shown = h.look(rule);
                    if let Some(fg) = &shown.foreground {
                        look.0 = fg.clone();
                    }
                    if let Some(bg) = &shown.background {
                        look.1 = bg.clone();
                    }
                    look.2 |= u8::from(shown.bold) | (u8::from(shown.underline) << 2);
                }
            }
            let contents = cell.contents();
            let shown = if contents.is_empty() { " " } else { contents };
            if cell.is_wide() {
                flush(&mut runs, &mut text, &current);
                runs.push(serde_json::json!([shown, 2, look.0, look.1, look.2]));
                current = None;
                continue;
            }
            if current.as_ref() != Some(&look) {
                flush(&mut runs, &mut text, &current);
                current = Some(look);
            }
            text.push_str(shown);
        }
        flush(&mut runs, &mut text, &current);
        out.push(runs);
    }
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".into())
}

fn render_html_with(
    screen: &vt100::Screen,
    foreground: &str,
    background: &str,
    palette: &[&str; 16],
) -> String {
    let (rows, cols) = dimensions(screen);
    let mut html = String::from("<pre style=\"margin:0;white-space:pre\">");
    for row in 0..rows {
        let mut previous = String::new();
        for col in 0..cols {
            let cell = screen.cell(row, col).unwrap();
            if cell.is_wide_continuation() {
                continue;
            }
            let (fg, bg) = if cell.inverse() {
                (
                    color(cell.bgcolor(), false, (foreground, background), palette),
                    color(cell.fgcolor(), true, (foreground, background), palette),
                )
            } else {
                (
                    color(cell.fgcolor(), true, (foreground, background), palette),
                    color(cell.bgcolor(), false, (foreground, background), palette),
                )
            };
            let fg = if cell.dim() { faded(&fg, &bg) } else { fg };
            let style = format!(
                "color:{fg};background-color:{bg};font-weight:{};font-style:{};text-decoration:{}",
                if cell.bold() { "bold" } else { "normal" },
                if cell.italic() { "italic" } else { "normal" },
                if cell.underline() {
                    "underline"
                } else {
                    "none"
                }
            );
            if style != previous {
                if !previous.is_empty() {
                    html.push_str("</span>");
                }
                html.push_str("<span style=\"");
                html.push_str(&style);
                html.push_str("\">");
                previous = style;
            }
            let content = cell.contents();
            if content.is_empty() {
                html.push(' ');
            } else {
                for ch in content.chars() {
                    match ch {
                        '&' => html.push_str("&amp;"),
                        '<' => html.push_str("&lt;"),
                        '>' => html.push_str("&gt;"),
                        _ => html.push(ch),
                    }
                }
            }
        }
        if !previous.is_empty() {
            html.push_str("</span>");
        }
        if row + 1 < rows {
            html.push('\n');
        }
    }
    html.push_str("</pre>");
    html
}
