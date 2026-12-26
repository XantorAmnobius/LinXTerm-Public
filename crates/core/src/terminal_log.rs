//! Writes what a terminal shows to a text file, as lines a person can read.
//!
//! Only started on request or by an explicit setting. A log holds whatever the terminal showed,
//! so it is created readable by this user only. Writing happens on its own thread, so that a slow
//! disk cannot hold up the window.
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

/// A log stops here rather than filling the disk, and says so.
const MOST_LOG_BYTES: u64 = 1 << 30;
const MOST_LINE_CHARS: usize = 16_384;
/// At the largest read size this holds about 16 MiB waiting for a stalled disk.
const QUEUED_READS: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    Csi,
    Text,
    TextEscape,
}

/// Follows a line as it is edited, so that progress bars and corrected typing log as what they ended as.
pub struct LogText {
    state: State,
    parameters: String,
    line: Vec<char>,
    column: usize,
    partial: Vec<u8>,
    full_screen: bool,
}

impl Default for LogText {
    fn default() -> Self {
        Self {
            state: State::Ground,
            parameters: String::new(),
            line: Vec::new(),
            column: 0,
            partial: Vec::new(),
            full_screen: false,
        }
    }
}

const FULL_SCREEN_NOTE: &str = "[full-screen program: not logged]";

fn line_text(line: &[char]) -> String {
    let text: String = line.iter().collect();
    text.trim_end().to_string()
}

impl LogText {
    pub fn feed(&mut self, input: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &byte in input {
            self.byte(byte, &mut lines);
        }
        lines
    }

    /// What is left when the log ends: the prompt, or a line with no ending yet.
    pub fn finish(&mut self) -> Option<String> {
        let text = line_text(&self.line);
        self.line.clear();
        self.column = 0;
        (!text.is_empty()).then_some(text)
    }

    fn byte(&mut self, byte: u8, lines: &mut Vec<String>) {
        match self.state {
            State::Ground => self.ground(byte, lines),
            State::Escape => self.escape(byte),
            State::EscapeIntermediate => {
                if byte >= 0x30 {
                    self.state = State::Ground;
                }
            }
            State::Csi => match byte {
                0x20..=0x3f if self.parameters.len() < 64 => self.parameters.push(byte as char),
                0x40..=0x7e => {
                    self.state = State::Ground;
                    self.csi(byte as char, lines);
                }
                0x18 | 0x1a => self.state = State::Ground,
                0x1b => self.state = State::Escape,
                _ => {}
            },
            State::Text => match byte {
                0x07 | 0x18 | 0x1a => self.state = State::Ground,
                0x1b => self.state = State::TextEscape,
                _ => {}
            },
            State::TextEscape => {
                self.state = State::Ground;
                if byte != b'\\' {
                    self.escape(byte);
                }
            }
        }
    }

    fn escape(&mut self, byte: u8) {
        self.state = match byte {
            b'[' => {
                self.parameters.clear();
                State::Csi
            }
            b']' | b'P' | b'_' | b'^' | b'X' => State::Text,
            0x1b => State::Escape,
            0x20..=0x2f => State::EscapeIntermediate,
            _ => State::Ground,
        };
    }

    fn ground(&mut self, byte: u8, lines: &mut Vec<String>) {
        if !self.partial.is_empty() {
            if byte & 0xc0 == 0x80 && self.partial.len() < 4 {
                self.partial.push(byte);
                if let Ok(text) = std::str::from_utf8(&self.partial) {
                    let character = text.chars().next().unwrap_or('\u{fffd}');
                    self.partial.clear();
                    self.put(character, lines);
                }
                return;
            }
            self.partial.clear();
            self.put('\u{fffd}', lines);
        }
        match byte {
            0x1b => self.state = State::Escape,
            b'\n' => {
                if !self.full_screen {
                    lines.push(line_text(&self.line));
                }
                self.line.clear();
                self.column = 0;
            }
            b'\r' => self.column = 0,
            0x08 => self.column = self.column.saturating_sub(1),
            b'\t' => self.column = (self.column / 8 + 1) * 8,
            0x20..=0x7e => self.put(byte as char, lines),
            0xc2..=0xf4 => self.partial.push(byte),
            0x80..=0xff => self.put('\u{fffd}', lines),
            _ => {}
        }
    }

    fn put(&mut self, character: char, lines: &mut Vec<String>) {
        if self.full_screen {
            return;
        }
        if self.column >= MOST_LINE_CHARS {
            lines.push(line_text(&self.line));
            self.line.clear();
            self.column = 0;
        }
        if self.line.len() <= self.column {
            self.line.resize(self.column + 1, ' ');
        }
        self.line[self.column] = character;
        self.column += 1;
    }

