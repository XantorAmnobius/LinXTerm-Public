//! Serial ports: the settings a saved session holds, and finding what this computer has.
use serde::{Deserialize, Serialize};
use serialport::{DataBits, FlowControl, Parity, StopBits};
use std::io::Write;
use std::time::Duration;

/// How often a read gives up waiting, so that closing the tab is noticed.
const READ_WAIT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    #[default]
    Cr,
    Lf,
    CrLf,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InputOptions {
    pub local_echo: bool,
    pub line_ending: LineEnding,
}

impl InputOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

impl LineEnding {
    /// Enter and paste line boundaries reach here as carriage returns.
    pub(crate) fn encode(self, mut bytes: Vec<u8>) -> Vec<u8> {
        match self {
            Self::Cr => bytes,
            Self::Lf => {
                for byte in &mut bytes {
                    if *byte == b'\r' {
                        *byte = b'\n';
                    }
                }
                bytes
            }
            Self::CrLf => {
                let mut encoded = Vec::with_capacity(bytes.len());
                for byte in bytes {
                    encoded.push(byte);
                    if byte == b'\r' {
                        encoded.push(b'\n');
                    }
                }
                encoded
            }
        }
    }
}

/// Render text locally without letting typed control sequences change the terminal.
pub(crate) fn echo(text: &str) -> String {
    if text.starts_with('\x1b') {
        return String::new();
    }
    let mut output = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                output.push_str("\r\n");
            }
            '\n' => output.push_str("\r\n"),
            '\x08' | '\x7f' => output.push_str("\x08 \x08"),
            '\t' => output.push(c),
            c if !c.is_control() => output.push(c),
            _ => {}
        }
    }
    output
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PortInfo {
    pub name: String,
    pub description: String,
}

/// Whatever this computer reports. A port it does not list can still be typed in by name.
pub fn available_ports() -> Vec<PortInfo> {
    let mut ports: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|port| PortInfo {
            description: match &port.port_type {
                serialport::SerialPortType::UsbPort(usb) => usb
                    .product
                    .clone()
                    .unwrap_or_else(|| format!("USB {:04x}:{:04x}", usb.vid, usb.pid)),
                serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                serialport::SerialPortType::PciPort => "PCI".into(),
                serialport::SerialPortType::Unknown => String::new(),
            },
            name: port.port_name,
        })
        .collect();
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    ports
}

pub fn validate(
    device: &str,
    baud: u32,
    data_bits: u8,
    parity: &str,
    stop_bits: u8,
    flow: &str,
) -> Result<(), String> {
    if device.trim().is_empty() || device.len() > 256 || device.chars().any(char::is_control) {
        return Err(
            "Enter the serial port, such as COM3, /dev/ttyUSB0 or /dev/cu.usbserial.".into(),
        );
    }
    if !(50..=4_000_000).contains(&baud) {
        return Err("The serial speed must be from 50 to 4000000.".into());
    }
    if !(5..=8).contains(&data_bits) {
        return Err("Data bits must be from 5 to 8.".into());
    }
    if !matches!(parity, "none" | "even" | "odd") {
        return Err("Parity must be none, even or odd.".into());
    }
    if !matches!(stop_bits, 1 | 2) {
        return Err("Stop bits must be 1 or 2.".into());
    }
    if !matches!(flow, "none" | "hardware" | "software") {
        return Err("Flow control must be none, hardware or software.".into());
    }
    Ok(())
}

/// The usual short form, such as 8N1.
pub fn framing(data_bits: u8, parity: &str, stop_bits: u8) -> String {
    let letter = match parity {
        "even" => 'E',
        "odd" => 'O',
        _ => 'N',
    };
    format!("{data_bits}{letter}{stop_bits}")
}

pub struct Opened {
    pub reader: Box<dyn serialport::SerialPort>,
    pub writer: SerialWriter,
}

/// Lets the terminal's writer thread use a port through plain `Write`.
pub struct SerialWriter(Box<dyn serialport::SerialPort>);

impl SerialWriter {
    pub(crate) fn set_break(&self, enabled: bool) -> serialport::Result<()> {
        if enabled {
            self.0.set_break()
        } else {
            self.0.clear_break()
        }
    }
}

impl Write for SerialWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// macOS refuses to set a speed on a virtual port, such as one `socat` makes: a terminal device behind
/// a link, where a real port is /dev/cu.something. The library leaves the speed alone when it is 0.
fn speedless(device: &str) -> bool {
    cfg!(target_os = "macos")
        && std::fs::canonicalize(device).is_ok_and(|real| {
            real.to_str()
                .and_then(|name| name.strip_prefix("/dev/ttys"))
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_hexdigit()))
        })
}

pub fn open(
    device: &str,
    baud: u32,
    data_bits: u8,
    parity: &str,
    stop_bits: u8,
    flow: &str,
) -> Result<Opened, String> {
    let reader = serialport::new(device, if speedless(device) { 0 } else { baud })
        .data_bits(match data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        })
        .parity(match parity {
            "even" => Parity::Even,
            "odd" => Parity::Odd,
            _ => Parity::None,
        })
        .stop_bits(if stop_bits == 2 {
            StopBits::Two
        } else {
            StopBits::One
        })
        .flow_control(match flow {
            "hardware" => FlowControl::Hardware,
            "software" => FlowControl::Software,
            _ => FlowControl::None,
        })
        .timeout(READ_WAIT)
        .open()
        .map_err(|error| error.to_string())?;
    let writer = reader.try_clone().map_err(|error| error.to_string())?;
    Ok(Opened {
        reader,
        writer: SerialWriter(writer),
    })
}
