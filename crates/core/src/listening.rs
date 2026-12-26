//! The ports this computer listens on, with the program behind each where the account may see
//! it: the Tools panel's Listening ports. Read only; nothing is closed or changed.
use serde::Serialize;
#[cfg(not(target_os = "macos"))]
use std::collections::BTreeMap;
use std::net::IpAddr;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listener {
    /// tcp or udp.
    pub protocol: &'static str,
    pub address: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
}

/// Whether the ports of other accounts' programs, and the system's, are sure to be among them.
pub const COMPLETE: bool = !cfg!(target_os = "macos");

/// Every TCP port listening and UDP port bound here, by port.
pub fn listening() -> Result<Vec<Listener>, String> {
    let mut found = read()?;
    found.sort_by(|a, b| (a.port, a.protocol, &a.address).cmp(&(b.port, b.protocol, &b.address)));
    found.dedup();
    Ok(found)
}

#[cfg(windows)]
fn read() -> Result<Vec<Listener>, String> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
        UDP_TABLE_OWNER_PID,
    };
    const V4: u32 = 2;
    const V6: u32 = 23;
    // A table: a count, then its rows, fetched with the size the system asks for.
    fn table(fetch: &dyn Fn(*mut core::ffi::c_void, *mut u32) -> u32) -> Result<Vec<u8>, String> {
        let mut size = 0u32;
        fetch(std::ptr::null_mut(), &mut size);
        for _ in 0..4 {
            let mut buffer = vec![0u8; size as usize + 1024];
            size = buffer.len() as u32;
            match fetch(buffer.as_mut_ptr().cast(), &mut size) {
                0 => return Ok(buffer),
                122 => continue, // ERROR_INSUFFICIENT_BUFFER: the table grew meanwhile.
                code => return Err(format!("Windows could not list the ports (error {code}).")),
            }
        }
        Err("Windows could not list the ports.".into())
    }
    fn rows<T: Copy>(buffer: &[u8]) -> Vec<T> {
        let count = u32::from_ne_bytes(buffer[..4].try_into().unwrap()) as usize;
        let start = 4usize.next_multiple_of(std::mem::align_of::<T>());
        (0..count)
            .filter_map(|i| {
                let at = start + i * std::mem::size_of::<T>();
                (at + std::mem::size_of::<T>() <= buffer.len())
                    .then(|| unsafe { std::ptr::read_unaligned(buffer[at..].as_ptr().cast::<T>()) })
            })
            .collect()
    }
    let port = |p: u32| u16::from_be((p & 0xffff) as u16);
    let names = process_names();
    let mut found = Vec::new();
    let mut push = |protocol: &'static str, address: IpAddr, port: u16, pid: u32| {
        found.push(Listener {
            protocol,
            address: address.to_string(),
            port,
            pid: Some(pid),
            program: names.get(&pid).cloned(),
        });
    };
    let tcp4 = table(&|p, s| unsafe {
        GetExtendedTcpTable(p, s, 0, V4, TCP_TABLE_OWNER_PID_LISTENER, 0)
    })?;
    for r in rows::<MIB_TCPROW_OWNER_PID>(&tcp4) {
        push(
            "tcp",
            IpAddr::from(r.dwLocalAddr.to_ne_bytes()),
            port(r.dwLocalPort),
            r.dwOwningPid,
        );
    }
    let tcp6 = table(&|p, s| unsafe {
        GetExtendedTcpTable(p, s, 0, V6, TCP_TABLE_OWNER_PID_LISTENER, 0)
    })?;
    for r in rows::<MIB_TCP6ROW_OWNER_PID>(&tcp6) {
        push(
            "tcp",
            IpAddr::from(r.ucLocalAddr),
            port(r.dwLocalPort),
            r.dwOwningPid,
        );
    }
    let udp4 = table(&|p, s| unsafe { GetExtendedUdpTable(p, s, 0, V4, UDP_TABLE_OWNER_PID, 0) })?;
    for r in rows::<MIB_UDPROW_OWNER_PID>(&udp4) {
        push(
            "udp",
            IpAddr::from(r.dwLocalAddr.to_ne_bytes()),
            port(r.dwLocalPort),
            r.dwOwningPid,
        );
    }
    let udp6 = table(&|p, s| unsafe { GetExtendedUdpTable(p, s, 0, V6, UDP_TABLE_OWNER_PID, 0) })?;
    for r in rows::<MIB_UDP6ROW_OWNER_PID>(&udp6) {
        push(
            "udp",
            IpAddr::from(r.ucLocalAddr),
            port(r.dwLocalPort),
            r.dwOwningPid,
        );
    }
    Ok(found)
}

