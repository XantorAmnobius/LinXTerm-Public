//! Typing that gets nothing back. A connection that a firewall or VPN has dropped
//! without a word looks like a frozen terminal until SSH's keepalive gives up on it, and so does
//! output paused with Ctrl+S. This watches for either, so that the tab can say which it may be.
use serde::Serialize;
use std::time::{Duration, Instant};

/// How long typing goes without any output before the tab says so. A command that runs quietly
/// still shows what is typed, and a password prompt is answered sooner than this.
pub const NOTICE_AFTER: Duration = Duration::from_secs(10);
/// Output already on its way when Ctrl+S was sent does not mean that nothing is paused.
const IN_FLIGHT: Duration = Duration::from_secs(1);
const PAUSE: char = '\u{13}';
const RESUME: char = '\u{11}';

#[derive(Debug, Default)]
pub struct Watch {
    typed: Option<Instant>,
    paused: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct NoReply {
    /// Since the first thing typed that nothing followed.
    pub seconds: u64,
    /// Ctrl+S was the last of the two keys that pause and resume output.
    pub paused: bool,
}

impl NoReply {
    /// What an agent typing here is told, so that it neither repeats itself nor gives up on the tool.
    pub fn for_agent(&self) -> String {
        let seconds = self.seconds;
        if self.paused {
            format!("Nothing has come back here for {seconds} seconds since typing, and Ctrl+S paused this terminal's output. Ctrl+Q continues it.")
        } else {
            format!("Nothing has come back here for {seconds} seconds since typing, so this tab's connection may be lost. LinXTerm itself is working. Do not repeat the input: read the terminal again in a minute, or ask the person to choose Reconnect in the tab.")
        }
    }
}

/// Letters, Return and Ctrl+C show something nearly everywhere. Cursor keys, Escape and the reports
/// of a window gaining focus often change nothing, so they alone say nothing about the connection.
fn expects_reply(text: &str) -> bool {
    !text.starts_with('\u{1b}')
        && text
            .chars()
            .any(|c| !c.is_control() || matches!(c, '\r' | '\u{3}'))
}

impl Watch {
    pub fn typed(&mut self, text: &str, now: Instant) {
        if expects_reply(text) {
            self.typed.get_or_insert(now);
        }
        match text.chars().rev().find(|c| [PAUSE, RESUME].contains(c)) {
            Some(PAUSE) => self.paused = Some(now),
            Some(_) => self.paused = None,
            None => (),
        }
    }
    pub fn output(&mut self, now: Instant) {
        self.typed = None;
        if self
            .paused
            .is_some_and(|at| now.saturating_duration_since(at) > IN_FLIGHT)
        {
            self.paused = None;
        }
    }
    pub fn no_reply(&self, now: Instant) -> Option<NoReply> {
        let quiet = now.saturating_duration_since(self.typed?);
        (quiet >= NOTICE_AFTER).then(|| NoReply {
            seconds: quiet.as_secs(),
            paused: self.paused.is_some(),
        })
    }
}
