# Release notes

## 0.9.2

### Fixed

- **Linux: LinXTerm knows the SSH servers you already trust.** Ubuntu, Kubuntu and Debian store the names in `known_hosts`
  hashed, and 0.9.0 and 0.9.1 did not recognise those. The file browser, tunnels, databases reached through SSH and reports
  asked about a server's fingerprint at every connection. They also asked about a server whose key had changed, where they
  should have refused it. If you use LinXTerm on Linux, please update. Windows was not affected.
- **Windows: a remote desktop's password is remembered with every kind of server.** Some servers, KDE's among them, never say
  that the sign-in is complete. Their tab stood at "signing in", asked for the password every time, and could not use every
  screen, resize with the window or connect again.
- A remote desktop with one screen of its own size, as KDE's has, stays in its tab. In a session set to open on every screen
  it covered one screen and left an empty tab on the other.
- Windows: such a desktop fits its tab from the start, in its own shape. It was cut off until you went to fullscreen and back.
- A remote desktop that you signed out of, or that another connection took over, is not connected again by itself.
- After **Disconnect**, a remote desktop's tab has one bar, with **Reconnect…** in it.
- The VPN window shows that a password is kept, and a new one you type there replaces it.
- AI agents: a page in the installed Chrome no longer jumps to another size when an agent takes a picture of it. Clicks and keys
  sent quickly keep their order, and a Chrome tab opened while an agent has control can be used.

### New

- **The text editor compares.** **Preview changes** shows what you changed before you save it, and single changes can be put
  back. **Compare…** puts your text beside the file as it is on the server now, another remote file, a file on this computer
  or another open one. The file panel's menu compares two files you chose.
- **Remember this server.** The question about an SSH server's fingerprint has this choice beside **Accept once**.
- A session connects the VPN it goes through by itself when you open it, if that VPN's password is kept. You only answer what
  the VPN asks, such as a one-time code.
- Comparing two text files under **Tools** has no limit of 8,000 lines any more.

## 0.9.1

### Fixed

- **A web page could be opened without its proxy or VPN.** It happened to a session set to open in Chrome, with a proxy or
  a VPN of its own, on a computer where Chrome is not installed but LinXTerm's own browser is. The page was then shown in
  LinXTerm's browser, straight from the site. LinXTerm now refuses to open it and says what is missing. If you use web
  sessions with a proxy or a VPN, please update.
- A web session set to Firefox, with a proxy, opens at once. It asked for LinXTerm to be started again first.
- A web session to a page on this computer, with a proxy of its own, opens. It asked for LinXTerm to be started again every
  time. Such pages never go through a proxy.
- Reports that are polled while LinXTerm is closed start right away, even where the system does not let LinXTerm start
  when you sign in. The reports window says so.

### New

