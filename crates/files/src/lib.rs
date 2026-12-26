//! The LinXTerm file helper and the link both ends share.
//!
//! An RDP connection carries a private static virtual channel named [`CHANNEL`]. The helper, run on
//! the remote computer by its signed-in user, serves that user's files over it as SFTP. LinXTerm
//! sends SFTP requests and reads the answers; the helper never asks LinXTerm for anything.
//! Everything that crosses the channel is a frame: see [`frame`].
pub mod controls;
pub mod frame;
pub mod link;
pub mod monitor;
pub mod server;

pub use link::{Endpoint, Link, LinkStream};

/// The extension that types text in the remote desktop, as its user would: characters the RDP
/// keyboard layout has no key for. Offered on Windows only.
pub const TYPE_EXTENSION: &str = "type@linxterm.org";
/// Characters typed in one request, at most.
pub const MOST_TYPED: usize = 4096;

/// The extensions that read the remote desktop's controls and act on one: see [`controls`]. Each
/// takes a JSON request in a string. Reading answers with the tree, as JSON in a string, in an
/// extended reply; acting answers with a status. Offered on Windows only.
pub const CONTROLS_EXTENSION: &str = "controls@linxterm.org";
pub const CONTROL_ACT_EXTENSION: &str = "control-act@linxterm.org";

/// The extension that says what the remote computer is doing, for the monitoring strip: see
/// [`monitor`]. It takes a JSON request in a string ({"processes":true} to read them too) and
/// answers with one sample, as JSON in a string, in an extended reply. Offered on Windows only.
pub const MONITOR_EXTENSION: &str = "monitor@linxterm.org";

/// The static virtual channel's name: at most seven ASCII characters.
pub const CHANNEL: &str = "LXTFILE";
