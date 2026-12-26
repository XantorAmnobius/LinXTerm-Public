#![recursion_limit = "256"]
use linxterm_core::{features, launch_plan, HostPlatform, SessionStore};
use std::path::Path;
mod mcp;

fn option(args: &[String], flag: &str) -> Option<std::path::PathBuf> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
}

/// `install [--package DIR] [--root DIR] [--version NAME] [--menu] [--desktop] [--register NAME]`:
/// what the setup program's window does, for scripts and terminals. Prints JSON.
fn install_command(args: &[String]) -> Result<(), String> {
    use linxterm_core::install;
    let flags = ["--menu", "--desktop"];
    let values = ["--package", "--root", "--version", "--register"];
    let mut i = 0;
    while i < args.len() {
        if flags.contains(&args[i].as_str()) {
            i += 1;
        } else if values.contains(&args[i].as_str()) && i + 1 < args.len() {
            i += 2;
        } else {
            return Err(
                "install accepts --package, --root, --version, --menu, --desktop and --register."
                    .into(),
            );
        }
    }
    let package = match option(args, "--package") {
        Some(package) => package,
        None => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .ok_or("The package is not known.")?
            .to_path_buf(),
    };
    let version = match args
        .iter()
        .position(|a| a == "--version")
        .and_then(|i| args.get(i + 1))
    {
        Some(version) => version.clone(),
        None => install::package_version(&package)?,
    };
    let root = match option(args, "--root") {
        Some(root) => root,
        None => install::default_root()?,
    };
    let done = install::install_runtime(&package, &root, &version)?;
    let options = install::Options {
        menu: args.iter().any(|a| a == "--menu"),
        desktop: args.iter().any(|a| a == "--desktop"),
        registry: args
            .iter()
            .position(|a| a == "--register")
            .and_then(|i| args.get(i + 1))
            .cloned(),
        machine: false,
    };
    let record = install::integrate(&done.root, &version, &options)?;
    println!("{}", serde_json::json!({"installed":done,"record":record}));
    Ok(())
}

/// `make-setup --package DIR --program SETUP --output FILE`: a setup program carrying the package.
fn make_setup(args: &[String]) -> Result<(), String> {
    use linxterm_core::install;
    let package = option(args, "--package").ok_or("Name the package with --package.")?;
    let program = option(args, "--program").ok_or("Name the setup program with --program.")?;
    let output = option(args, "--output").ok_or("Name the result with --output.")?;
    install::package_version(&package)?;
    let packed = install::pack(&package)?;
    let plain = std::fs::read(&program)
        .map_err(|e| format!("{} could not be read: {e}.", program.display()))?;
    if install::attached(&plain).is_some() {
        return Err("That setup program already carries a package.".into());
    }
    std::fs::write(&output, install::attach(&plain, &packed))
        .map_err(|e| format!("{} could not be written: {e}.", output.display()))?;
    println!(
        "{}",
        serde_json::json!({"output":output,"bytes":plain.len() + packed.len() + 16})
    );
    Ok(())
}

