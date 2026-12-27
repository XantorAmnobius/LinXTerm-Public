# Security

## Reporting a problem

Please do not open a public issue for a security problem. Report it privately through **Security → Report a
vulnerability** on this repository's GitHub page. Say:

- what you found, and how to reproduce it;
- the LinXTerm version (Help → About LinXTerm), and which system it runs on.

LinXTerm is a small volunteer project. Reports are answered as soon as possible, and fixes go into the next release,
with credit if you would like it.

## Supported versions

Only the latest release is supported. Please check a problem against it before reporting.

## What LinXTerm protects

- **Saved passwords and private keys** never go into session files or exports, and no agent tool reads them. Passwords
  are saved only if you choose, in the operating system's credential store. LinXTerm shows or exports them only after the
  master password you set.
- **Nothing connects** until you ask.
- **Packages for Ubuntu** come signed from LinXTerm's update source. The key's fingerprint is `EE44 AC10 613F 8E1B 2535  4BB0 4CFA 11A7 8E31 4A37`.
- **Servers are checked.** SSH host keys and certificates are shown for you to confirm, and Enter never confirms them.
- **A session that goes through a VPN** connects through it or not at all.
- **AI agents** get only the access they were given, and your approval list and the risk meter judge what they run.
  Agents cannot answer an approval themselves.

Problems in any of these are especially welcome.

## Out of scope

- A program already running on the same computer as the same user. It can read that user's files and drive their
  desktop, and LinXTerm cannot stop that.
- The servers LinXTerm connects to, and their software.