    fn csi(&mut self, last: char, lines: &mut Vec<String>) {
        if let Some(private) = self.parameters.strip_prefix('?') {
            let alternate = private
                .split(';')
                .any(|mode| matches!(mode, "47" | "1047" | "1049"));
            if alternate && (last == 'h' || last == 'l') {
                let entering = last == 'h';
                if entering && !self.full_screen {
                    let text = line_text(&self.line);
                    if !text.is_empty() {
                        lines.push(text);
                    }
                    lines.push(FULL_SCREEN_NOTE.into());
                }
                self.full_screen = entering;
                self.line.clear();
                self.column = 0;
            }
            return;
        }
        let number = |index: usize| -> usize {
            self.parameters
                .split(';')
                .nth(index)
                .and_then(|value| value.parse().ok())
                .unwrap_or(0)
                // More than any line holds, so that adding to it stays within a number.
                .min(MOST_LINE_CHARS * 2)
        };
        let (first, count) = (number(0), number(0).max(1));
        let second = number(1).max(1);
        match last {
            'K' => match first {
                0 => self.line.truncate(self.column),
                1 => {
                    let end = (self.column + 1).min(self.line.len());
                    self.line[..end].fill(' ');
                }
                2 => self.line.clear(),
                _ => {}
            },
            'C' => self.column = (self.column + count).min(MOST_LINE_CHARS),
            'D' => self.column = self.column.saturating_sub(count),
            'G' => self.column = (count - 1).min(MOST_LINE_CHARS),
            'P' => {
                let end = (self.column + count).min(self.line.len());
                if self.column < end {
                    self.line.drain(self.column..end);
                }
            }
            '@' if self.column < self.line.len() => {
                let spaces = count.min(MOST_LINE_CHARS - self.line.len().min(MOST_LINE_CHARS));
                self.line
                    .splice(self.column..self.column, std::iter::repeat_n(' ', spaces));
            }
            'X' => {
                let end = (self.column + count).min(self.line.len());
                if self.column < end {
                    self.line[self.column..end].fill(' ');
                }
            }
            // A move to another row: this model has one line, so what was there is complete.
            'H' | 'A' | 'B' | 'E' | 'F' | 'd' | 'J' => {
                let text = line_text(&self.line);
                if !text.is_empty() && !self.full_screen {
                    lines.push(text);
                }
                self.line.clear();
                self.column = if last == 'H' { second - 1 } else { 0 };
            }
            _ => {}
        }
    }
}

/// A name that is safe on every system, whatever the tab is called.
fn file_part(value: &str) -> String {
    let safe: String = value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let safe = safe.trim().trim_matches('.').trim();
    if safe.is_empty() {
        "terminal".into()
    } else {
        safe.into()
    }
}

fn create_file(
    folder: &Path,
    stamp: &str,
    label: &str,
) -> Result<(PathBuf, std::fs::File), String> {
    if !folder.is_absolute() {
        return Err("Choose a full path for the log folder.".into());
    }
    if !folder.is_dir() {
        return Err(format!(
            "The log folder {} does not exist.",
            folder.display()
        ));
    }
    let base = format!("{}_{}", file_part(stamp), file_part(label));
    for attempt in 1..1000 {
        let name = if attempt == 1 {
            format!("{base}.log")
        } else {
            format!("{base}-{attempt}.log")
        };
        let path = folder.join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("The log file could not be created: {error}")),
        }
    }
    Err("Too many log files with this name in that folder.".into())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LogState {
    pub path: String,
    /// Why logging stopped or lost text. The log's file holds what was written before that.
    pub problem: Option<String>,
}

pub struct TerminalLog {
    path: PathBuf,
    sender: Option<SyncSender<Vec<u8>>>,
    problem: Arc<Mutex<Option<String>>>,
    dropped: Arc<AtomicU64>,
    worker: Option<std::thread::JoinHandle<()>>,
}

fn write_lines(
    file: &mut std::fs::File,
    lines: &[String],
    written: &mut u64,
) -> Result<(), String> {
    let mut block = String::new();
    for line in lines {
        block.push_str(line);
        block.push('\n');
    }
    if *written + block.len() as u64 > MOST_LOG_BYTES {
        return Err("This log reached its 1 GiB limit and has stopped.".into());
    }
    file.write_all(block.as_bytes())
        .map_err(|error| format!("Logging stopped: {error}"))?;
    *written += block.len() as u64;
    Ok(())
}

fn run_worker(
    receiver: Receiver<Vec<u8>>,
    mut file: std::fs::File,
    problem: Arc<Mutex<Option<String>>>,
    dropped: Arc<AtomicU64>,
) {
    let mut text = LogText::default();
    let mut written = 0;
    let mut reported = 0;
    let mut failed = false;
    while let Ok(bytes) = receiver.recv() {
        if failed {
            continue;
        }
        let mut lines = text.feed(&bytes);
        let lost = dropped.load(Ordering::Relaxed);
        if lost > reported {
            lines.push(format!(
                "[LinXTerm: {} bytes were not logged because the disk was too slow]",
                lost - reported
            ));
            reported = lost;
        }
        if let Err(error) = write_lines(&mut file, &lines, &mut written) {
            *problem.lock().unwrap() = Some(error);
            failed = true;
        }
    }
    if !failed {
        if let Some(rest) = text.finish() {
            if let Err(error) = write_lines(&mut file, &[rest], &mut written) {
                *problem.lock().unwrap() = Some(error);
            }
        }
    }
    let _ = file.flush();
}

impl TerminalLog {
    pub fn start(folder: &Path, stamp: &str, label: &str) -> Result<Self, String> {
        let (path, file) = create_file(folder, stamp, label)?;
        let (sender, receiver) = sync_channel(QUEUED_READS);
        let problem = Arc::new(Mutex::new(None));
        let dropped = Arc::new(AtomicU64::new(0));
        let worker = {
            let (problem, dropped) = (problem.clone(), dropped.clone());
            std::thread::spawn(move || run_worker(receiver, file, problem, dropped))
        };
        Ok(Self {
            path,
            sender: Some(sender),
            problem,
            dropped,
            worker: Some(worker),
        })
    }

    pub fn feed(&self, bytes: &[u8]) {
        if let Some(sender) = &self.sender {
            if sender.try_send(bytes.to_vec()).is_err() {
                self.dropped
                    .fetch_add(bytes.len() as u64, Ordering::Relaxed);
            }
        }
    }

    pub fn state(&self) -> LogState {
        LogState {
            path: self.path.display().to_string(),
            problem: self.problem.lock().unwrap().clone(),
        }
    }
}

impl Drop for TerminalLog {
    fn drop(&mut self) {
        // Everything already read must reach the file, even when the application is exiting.
        drop(self.sender.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
