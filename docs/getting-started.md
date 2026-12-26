# Getting started with LinXTerm

## Install it

**Windows 11.** Run the setup program and follow it. You can install for yourself, which needs no administrator, or
for everyone on the computer. From the zip instead, unpack it and start `LinXTerm.exe` where it is, or install it
for yourself with this in its folder:

```powershell
powershell -ExecutionPolicy Bypass -File .\Install-LinXTerm.ps1
```

Web pages open in your installed Chrome, inside the tab, and a session can choose Firefox or LinXTerm's own browser
instead. That browser is a separate download because of its size: unpack the zip with **Browser** in its name, and in its
folder run:

```powershell
powershell -ExecutionPolicy Bypass -File .\Install-LinXTerm-Browser.ps1
```

If LinXTerm is installed for everyone, run it as administrator with `-InstallationRoot "C:\Program Files\LinXTerm"` added.

**Ubuntu and Kubuntu.** One `.deb` serves 24.04 and 26.04:

```sh
sudo apt install ./LinXTerm-0.9.0-Ubuntu-x64.deb
```

- The `.deb` with **CurrentQt** in its name is for 24.04. It carries a newer Qt, which the built-in browser needs for ad
  blocking and extensions. On 26.04, use the AppImage for those.
- The AppImage runs without installing: make it executable and start it.
- The archive holds the program and `Install-LinXTerm.sh`, which installs it for you alone.

LinXTerm is not signed yet. Check your download against `SHA256SUMS` on the release page.

## Your first session

Type an address such as `user@server` in the box at the top and press Enter. LinXTerm opens an SSH terminal in a tab,
shows the server's key for you to confirm the first time, and asks for the password.

To keep a session, choose **Sessions → New session…**, pick its type (SSH, RDP, VNC, SFTP and others), fill in the
address and save it. Saved sessions are in the left panel: double-click one to connect.

Coming from another program? The **Sessions** menu imports from OpenSSH, PuTTY, MobaXterm, WinSCP and FileZilla.

## Around the window

![A server's files on the left, and an SSH terminal in a tab](images/linxterm-dark.png)

- The **left panel** has your sessions, and the files of the server you are connected to.
- **Right-click** a tab, a session or a file for what you can do with it.
- The **Quick connect** box also finds saved sessions by name as you type.
- **View** splits the window into panes, and saves an arrangement as a layout.
- **Settings → Configuration…** (Ctrl+Shift+P) holds your preferences: the look, the terminal, passwords, security and more.

## Passwords

LinXTerm asks before it saves a password. Saved ones go to Windows Credential Manager or to the Secret Service or KDE Wallet on Linux. To
see them, or to move them to another computer, set a master password first: **Configuration → General → Saved passwords
and master password…**. Session files never hold passwords, so an exported session does not give them away.

You can also lock LinXTerm itself with a password and an authenticator app, under **Configuration → Security**.

## AI agents

Agents have no access until you give it. **Settings → Agent access…** turns it on and sets up the AI apps on your
computer. See [AI agents](mcp.md) for what they can do and what always stays with you.

## Where your data is

| System | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\LinXTerm` |
| Linux | `~/.config/LinXTerm` |

Removing LinXTerm leaves that folder alone. To start LinXTerm with another folder, set `LINXTERM_DATA_DIR` to its full
path.

## When something goes wrong

- **The window does not come up, or a theme made it unreadable:** on Windows, hold Shift while LinXTerm starts; on
  Linux, choose **LinXTerm (default theme)** in the menu. Starting it with `--default-theme` does the same.
- **To report a problem:** choose **Help → Record a trace to report a problem…**, make the problem happen again, then
  stop and save. The trace holds no passwords, terminal text, names or addresses. Read it, then choose **Help → Report
  a problem…**.
- **Known issues** are in the release notes ([CHANGELOG.md](../CHANGELOG.md)).
