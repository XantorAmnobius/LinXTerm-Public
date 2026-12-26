# LinXTerm's architecture

LinXTerm is a Rust program with a Qt Quick window. This page is a map for people who want to read or change the code.

## The parts

| Crate or folder | What it is |
| --- | --- |
| `crates/core` | Everything that does not need a window: saved sessions and their checks, terminals, file connections, tunnels, VPNs, databases, reports, themes, the approval list and the risk meter. It has no Qt in it. |
| `crates/desktop` | The window. Rust and C++ under `src`, joined to Qt through CXX-Qt; the interface in `qml`; the artwork in `assets`. |
| `crates/cli` | `LinXTerm-MCP`, the program AI agents connect to, which also checks session files; the small starters that always start the installed version; and the setup program. |
| `crates/files` | The file helper: `linxterm-files.exe` runs on the Windows computer at the other end of an RDP tab, and the link both ends share. |
| `crates/smb-bridge` | `linxterm-smb`, a program of its own that serves a Windows computer's file shares as SFTP. |
| `crates/browser-hook` | A small library that lets the built-in browser's requests be decided by the blocking rules of extensions. |

`smb-bridge` and `browser-hook` are built on their own, each with its own lock file. The first needs library versions
that cannot be mixed with the SSH library's; the second is loaded only by the browser component.

## Rules the code keeps

- **The core knows nothing of Qt.** Whatever can be decided without a window is decided in `crates/core`, so the
  window, the command line and agents all get the same answer.
- **One owner for each connection.** The window owns its tabs' connections. An agent attached to the window works
  through that owner and never opens a second connection beside a person's.
- **Nothing connects by itself.** Starting LinXTerm, reading its files and planning a session never open a connection.
- **No secrets in session files.** Sessions hold connection details. Passwords go to the system's own credential
  store, and only when a person chooses so.
- **Programs are started with a list of arguments**, never with a command line put together from text.
- **What a remote system sends is data.** Names, pages, terminal output and file contents are never taken as
  instructions, and every size a server chooses is limited.
- **Missing is said.** A reading that is not available is shown as unavailable, never as a guess.

## Files

Everything LinXTerm keeps is in one folder: `%LOCALAPPDATA%\LinXTerm` on Windows and `~/.config/LinXTerm` on Linux, or
the absolute folder named in `LINXTERM_DATA_DIR`. A workspace has a folder of its own inside it. Each file has a
version of its format, is checked when it is read, and is replaced whole: it is written beside the old one and renamed
into place.

`sessions.json` holds the saved sessions and `workspace.json` the preferences and macros. `examples/sessions.json`
shows the format, and `LinXTerm-MCP validate FILE` checks a file.

## Terminals

- `terminal.rs` runs local shells and the system's OpenSSH in a pseudo-terminal (ConPTY on Windows). OpenSSH itself
  decides about host keys and signing in; LinXTerm hands it the answers a person gives through a private askpass
  channel (`credentials.rs`).
- `net_terminal.rs` speaks Telnet, Rlogin and Rsh, and `serial.rs` talks to serial ports, without another program.
- Reader and writer threads keep the output flowing; the window asks for the screen when it draws. `terminal_grid.h`
  draws it on a fixed grid of cells, so the program, the pointer and the picture agree about where each character is.
- `reconnect.rs` decides when a lost connection is tried again. Each try is a new generation: input meant for the old
  one is refused, not sent to the new one.

## Files on other systems

`crates/core/src/sftp` is the file connection: one thread of its own for each, with one job at a time and a queue.
SFTP over SSH, SCP, FTP and FTPS, Amazon S3, Windows shares and the RDP file helper all sit behind it, so the file
panel, File tabs, the editor, the transfer queue and agents work the same way with each. Downloads and uploads go to a
temporary name first and are renamed when complete. A folder is deleted in two steps: what would go is counted and
shown, and then only exactly that is deleted.

## Remote desktops

- RDP uses Microsoft's own control on Windows (`rdp_native.h`) and FreeRDP 3 on Linux (`rdp_linux.cpp`), drawn inside
  the tab.
- VNC is LinXTerm's own client (`vnc.rs`, with the wire format apart in `vnc/wire.rs`).
- `desktop.rs` gives out pictures of a desktop with a number, and an action has to name the picture it was chosen
  from.

## Networks

- `sftp/forward.rs` carries local, remote and SOCKS tunnels; `proxy.rs` reaches a host through a proxy.
- `vpn/` signs in to GlobalProtect, AnyConnect and FortiGate, and speaks WireGuard. `vpn/stack.rs` is a TCP/IP stack
  inside LinXTerm, so only the sessions that ask for the VPN use it, and this computer's own routes do not change.
- `browser_router.rs` gives each browser tab the proxy of its own session.

## Agents

`crates/cli/src/mcp.rs` speaks the Model Context Protocol on standard input and output. It works by itself with what
was granted when it started, or attached to the window over an authenticated connection on this computer
(`agent_bridge.rs`).

`approvals.rs` judges each request by the person's list: allowed, refused, or held until a person answers. `risk/`
scores each line on this computer, after undoing the usual ways to disguise a command. See [AI agents](mcp.md) for how
it is used, and [what agents can use](agent-tools.md) for the tools.

## The window

`WorkspaceHub.qml` owns the tabs, and each window is a `WorkspaceWindow.qml`. `src/model.rs` declares what QML may
call; the `*_bridge.rs` files beside it answer, one file for each area, and hand the work to the core. Colours, sizes
and corners come from `Theme.qml`, so that a theme changes all of them. A theme is data only: see [Making a
theme](theming.md).

## Building and packaging

The README says how to build. `scripts/build-*` make the programs, `scripts/package-*` put a package together with Qt
and the licences of everything in it, and `LinXTerm-MCP make-setup` turns a Windows package into the setup program.
`scripts/version.txt` holds the version that every program and package shows.
