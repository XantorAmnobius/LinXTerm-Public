//! Reaching a host by name, and going on listening, done alike wherever LinXTerm does either itself.
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// How long an address may take before the host's next one is tried.
const PER_ADDRESS: Duration = Duration::from_secs(5);

/// The order to try a host's addresses in: the system's, but with the first of the other kind second,
/// so that a network with broken IPv6 costs one wait and not one for each IPv6 address.
fn in_turn(addresses: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let mut turn = addresses;
    if let Some(other) = turn
        .first()
        .and_then(|first| turn.iter().position(|a| a.is_ipv4() != first.is_ipv4()))
    {
        let address = turn.remove(other);
        turn.insert(1, address);
    }
    turn
}

/// Connects to `host`, trying every address its name has. Each gets a few seconds, and the last one
/// all of `limit`; a host with a single address has all of it too.
pub fn connect(host: &str, port: u16, limit: Duration) -> Result<TcpStream, String> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let addresses = in_turn(
        (bare, port)
            .to_socket_addrs()
            .map_err(|e| format!("Cannot find {bare}: {e}"))?
            .collect(),
    );
    let mut failure = format!("Cannot find {bare}.");
    for (at, address) in addresses.iter().enumerate() {
        let wait = if at + 1 == addresses.len() {
            limit
        } else {
            limit.min(PER_ADDRESS)
        };
        match TcpStream::connect_timeout(address, wait) {
            Ok(stream) => return Ok(stream),
            Err(e) => failure = format!("Cannot reach {bare}: {e}"),
        }
    }
    Err(failure)
}

/// How long a listener waits after an accept that gave no connection; it always goes on listening. A
/// visitor who left before being let in is an error on Windows, and too many open files is one
/// anywhere, but neither says anything about the listener.
pub fn pause_after(error: &std::io::Error, idle: Duration) -> Duration {
    match error.kind() {
        ErrorKind::WouldBlock => idle,
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::Interrupted => {
            Duration::ZERO
        }
        _ => Duration::from_millis(200),
    }
}