- **Updates with Ubuntu's own.** Add LinXTerm's signed update source once, and each new version comes with your other
  updates. See [Updates on Ubuntu](docs/getting-started.md#updates-on-ubuntu).

## 0.9.0

The first public release of LinXTerm, for Windows 11 and for Ubuntu and Kubuntu 24.04 and 26.04.

It is a pre-release: it is used every day, but some parts have not yet met every kind of real server. Please read the
known issues below, and tell us what you find.

### What it can do

**Sessions**

- Save sessions in folders, with icons, tab colours and desktop shortcuts, and find them by typing.
- Import from OpenSSH, PuTTY, MobaXterm, WinSCP and FileZilla.
- Read a team's sessions from a shared file or folder.
- Keep separate workspaces, such as Work and Home, each with its own sessions, tabs, settings and sign-in.

**Terminals**

- SSH with jump hosts, proxies, tunnels, agent forwarding and X11 forwarding, and automatic reconnecting.
- Telnet, Rlogin, Rsh and serial ports, without another program. Mosh, WSL and local shells.
- One, two or four panes, tabs that move into windows of their own, tab groups, and layouts you can save.
- Macros you record and edit, and typing into many terminals at once.
- Words and patterns highlighted as they appear, and marks on tabs with new output.
- A terminal shared live with someone else's LinXTerm, by invitation.

**Remote desktops**

- RDP in tabs: clipboard, resizing with the window, every screen, sound, microphone, printers, drives and smart cards.
- RDP through proxies, SSH gateways, Remote Desktop Gateways and VPNs, and the remote computer's files in a panel.
- VNC with keyboard, mouse, clipboard and VeNCrypt encryption, and a choice of pointer.

**Files**

- SFTP, SCP, FTP and FTPS, Amazon S3 and this computer, beside a terminal or in a tab with two panes.
- An icon for each kind of file, so that you find what you look for in a long list.
- A transfer queue, dragging between panes and the desktop, and copying straight from one server to another.
- Folders compared, synchronised and mirrored, with every deletion shown before it happens.
- A text editor that colours 38 languages and those you add. It can complete and change text with an AI service you
  set up, and asks before anything leaves your computer.

**Monitoring**

- A server's processor, memory, network, disks, temperature, processes and users, and where its disk space goes.
- Reports that check chosen systems by hand or on a schedule, with alerts and a history.

**Networks**

- Local, remote and SOCKS tunnels, which can start with their session.
- GlobalProtect, Cisco AnyConnect, FortiGate and WireGuard connections that only LinXTerm uses. This computer's own
  routes do not change.
- Ping, trace route, name lookup, checking named ports, listening ports, Wake on LAN, a TLS certificate checker and
  more.
- HTTP, FTP, TFTP, SSH and Telnet servers on your own computer, which you start and stop.

**Databases**

- PostgreSQL, MariaDB and MySQL, SQL Server, Oracle and SQLite: browse, query, export, and edit rows, tables and other
  objects.
- Sessions can be read-only, or marked Production so that every change asks first.

**Web pages**

- A built-in browser with favourites, history, downloads straight to a server, and Chrome extensions such as ad
  blockers.
- Or your installed Chrome or Firefox, inside the tab.

**AI agents**

- An MCP server gives AI agents terminals, files, desktops, web pages, databases and reports, only as far as you
  allow.
- Your approval list says what is allowed, refused, or held until you answer. A risk meter scores each line an agent
  types.

**Safety**

- Nothing connects until you ask.
- Passwords are saved only if you choose, in the system's credential store. A master password guards showing them and
  moving them to another computer, in an encrypted file.
- LinXTerm can be locked with a password and an authenticator app.
- What a session did can be recorded in files that show whether they were changed afterwards.

**Your own look**

- Dark and light, nine built-in themes, a theme builder with a live preview, and themes from a folder or zip.
- Works with the NVDA and Orca screen readers.
- Fun mode, for when nobody is looking. It is off until you turn it on.

### Known issues

- **The programs are not signed yet.** Windows SmartScreen says that the publisher is unknown. Check the download
  against `SHA256SUMS`, then choose **More info** and **Run anyway**.
- **Not tried with real systems yet:** a Remote Desktop Gateway, an RDP start program, serial ports and drives on a
  real RDP server, sound and the microphone in Linux RDP, Amazon S3 with a real account, a real KDE wallet, a real
  smart card reader, and the login of a real X display manager.
- **VPN connections:** Cisco AnyConnect, FortiGate, WireGuard, and GlobalProtect's sign-in on a company's web page
  have only been tried with test servers.
- **Imports:** check imported sessions before you rely on them. MobaXterm's SSH and RDP sessions were checked with a
  real file; its other kinds, and PuTTY, WinSCP and FileZilla, only with files made for testing.
- **File names on a server that are not valid UTF-8** show a replacement character and cannot be downloaded.
- **Checking ports:** you name up to 32 ports at a time. This release has no port scanner, for security reasons.
- **The built-in browser:**
  - Some Chrome extensions do not run fully: their pop-up or settings page may stay empty.
  - Empty boxes can remain where ads were blocked.
  - Google refuses to sign in inside it. Use your installed Chrome or Firefox in the tab instead.
  - The `.deb` that uses Ubuntu's own Qt has no ad blocking. Use the AppImage, or on 24.04 the `.deb` with
    **CurrentQt** in its name.
- **Linux with Wayland:** the small window that asks about an agent's request takes the keyboard when it appears. Its
  buttons wait a second, so that typing does not answer it, but what you type at that moment is lost.
- **Screen readers:** full-screen programs in a terminal, such as editors, are not read as they change. Ubuntu 24.04's
  own Qt has no spoken announcements; use the **CurrentQt** `.deb` or the AppImage.
- **Startup macros** start at the first output after sign-in. For Telnet and serial sessions, begin the macro with a
  Wait.
- **X11 on Windows:** programs open in windows of their own, not inside a tab, and an X server has to be installed.
- **Updating:** this release cannot look for a newer one by itself yet, so please look at the Releases page. On Windows, the
  versions installed before are kept, so that you can go back; LinXTerm does not remove them by itself.
- **Mac:** the download is a first preview. What is different there is in
  [Getting started](docs/getting-started.md#the-mac-preview).
- **Not there yet:** translations.
