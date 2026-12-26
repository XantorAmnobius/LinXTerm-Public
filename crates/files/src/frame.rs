//! Frames on the channel: one kind byte, a little-endian `u32` length, then that many bytes.
//! The channel itself splits and joins messages as it likes, so frames are found in a byte stream.

/// Sent by the helper when it starts, and answered by LinXTerm. The payload is [`MAGIC`].
pub const HELLO: u8 = 1;
/// SFTP bytes.
pub const DATA: u8 = 2;
/// The sender is finished; the other side ends this helper session.
pub const CLOSE: u8 = 3;

/// The protocol both ends speak; a different payload in a hello ends the session.
pub const MAGIC: &[u8] = b"LinXTerm files 1";
/// No frame is larger, which bounds what either side ever buffers for one frame.
pub const MAX_PAYLOAD: usize = 256 * 1024;
const HEADER: usize = 5;

pub fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() <= MAX_PAYLOAD, "frame payload too large");
    let mut frame = Vec::with_capacity(HEADER + payload.len());
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    frame
}

#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    failed: bool,
}

impl Decoder {
    /// Every complete frame in what has arrived so far. Anything malformed is an error, and
    /// so is everything after it.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<(u8, Vec<u8>)>, String> {
        if self.failed {
            return Err("The channel already sent malformed data.".into());
        }
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        let mut start = 0;
        while self.buffer.len() - start >= HEADER {
            let kind = self.buffer[start];
            let length =
                u32::from_le_bytes(self.buffer[start + 1..start + HEADER].try_into().unwrap())
                    as usize;
            if !(HELLO..=CLOSE).contains(&kind) || length > MAX_PAYLOAD {
                self.failed = true;
                self.buffer.clear();
                return Err(format!("Malformed frame: kind {kind}, length {length}."));
            }
            if self.buffer.len() - start < HEADER + length {
                break;
            }
            frames.push((
                kind,
                self.buffer[start + HEADER..start + HEADER + length].to_vec(),
            ));
            start += HEADER + length;
        }
        self.buffer.drain(..start);
        Ok(frames)
    }
}
