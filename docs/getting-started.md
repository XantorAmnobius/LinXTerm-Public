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

**Ubuntu and Kubuntu 24.04 and 26.04.** Add LinXTerm's update source and install it:

```sh
sudo wget -O /etc/apt/sources.list.d/linxterm.sources https://github.com/XantorAmnobius/LinXTerm-Public/releases/download/ubuntu/linxterm.sources
sudo apt update
sudo apt install linxterm
```

New versions then come with Ubuntu's own updates: see [Updates on Ubuntu](#updates-on-ubuntu). Without the source, download
a package from the Releases page:

```sh
sudo apt install ./LinXTerm-0.9.2-Ubuntu-x64.deb
```

- The `.deb` with **CurrentQt** in its name is for 24.04. It carries a newer Qt, which the built-in browser needs for ad
  blocking and extensions. On 26.04, use the AppImage for those.
- The AppImage runs without installing: make it executable and start it.
- The archive holds the program and `Install-LinXTerm.sh`, which installs it for you alone.

**A Mac with Apple silicon.** See [The Mac preview](#the-mac-preview).

The programs themselves are not signed yet. Check a download from the Releases page against `SHA256SUMS` there.

### The Mac preview

For Macs with Apple silicon (M1 or newer) and macOS 13 or newer. It is new, and has been tried on
one Mac so far, with macOS 27.

1. Open the disk image and drag LinXTerm to **Applications**.
2. Start LinXTerm. macOS says that it could not check it, because LinXTerm is not signed with Apple yet. Close that message.
3. Open **System Settings → Privacy & Security**, find LinXTerm near the bottom, and choose **Open Anyway**. macOS asks this
   once for each version.

What is different on a Mac:

- Control goes to the terminal or the remote desktop. Command+C and Command+V copy and paste. Some texts in LinXTerm still
  name the Ctrl shortcuts of Windows and Linux.
- Web pages open in LinXTerm's own browser, which is in the app. Your installed Chrome or Firefox cannot be shown in a tab.
- X11 programs need [XQuartz](https://www.xquartz.org).
- Remote desktops cannot carry serial ports, or files on the clipboard.
- After an update, macOS can ask again whether LinXTerm may use the passwords it saved in the Keychain.
- To update, download the new disk image and replace the app.

### Updates on Ubuntu

Two commands add LinXTerm's update source. If you installed a LinXTerm `.deb` before, the next update replaces it:

```sh
sudo wget -O /etc/apt/sources.list.d/linxterm.sources https://github.com/XantorAmnobius/LinXTerm-Public/releases/download/ubuntu/linxterm.sources
sudo apt update
```

Upgrading Ubuntu itself switches off every source but its own. The same commands switch LinXTerm's on again.

The file `linxterm.sources` tells Ubuntu where LinXTerm's packages are and which key signs them. Ubuntu refuses a package that
is not signed with that key, and uses the key for nothing else. Its fingerprint is:

```text
EE44 AC10 613F 8E1B 2535  4BB0 4CFA 11A7 8E31 4A37
```

To see the one in your file:

```sh
sed -n 's/^\(Signed-By:\)\? \.\?//p' /etc/apt/sources.list.d/linxterm.sources | gpg --show-keys --with-fingerprint
```

- On 24.04, `sudo apt install linxterm-current-qt` gives you the package with the newer Qt instead.
- To stop, delete `/etc/apt/sources.list.d/linxterm.sources`. LinXTerm stays installed.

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
