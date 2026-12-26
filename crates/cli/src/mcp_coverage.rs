//! What agents can reach of each LinXTerm feature, and through which tools: the table
//! `get_capabilities` returns and docs/agent-tools.md shows. The three are kept in step with
//! the tools this adapter offers.
use serde_json::{json, Value};

pub(super) struct Feature {
    area: &'static str,
    feature: &'static str,
    /// `control`: agents read and act; `read`: agents read; `window`: only a person in the
    /// window; `planned`: not built yet.
    access: &'static str,
    tools: &'static [&'static str],
    note: &'static str,
}

pub(super) const FEATURES: &[Feature] = &[
    Feature {
        area: "Terminals",
        feature: "Terminals the agent opens: a local shell, WSL, saved SSH, Telnet, Rlogin, Rsh, serial and Mosh sessions",
        access: "control",
        tools: &["open_terminal", "list_terminals", "read_terminal", "send_text", "send_key", "resize_terminal", "close_terminal"],
        note: "Only the sessions granted when the adapter starts; the agent owns these terminals, not the window.",
    },
    Feature {
        area: "Terminals",
        feature: "Terminal tabs in the window",
        access: "control",
        tools: &["list_gui_sessions", "read_gui_terminal", "send_gui_text", "send_gui_key", "control_gui_workspace"],
        note: "Each tab is granted in the window; the window keeps sizing and sign-in. As many as 256 tabs can be open; control_gui_workspace gives one a title (name_tab).",
    },
    Feature {
        area: "Terminals",
        feature: "Connection status, sign-in and automatic retries",
        access: "control",
        tools: &["read_gui_connection_events", "watch_gui_events", "control_gui_retry"],
        note: "Events can be pushed as notifications, with VPN phases, browser downloads, reports' runs and alerts, and changes to the window's arrangement beside the connections; sign-in itself stays in the window.",
    },
    Feature {
        area: "Terminals",
        feature: "Saved macros",
        access: "control",
        tools: &["read_gui_tools", "control_gui_workspace", "edit_gui_saved"],
        note: "Listed by name and size; run on a tab, stopped, added, changed or deleted once a person agrees. Recording stays in the window.",
    },
    Feature {
        area: "Terminals",
        feature: "Windows, split panes, tab groups and MultiExec",
        access: "control",
        tools: &["read_gui_workspace", "control_gui_workspace", "send_gui_text_to_tabs"],
        note: "Read as arranged now; panes chosen, a tab brought to the front, moved to another window, and tabs grouped or ungrouped once a person agrees. send_gui_text_to_tabs types into several tabs at once, each checked as send_gui_text checks it; MultiExec itself, which repeats what a person types, is switched on in the window.",
    },
    Feature {
        area: "Terminals",
        feature: "Word and pattern highlighting",
        access: "control",
        tools: &["read_gui_tools", "edit_gui_saved"],
        note: "The sets and rules are read, and a set is added, changed or deleted once a person agrees. Display only: what agents read from a terminal is unchanged.",
    },
    Feature {
        area: "Sessions",
        feature: "Saved sessions and how each starts",
        access: "control",
        tools: &["list_sessions", "plan_session", "edit_gui_saved"],
        note: "Added, changed or deleted once a person agrees, never with a password. Importing and exporting stay in the window.",
    },
    Feature {
        area: "Sessions",
        feature: "Opening, closing and reconnecting tabs; named layouts",
        access: "control",
        tools: &["control_gui_workspace", "read_gui_layouts"],
        note: "A person agrees to each change in the window, or Approve All covers it.",
    },
    Feature {
        area: "Remote desktops",
        feature: "RDP tabs: screenshots, mouse, keyboard, size and waiting",
        access: "control",
        tools: &["list_gui_desktops", "capture_gui_desktop", "control_gui_desktop", "resize_gui_desktop", "wait_gui_desktop"],
        note: "Only the connected visible desktop the window owns. Pictures show the agent's pointer, and a part can be enlarged.",
    },
    Feature {
        area: "Remote desktops",
        feature: "A Windows remote desktop's controls by name",
        access: "control",
        tools: &["read_gui_desktop_controls", "control_gui_desktop_control"],
        note: "Needs the LinXTerm file helper running in the remote desktop.",
    },
    Feature {
        area: "Remote desktops",
        feature: "VNC connections the agent opens",
        access: "control",
        tools: &["open_vnc", "vnc_status", "capture_vnc", "control_vnc", "respond_vnc", "close_vnc"],
        note: "Only the sessions granted when the adapter starts.",
    },
    Feature {
        area: "Remote desktops",
        feature: "VNC tabs in the window",
        access: "control",
        tools: &["capture_gui_vnc", "control_gui_vnc"],
        note: "View-only sessions refuse input.",
    },
    Feature {
        area: "Browser",
        feature: "Browser tabs: pages, reading, controls by name, screenshots, clicks, typing and downloads",
        access: "control",
        tools: &["list_gui_browsers", "control_gui_browser"],
        note: "LinXTerm's own browser or the installed Chrome, which an agent's first use starts again with control; a tab showing the installed Firefox is for people only. Web sign-in and robot checks stay with a person; password fields refuse typing. list_gui_browsers also says how the built-in browser's proxies stand; the proxies themselves are set in saved sessions and Settings.",
    },
    Feature {
        area: "Browser",
        feature: "Browser extensions",
        access: "read",
        tools: &["list_gui_browsers"],
        note: "Each browser tab lists the extensions working in it. Adding them from the Chrome Web Store or a folder, .crx or .zip, switching and removing them stay in the window: they run code in the pages.",
    },
    Feature {
        area: "Files",
        feature: "File connections the agent opens (SFTP)",
        access: "control",
        tools: &["open_sftp", "list_sftp_connections", "sftp_operation", "sftp_status", "read_sftp_text", "read_sftp_disk_usage", "respond_sftp", "resolve_sftp_conflict", "cancel_sftp", "close_sftp"],
        note: "Only the sessions granted when the adapter starts, inside the transfer folders granted.",
    },
    Feature {
        area: "Files",
        feature: "The window's file panels: SFTP, FTP, S3, File and RDP",
        access: "control",
        tools: &["list_gui_files", "gui_file_operation", "gui_file_status", "read_gui_file_text", "resolve_gui_file_conflict", "cancel_gui_file", "gui_file_bookmarks"],
        note: "Changes, bookmarks among them, need input access; RDP files go through the file helper, OpenSSH or file shares.",
    },
    Feature {
        area: "Files",
        feature: "The two-pane file manager: comparing and synchronising folders",
        access: "control",
        tools: &["gui_file_compare", "gui_file_operation"],
        note: "Two connected panels' folders are compared as the file manager compares them; the agent then copies and removes what it chooses with gui_file_operation, each change needing input access. The file manager's own Synchronise and Mirror buttons are a person's.",
    },
    Feature {
        area: "Files",
        feature: "The text editor: kinds of file, indenting and colours",
        access: "control",
        tools: &["read_gui_file_text", "gui_file_operation", "read_gui_tools", "edit_gui_saved"],
        note: "Text is read and written with the file tools, and read_gui_file_text says which language a file is. The languages the editor knows are read, and the person's own file of them changed once a person agrees. The editor's windows are a person's.",
    },
    Feature {
        area: "Files",
        feature: "AI help in the text editor: completions and changes asked for in words",
        access: "window",
        tools: &[],
        note: "A person chooses the model and its key in the editor, and asks; an agent does not need it, as it writes files itself. Agents cannot read or change the choice.",
    },
    Feature {
        area: "Network",
        feature: "Tunnels on the agent's own connections",
        access: "control",
        tools: &["add_sftp_forward", "remove_sftp_forward"],
        note: "Loopback listeners only, with --allow-tunnels; they end with the connection.",
    },
    Feature {
        area: "Network",
        feature: "Saved tunnels in the tunnel manager",
        access: "control",
        tools: &["read_gui_tools", "control_gui_workspace"],
        note: "Listed with their state, started or stopped once a person agrees; the request says when other computers can use one.",
    },
    Feature {
        area: "Network",
        feature: "Local servers (HTTP, FTP, TFTP, SSH, Telnet) and the X server",
        access: "control",
        tools: &["read_gui_tools", "control_gui_workspace"],
        note: "Read; the HTTP, TFTP and FTP servers started read-only on a folder and port, and any server or the X server stopped or started, once a person agrees, the request saying whether other computers can reach a server. The SSH and Telnet servers sign people in with an account and password a person sets, so a person starts them.",
    },
    Feature {
        area: "Network",
        feature: "Ping, trace route, Wake on LAN and listening ports",
        access: "control",
        tools: &["run_gui_network_tool", "read_gui_tools"],
        note: "Ping and trace route run in a tab of their own, and a Wake on LAN packet is sent, once a person agrees. Listening ports are read.",
    },
    Feature {
        area: "Network",
        feature: "VPN connections (GlobalProtect)",
        access: "control",
        tools: &["list_gui_vpns", "control_gui_vpn", "edit_gui_saved"],
        note: "Read, connected, disconnected and forwarded once a person agrees; the password and one-time codes are typed by a person in the window. Saved sessions name the VPN they go through.",
    },
    Feature {
        area: "Monitoring",
        feature: "Monitoring a system",
        access: "control",
        tools: &["set_remote_monitoring", "read_gui_monitoring"],
        note: "On the agent's own file connections, or a snapshot from a granted SSH tab.",
    },
    Feature {
        area: "Monitoring",
        feature: "Polling reports, their history and alerts",
        access: "control",
        tools: &["read_gui_reports", "control_gui_workspace", "edit_gui_saved"],
        note: "Read, past runs one at a time or two to six side by side (`history_files`), and run, stopped, added, changed or deleted once a person agrees. Schedules, and where alerts are sent, are set in the window, behind the master password.",
    },
    Feature {
        area: "Safety",
        feature: "Approval rules and requests waiting for a person",
        access: "control",
        tools: &["check_approval"],
        note: "An agent follows its own requests; it cannot answer them, and the rules are edited only in the window.",
    },
    Feature {
        area: "Safety",
        feature: "The risk meter: each line's score and the tab's meter",
        access: "read",
        tools: &["send_gui_text", "send_gui_key", "send_text", "send_key"],
        note: "Each reply's risk field gives the line's score, the meter, its level and the reason. A line at the ask level waits for a person; a locked tab refuses input until a person resets it in the window. No tool resets the meter or changes its levels or a session's purpose.",
    },
    Feature {
        area: "Safety",
        feature: "What this adapter may do",
        access: "read",
        tools: &["get_capabilities"],
        note: "Includes this table.",
    },
    Feature {
        area: "Safety",
        feature: "The owner's agent guide",
        access: "read",
        tools: &["read_guide", "accept_guide"],
        note: "The whole guide, and when the owner turns on Force agent to look at the guide, the access code at its end, without which other tools are refused until it is handed back. The guide is written only in the window; its summary is in the instructions and it is also a resource.",
    },
    Feature {
        area: "Settings",
        feature: "Themes, preferences, the master password and the password vault",
        access: "window",
        tools: &[],
        note: "A person's own settings and secrets.",
    },
    Feature {
        area: "Settings",
        feature: "Setting up AI apps, sharing a tab, tab colours and icons, audit records, and importing and exporting",
        access: "window",
        tools: &[],
        note: "What decides who may use LinXTerm, what was recorded, and how a person arranges their own list.",
    },
    Feature {
        area: "Settings",
        feature: "Fun mode",
        access: "window",
        tools: &[],
        note: "Display only; it never touches what agents read.",
    },
    Feature {
        area: "Databases",
        feature: "Database tabs in the window: object tree, queries, results and transactions",
        access: "control",
        tools: &["list_gui_databases", "gui_database_status", "gui_database_tree", "gui_database_query", "read_gui_database_result", "cancel_gui_database", "gui_database_object"],
        note: "Reading with global access; changes need input and follow the approval list's sql rules; a change on a Production session always waits for a person. The window connects and signs in. Objects' definitions and tables' designs are read, planned, saved and undone as the object editor does them (SQL Server, Oracle, PostgreSQL, MariaDB, MySQL and SQLite).",
    },
];

pub(super) fn table() -> Value {
    Value::Array(
        FEATURES
            .iter()
            .map(|f| json!({"area":f.area,"feature":f.feature,"access":f.access,"tools":f.tools,"note":f.note}))
            .collect(),
    )
}