#[cfg(windows)]
fn process_names() -> BTreeMap<u32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut names = BTreeMap::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            names.insert(
                entry.th32ProcessID,
                String::from_utf16_lossy(&entry.szExeFile[..len]),
            );
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    names
}

/// macOS has no /proc: `lsof` names the ports of this account's programs, and `netstat` every port. To a
/// program without a signature it knows, macOS 27 gives `netstat` no network ports at all, without an error,
/// so the ports of others can be missing: see `COMPLETE`.
#[cfg(target_os = "macos")]
fn read() -> Result<Vec<Listener>, String> {
    let run = |program: &str, arguments: &[&str]| {
        std::process::Command::new(program)
            .args(arguments)
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .map_err(|e| format!("This Mac could not list the ports: {e}"))
    };
    let mut ports = parse_netstat(&run("/usr/sbin/netstat", &["-anl", "-p", "tcp"])?);
    ports.extend(parse_netstat(&run(
        "/usr/sbin/netstat",
        &["-anl", "-p", "udp"],
    )?));
    // `lsof` ends with an error when it has nothing to tell.
    let owners = run(
        "/usr/sbin/lsof",
        &[
            "+c",
            "0",
            "-nPw",
            "-iTCP",
            "-iUDP",
            "-sTCP:LISTEN",
            "-FpctPn",
        ],
    )
    .map(|text| parse_lsof(&text))
    .unwrap_or_default();
    Ok(with_owners(ports, &owners))
}

/// The listening TCP and the unconnected UDP ports in the lines of macOS's `netstat -anl`.
#[cfg(target_os = "macos")]
fn parse_netstat(text: &str) -> Vec<Listener> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let kind = *f.first()?;
            let protocol = match kind.get(..3)? {
                "tcp" if f.get(5) == Some(&"LISTEN") => "tcp",
                "udp" if f.get(4) == Some(&"*.*") => "udp",
                _ => return None,
            };
            let (address, port) = f.get(3)?.rsplit_once('.')?;
            let address = match address {
                "*" if kind.ends_with('6') => "::",
                "*" => "0.0.0.0",
                address => address,
            };
            Some(Listener {
                protocol,
                address: address.into(),
                port: port.parse().ok()?,
                pid: None,
                program: None,
            })
        })
        .collect()
}

/// The same from `lsof -F`, with the program: a line for each field, told apart by its first letter.
#[cfg(target_os = "macos")]
fn parse_lsof(text: &str) -> Vec<Listener> {
    let (mut pid, mut program) = (None, None);
    let (mut six, mut protocol) = (false, "");
    let mut found = Vec::new();
    for line in text.lines() {
        let Some((field, value)) = line.split_at_checked(1) else {
            continue;
        };
        match field {
            "p" => (pid, program) = (value.parse().ok(), None),
            // A space in a name comes as \x20.
            "c" => program = Some(value.replace("\\x20", " ")),
            "t" => six = value == "IPv6",
            "P" => {
                protocol = match value {
                    "TCP" => "tcp",
                    "UDP" => "udp",
                    _ => "",
                }
            }
            // One with an arrow is a connection.
            "n" if !protocol.is_empty() && !value.contains("->") => {
                let Some((address, port)) = value.rsplit_once(':') else {
                    continue;
                };
                let Ok(port) = port.parse() else { continue };
                let address = match address {
                    "*" if six => "::",
                    "*" => "0.0.0.0",
                    address => address.trim_start_matches('[').trim_end_matches(']'),
                };
                found.push(Listener {
                    protocol,
                    address: address.into(),
                    port,
                    pid,
                    program: program.clone(),
                });
            }
            _ => {}
        }
    }
    found
}