/// `agent-setup list`, `install ID`, `remove ID`, `add` or `forget ID`, for installers and for people
/// who prefer a terminal. Prints JSON.
fn agent_setup(args: &[String]) -> Result<(), String> {
    use linxterm_core::agent_setup as setup;
    let flag = |name: &str| args.iter().any(|a| a == name);
    let known = ["--allow-gui-input", "--allow-local", "--check"];
    let described = ["--name", "--file", "--format", "--key"];
    let mut words: Vec<&String> = Vec::new();
    let mut values = std::collections::BTreeMap::new();
    let mut rest = args.iter();
    while let Some(word) = rest.next() {
        if known.contains(&word.as_str()) {
            continue;
        }
        if described.contains(&word.as_str()) && args[0] == "add" {
            let value = rest.next().ok_or(format!("Give a value after {word}."))?;
            values.insert(word.as_str(), value.clone());
        } else if word.starts_with("--") {
            return Err("agent-setup accepts --allow-gui-input, --allow-local and --check, and add also --name, --file, --format and --key.".into());
        } else {
            words.push(word);
        }
    }
    let homes = setup::Homes::from_env()?;
    let current = std::env::current_exe().map_err(|_| "Cannot locate the installed adapter.")?;
    let command = setup::adapter_command(&current)?;
    let path = linxterm_core::default_store_path()?;
    let directory = path.parent().ok_or("Cannot locate application data.")?;
    let endpoint = directory.join("agent.endpoint");
    let entry = setup::Entry::new(
        &command,
        &endpoint,
        flag("--allow-gui-input"),
        flag("--allow-local"),
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let value = match (words.first().map(|a| a.as_str()), words.get(1)) {
        (Some("list"), None) => {
            let all = setup::statuses(&homes, directory, &entry);
            let error = setup::custom_apps(directory).err();
            serde_json::json!({"adapter":command,"apps":all,"custom_error":error})
        }
        (Some("install"), Some(id)) => {
            if let Some(problem) = linxterm_core::mac_app::passing_place(&command) {
                return Err(problem.into());
            }
            let done = setup::install(&setup::find(&homes, directory, id)?, &entry, now)?;
            let check = if flag("--check") {
                Some(setup::try_entry(&entry).map_err(|e| format!("{} {e}", done.message))?)
            } else {
                None
            };
            serde_json::json!({"done":done,"tools":check})
        }
        (Some("remove"), Some(id)) => {
            serde_json::json!({"done":setup::remove(&setup::find(&homes, directory, id)?, now)?})
        }
        (Some("add"), None) => {
            let mut value = |name: &str| values.remove(name).unwrap_or_default();
            let app = setup::CustomApp {
                id: String::new(),
                name: value("--name"),
                path: value("--file"),
                key: value("--key"),
                format: match value("--format") {
                    format if format.is_empty() => "json".into(),
                    format => format,
                },
            };
            serde_json::json!({"app":setup::add_custom(directory, app)?})
        }
        (Some("forget"), Some(id)) => {
            setup::forget_custom(directory, id)?;
            serde_json::json!({"forgotten":id})
        }
        _ => {
            return Err("Use agent-setup list, install APP, remove APP, add --name NAME --file FILE [--format FORMAT] [--key KEY], or forget APP.".into())
        }
    };
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
    Ok(())
}

fn main() {
    // Linux: Oracle's downloaded library is found only through the search path set at the start.
    linxterm_core::database::oracle_client::start_with_library_path();
    linxterm_core::prepare_data_folder();
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn load_existing(path: &str) -> Result<SessionStore, String> {
    let text =
        std::fs::read_to_string(Path::new(path)).map_err(|e| format!("Cannot read {path}: {e}"))?;
    SessionStore::from_json(&text)
}
/// `proxy-connect KIND PROXY_HOST PROXY_PORT USER HOST PORT`: OpenSSH's ProxyCommand. Joins standard
/// input and output to the host, through the proxy. USER is `-` for none.
fn proxy_connect(args: &[String]) -> Result<(), String> {
    use linxterm_core::proxy::{connect, Proxy, ProxyKind};
    use std::io::{Read, Write};
    let [kind, host, port, user, target, target_port] = args else {
        return Err("proxy-connect needs a kind, proxy host and port, user, host and port.".into());
    };
    let proxy = Proxy {
        kind: ProxyKind::parse(kind).ok_or("Unknown proxy kind.")?,
        host: host.clone(),
        port: port.parse().map_err(|_| "Invalid proxy port.")?,
        username: if user == "-" {
            String::new()
        } else {
            user.clone()
        },
    };
    proxy.validate()?;
    let target_port: u16 = target_port.parse().map_err(|_| "Invalid port.")?;
    let password = if proxy.needs_password() {
        Some(linxterm_core::credentials::ask_broker(&proxy.prompt())?)
    } else {
        None
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let stream = runtime.block_on(connect(
        &proxy,
        target,
        target_port,
        password.as_ref().map(|p| p.as_str()),
    ))?;
    drop(password);
    let stream = stream.into_std().map_err(|e| e.to_string())?;
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    let mut upstream = stream.try_clone().map_err(|e| e.to_string())?;
    let sending = std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut bytes = [0u8; 32768];
        while let Ok(count) = input.read(&mut bytes) {
            if count == 0 || upstream.write_all(&bytes[..count]).is_err() {
                break;
            }
        }
        let _ = upstream.shutdown(std::net::Shutdown::Write);
    });
    let mut downstream = stream;
    let mut output = std::io::stdout().lock();
    let mut bytes = [0u8; 32768];
    loop {
        match downstream.read(&mut bytes) {
            Ok(count) if count > 0 => {
                if output
                    .write_all(&bytes[..count])
                    .and_then(|_| output.flush())
                    .is_err()
                {
                    break;
                }
            }
            _ => break,
        }
    }
    drop(sending);
    Ok(())
}

fn run() -> Result<(), String> {
    // OpenSSH passes its sign-in settings on to this program too.
    let early: Vec<String> = std::env::args().skip(1).collect();
    if early.first().map(String::as_str) == Some("proxy-connect") {
        return proxy_connect(&early[1..]);
    }
    if std::env::var("LINXTERM_ASKPASS_MODE").as_deref() == Ok("1") {
        return linxterm_core::credentials::askpass();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => {
            linxterm_core::mac_app::prepare();
            // Crashes go into a trace that records.
            linxterm_core::trace::install_panic_hook();
            linxterm_core::trace::install_crash_handler();
            let outcome = mcp::run(&args[1..]);
            linxterm_core::trace::end_process();
            outcome?
        }
        Some("mcp-config")=>{
            let exe=std::env::current_exe().map_err(|_|"Cannot locate the installed adapter.")?;let parent=exe.parent().ok_or("Cannot locate the adapter directory.")?;
            let root=parent.parent().filter(|p|p.file_name().is_some_and(|n|n=="versions")).and_then(|p|p.parent()).unwrap_or(parent);
            let command=root.join(if cfg!(windows){"LinXTerm-MCP.exe"}else{"LinXTerm-MCP"});
            let path=linxterm_core::default_store_path()?;let endpoint=path.parent().ok_or("Cannot locate application data.")?.join("agent.endpoint");
            println!("[mcp_servers.linxterm]\ncommand = {}\nargs = {}",serde_json::to_string(&command).unwrap(),serde_json::json!(["mcp","--attach-gui",endpoint,"--allow-gui-input"]));
        }
        Some("theme-check") => {
            // A theme folder or zip read as LinXTerm would import it, for people making themes.
            let [path] = &args[1..] else {
                return Err("theme-check needs one theme folder or zip.".into());
            };
            let (theme, files) = linxterm_core::theme::check(Path::new(path))?;
            println!(
                "OK: \"{}\" by {}, based on the {} look; LinXTerm would keep {files} file{}.",
                theme.name,
                if theme.author.is_empty() { "an unnamed author" } else { theme.author.as_str() },
                if theme.based_on == linxterm_core::theme::Base::Light { "light" } else { "dark" },
                if files == 1 { "" } else { "s" }
            );
        }
        Some("agent-setup") => agent_setup(&args[1..])?,
        Some("install") => install_command(&args[1..])?,
        Some("make-setup") => make_setup(&args[1..])?,
        Some("agent-config")=>{
            if args[1..].iter().any(|a|!matches!(a.as_str(),"--enable"|"--disable"|"--allow-input"|"--read-only"|"--reset-identity")){return Err("agent-config accepts --enable/--disable, --allow-input/--read-only and --reset-identity.".into())}
            let path=linxterm_core::default_store_path()?;let directory=path.parent().ok_or("Application directory unavailable.")?;std::fs::create_dir_all(directory).map_err(|_|"Cannot create the application directory.")?;
            let reset=args.iter().any(|a|a=="--reset-identity");
            let p=match linxterm_core::agent_bridge::Profile::load(directory){Ok(p)=>p,Err(_) if reset=>linxterm_core::agent_bridge::Profile::update(directory,false,false,true)?,Err(e)=>return Err(e)};
            let enabled=if args.iter().any(|a|a=="--disable"){false}else{p.enabled || args.iter().any(|a|a=="--enable")};
            let input=if args.iter().any(|a|a=="--read-only"){false}else{p.input || args.iter().any(|a|a=="--allow-input")};
            let p=linxterm_core::agent_bridge::Profile::update(directory,enabled,input,args.iter().any(|a|a=="--reset-identity"))?;
            println!("{}",serde_json::json!({"endpoint":directory.join("agent.endpoint"),"global_enabled":p.enabled,"global_input":p.input,"profile_id":p.id}));
        }
        Some("features") => println!("{}", serde_json::to_string_pretty(&features()).unwrap()),
        Some("validate") if args.len() == 2 => {
            let store = load_existing(&args[1])?;
            println!("Valid session store: {} sessions", store.sessions.len());
        }
        Some("plan") if args.len() == 4 => {
            let store = load_existing(&args[1])?;
            let session = store.sessions.iter().find(|s| s.id == args[2]).ok_or("Session not found")?;
            let host = match args[3].as_str() { "windows" => HostPlatform::Windows, "linux" => HostPlatform::Linux, _ => return Err("Platform must be windows or linux".into()) };
            println!("{}", serde_json::to_string_pretty(&launch_plan(session, host)?).unwrap());
        }
        _ => println!("LinXTerm\n  features\n  validate <sessions.json>\n  plan <sessions.json> <session-id> <windows|linux>\n  mcp [--store ABSOLUTE_FILE] [--allow-session ID]... [--allow-local] [--allow-files ID]... [--allow-vnc ID]... [--allow-tunnels] [--transfer-root ABS_DIR]... [--sftp-known-hosts ABS_FILE] [--attach-gui ABS_ENDPOINT] [--allow-gui-input]\n\nPlanning never starts a client or makes a connection. MCP starts read-only; terminal access requires explicit startup grants."),
    }
    Ok(())
}
