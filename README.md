# LinXTerm

LinXTerm is a free, open-source workspace for working on other computers, for **Windows 11**, **Ubuntu and Kubuntu
24.04 and 26.04**, and, as a first preview, **Macs with Apple silicon**. SSH terminals, remote desktops, file transfer
and the tools around them are in one window with tabs.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/linxterm-light.png">
  <img alt="LinXTerm's window: a server's files on the left, and an SSH terminal in a tab" src="docs/images/linxterm-dark.png">
</picture>

This is a pre-release. It is used every day, but some parts have not yet met every kind of real server. The [release
notes](CHANGELOG.md) list what it can do and its known issues.

## What it does

- **Terminals.** SSH with jump hosts, proxies, tunnels and agent forwarding; Telnet, Rlogin, Rsh, serial ports, Mosh,
  WSL and local shells. Split panes, detachable tabs, tab groups, layouts, macros, and typing into many terminals at
  once.
- **Remote desktops.** RDP and VNC in tabs, with the clipboard, sound, printers, drives and every screen for RDP.
- **Files.** SFTP, SCP, FTP and FTPS, Amazon S3 and this computer, in a side panel and in two-pane tabs, with a
  transfer queue, folder comparing and synchronising, and a text editor that compares files.
- **Monitoring.** Processor, memory, disks, network and processes of your servers, and scheduled reports with alerts.
- **Networks.** SSH tunnels, proxies, and VPN connections that only LinXTerm uses: GlobalProtect, Cisco AnyConnect,
  FortiGate and WireGuard.
- **Databases.** PostgreSQL, MariaDB and MySQL, SQL Server, Oracle and SQLite.
- **Web pages** in tabs, in a built-in browser or your installed Chrome or Firefox.
- **AI agents**, through an MCP server, only as far as you allow. See [AI agents](docs/mcp.md).
- **Your own look.** Dark and light, nine built-in themes, a theme builder, and [themes you make](docs/theming.md).

## Installing

Download from the [Releases page](https://github.com/XantorAmnobius/LinXTerm-Public/releases):

- **Windows 11 (x64):** the setup program, for you alone or for everyone on the computer, or a zip. The built-in
  browser is a separate download because of its size: the zip with **Browser** in its name.
- **Ubuntu and Kubuntu:** one `.deb` for 24.04 and 26.04, a `.deb` for 24.04 with a newer Qt, an AppImage, or an
  archive. Or add [LinXTerm's update source](docs/getting-started.md#updates-on-ubuntu), and new versions come with
  Ubuntu's own updates.
- **Mac with Apple silicon (M1 or newer), macOS 13 or newer:** a preview, as a disk image. See
  [what to know first](docs/getting-started.md#the-mac-preview).

The programs are not signed yet, so Windows SmartScreen says that the publisher is unknown. Check the download against
`SHA256SUMS`, then choose **More info** and **Run anyway**. A Mac asks too, in
[its own way](docs/getting-started.md#the-mac-preview). [Signing](#signing) says what is planned.

[Getting started](docs/getting-started.md) covers installing, your first session, and where LinXTerm keeps its data.

## Security and privacy

- Nothing connects until you open a session.
- Session files never hold passwords. Passwords are saved only if you choose, in the system's own store: Windows
  Credential Manager, the Secret Service or KDE Wallet on Linux, or the Keychain on a Mac. LinXTerm shows them only after a master password.
- SSH host keys and certificates are shown for you to confirm.
- LinXTerm sends nothing about you or your computer anywhere. It uses the internet by itself only for what you turn
  on: a check for updates at start, the browser's blocking lists and extension updates, scheduled reports, and an AI
  service for the text editor.

To report a security problem, see [SECURITY.md](SECURITY.md).

## Signing

| System | Today | Planned |
| --- | --- | --- |
| Ubuntu and Kubuntu | [LinXTerm's update source](docs/getting-started.md#updates-on-ubuntu) is signed with LinXTerm's own key, and `apt` checks it at every update. The other downloads have checksums in `SHA256SUMS`. | Signatures on the AppImage and the other downloads |
| Windows 11 | No signature. The downloads have checksums in `SHA256SUMS`. | [SignPath Foundation](https://signpath.org), which signs open-source programs free of charge, once LinXTerm has been in use for a while. LinXTerm in the Microsoft Store, where Microsoft signs it, from version 1.0 |
| Mac | No signature that Apple knows, so macOS asks you to allow each new version once. | A signature with an Apple Developer ID, and Apple's own check of each version |

## Building from source

You need [rustup](https://rustup.rs), which fetches the Rust version named in `rust-toolchain.toml`, and a Qt 6
development kit.

**Windows 11:** the Visual Studio 2022 C++ build tools, Python, and Qt 6.12 for MSVC 2022 (64-bit). The first two
lines fetch Qt.

```powershell
pip install py7zr
python scripts/fetch-qt.py --platform windows --qt 6.12.1 --webengine 6.140.1 --to C:/Qt
./scripts/build-windows.ps1 -QtRoot 'C:/Qt/6.12.1/msvc2022_64'
./scripts/run-windows.ps1 -QtRoot 'C:/Qt/6.12.1/msvc2022_64'
```

**Ubuntu 24.04 or 26.04:**

```sh
sudo apt install qt6-base-dev qt6-declarative-dev build-essential cmake ninja-build pkg-config libssl-dev \
  libdbus-1-dev freerdp3-dev
scripts/build-linux.sh
```

**A Mac with Apple silicon:** Apple's command line tools and Qt 6.11 with Qt WebEngine. The first lines of
`scripts/build-freerdp-macos.sh`, which builds what remote desktops need, and `scripts/package-macos.sh`, which makes the
app, say how each is used.

`scripts/install-linux-runtime.sh` installs the QML modules the program needs to run. While developing, set
`LINXTERM_DATA_DIR` to an empty folder of its own, so that your real sessions stay out of it.

[How LinXTerm is put together](docs/architecture.md) is a map of the code.

## Contributing

Bug reports and ideas are welcome as issues. **Help → Record a trace to report a problem…** saves what LinXTerm did
while you made a problem happen, without names, addresses or anything from your terminals. Read it, then attach it to
the report.

## Supporting LinXTerm

LinXTerm is free. If you like it and would like to help it keep going, you can
[buy me a coffee on Ko-fi](https://ko-fi.com/xantoramnobius), once or every month. Thank you!

## Licence

[MIT](LICENSE). Copyright © 2026 Xantor Amnobius. Third-party components keep their own licences, which are listed in
each package.

LinXTerm is an independent project. It is not affiliated with or endorsed by any company or organisation. Product
names belong to their owners.