/// Each port with the program that holds it: by its address, or, where the two tools write an address
/// differently, by its number when only one program has that. A port only `lsof` names is added.
#[cfg(target_os = "macos")]
fn with_owners(mut ports: Vec<Listener>, owners: &[Listener]) -> Vec<Listener> {
    for port in &mut ports {
        let same: Vec<&Listener> = owners
            .iter()
            .filter(|o| (o.protocol, o.port) == (port.protocol, port.port))
            .collect();
        let owner = same
            .iter()
            .find(|o| o.address == port.address)
            .or_else(|| same.first().filter(|f| same.iter().all(|o| o.pid == f.pid)));
        if let Some(owner) = owner {
            port.pid = owner.pid;
            port.program = owner.program.clone();
        }
    }
    for owner in owners {
        if !ports
            .iter()
            .any(|p| (p.protocol, p.port, p.pid) == (owner.protocol, owner.port, owner.pid))
        {
            ports.push(owner.clone());
        }
    }
    ports
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read() -> Result<Vec<Listener>, String> {
    let owners = socket_owners();
    let mut found = Vec::new();
    for (file, protocol, wanted) in [
        ("tcp", "tcp", "0A"),
        ("tcp6", "tcp", "0A"),
        ("udp", "udp", "07"),
        ("udp6", "udp", "07"),
    ] {
        let Ok(text) = std::fs::read_to_string(format!("/proc/net/{file}")) else {
            continue;
        };
        found.extend(parse_proc_net(&text, protocol, wanted).into_iter().map(
            |(address, port, inode)| {
                let pid = owners.get(&inode).copied();
                Listener {
                    protocol,
                    address: address.to_string(),
                    port,
                    pid,
                    program: pid
                        .and_then(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).ok())
                        .map(|c| c.trim().to_string()),
                }
            },
        ));
    }
    if found.is_empty() && !std::path::Path::new("/proc/net/tcp").exists() {
        return Err("This system has no /proc/net to read the ports from.".into());
    }
    Ok(found)
}

/// Which process holds each socket, by its inode, for the processes this account may see.
#[cfg(not(any(windows, target_os = "macos")))]
fn socket_owners() -> BTreeMap<u64, u32> {
    let mut owners = BTreeMap::new();
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return owners;
    };
    for process in processes.flatten() {
        let Ok(pid) = process.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            if let Some(inode) = std::fs::read_link(fd.path()).ok().and_then(|t| {
                t.to_str()?
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()
            }) {
                owners.entry(inode).or_insert(pid);
            }
        }
    }
    owners
}

/// The sockets in a /proc/net table in the state wanted: address, port and inode.
pub fn parse_proc_net(text: &str, _protocol: &str, wanted: &str) -> Vec<(IpAddr, u16, u64)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.get(3)? != &wanted {
                return None;
            }
            let (address, port) = f.get(1)?.split_once(':')?;
            let port = u16::from_str_radix(port, 16).ok()?;
            let address = match address.len() {
                8 => IpAddr::from(u32::from_str_radix(address, 16).ok()?.to_le_bytes()),
                32 => {
                    let mut bytes = [0u8; 16];
                    for word in 0..4 {
                        let value =
                            u32::from_str_radix(&address[word * 8..word * 8 + 8], 16).ok()?;
                        bytes[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
                    }
                    IpAddr::from(bytes)
                }
                _ => return None,
            };
            Some((address, port, f.get(9)?.parse().ok()?))
        })
        .collect()
}
