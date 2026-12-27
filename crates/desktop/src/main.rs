#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod browser_component;
mod model;
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

/// `--workspace=<id>` opens that workspace: its data folder becomes LinXTerm's for this run, and
/// the base folder, where the workspaces are listed, is handed on to what this LinXTerm opens. The
/// folder is held open meanwhile, so that the workspace is opened once.
fn choose_workspace() -> Result<Option<linxterm_core::workspaces::OpenMark>, String> {
    use linxterm_core::workspaces;
    let chosen = std::env::args().find_map(|a| a.strip_prefix("--workspace=").map(String::from));
    let base = match std::env::var_os("LINXTERM_WORKSPACE_BASE") {
        Some(base) => std::path::PathBuf::from(base),
        None => linxterm_core::default_store_path()?
            .parent()
            .ok_or("Cannot locate application data directory")?
            .to_path_buf(),
    };
    let id = chosen.unwrap_or_else(|| {
        std::env::var("LINXTERM_WORKSPACE").unwrap_or_else(|_| workspaces::DEFAULT.into())
    });
    if !workspaces::id_ok(&id) {
        return Err("That is not a workspace's name.".into());
    }
    let registry = workspaces::Registry::load(&base)?;
    if registry.get(&id).is_none() {
        return Err(format!("There is no workspace {id}."));
    }
    let folder = workspaces::folder(&base, &id);
    std::env::set_var("LINXTERM_WORKSPACE_BASE", &base);
    std::env::set_var("LINXTERM_WORKSPACE", &id);
    if id != workspaces::DEFAULT {
        std::env::set_var("LINXTERM_DATA_DIR", &folder);
    }
    Ok(workspaces::hold_open(&folder))
}

fn main() -> std::process::ExitCode {
    // A Mac app is started with less than a program in a terminal is.
    linxterm_core::mac_app::prepare();
    // The background program that polls reports while the window is closed: no
    // window, and nothing of Qt.
    if std::env::args().nth(1).as_deref() == Some(linxterm_core::reports_service::ARGUMENT) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let outcome = if args.len() == 1 && linxterm_core::store_app::package().is_some() {
            linxterm_core::reports_service::start_listed()
        } else {
            linxterm_core::reports_service::Options::from_args(&args)
                .and_then(linxterm_core::reports_service::run)
        };
        return match outcome {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(problem) => {
                eprintln!("{problem}");
                std::process::ExitCode::from(2)
            }
        };
    }
    // Linux: Oracle's downloaded library is found only through the search path set at the start,
    // so LinXTerm starts again with it there, before any window or thread.
    linxterm_core::database::oracle_client::start_with_library_path();
    // Before anything is set for Qt: the programs a person starts from LinXTerm do not get it.
    linxterm_core::own_environment::remember();
    linxterm_core::prepare_data_folder();
    // A workspace of its own: its data folder is chosen before anything reads one.
    let _open = match choose_workspace() {
        Ok(mark) => mark,
        Err(problem) => {
            eprintln!("{problem}");
            return std::process::ExitCode::from(2);
        }
    };
    // Shift held as LinXTerm starts leaves the theme out; it is read before anything else.
    model::theme_bridge::note_start();
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Basic");
    }
    // The small approval window an agent's adapter starts: no browser, no sessions.
    let prompt = model::prompt_bridge::prompt_mode();
    // Traces: crashes are written into one that records, which this run joins, or
    // starts with --trace, before anything else can go wrong.
    let data_folder = linxterm_core::default_store_path()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    linxterm_core::trace::install_panic_hook();
    linxterm_core::trace::install_crash_handler();
    if !prompt {
        if let Some(folder) = &data_folder {
            use linxterm_core::trace::{self, Process};
            match trace::resume(folder, Process::Window) {
                Some(resumed) => model::trace_resumed(resumed),
                None if std::env::args().any(|a| a == "--trace") => {
                    if let Err(error) = trace::start(folder, false, Process::Window) {
                        eprintln!("{error}");
                    }
                }
                None => {}
            }
            let folder = folder.clone();
            std::thread::spawn(move || linxterm_core::chrome::clear_left_behind(&folder));
        }
    }
    let qt = model::qobject::qt_runtime_version().to_string();
    let engine_folder = if prompt {
        None
    } else {
        browser_component::prepare(&qt)
    };
    model::qobject::enable_browser_engine(
        engine_folder.is_some(),
        &QString::from(
            engine_folder
                .as_deref()
                .and_then(std::path::Path::to_str)
                .unwrap_or(""),
        ),
    );
    // Windows: Qt then reads the arguments in Unicode, not in the 8-bit code page.
    let mut app = Some(model::qobject::new_gui_application_native())
        .filter(|app| !app.is_null())
        .unwrap_or_else(QGuiApplication::new);
    model::qobject::initialize_branding();
    let preferences = linxterm_core::default_store_path()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("workspace.json")))
        .and_then(|p| linxterm_core::workspace::WorkspaceStore::load(&p).ok())
        .map(|w| w.preferences)
        .unwrap_or_default();
    model::qobject::apply_ui_font(&QString::from(
        serde_json::to_string(&preferences).unwrap().as_str(),
    ));
    // Before the window exists: how it is drawn is fixed when it is made.
    model::qobject::apply_drawing(&QString::from(preferences.drawing.as_str()));
    // The built-in browser's proxies go through LinXTerm's router, started before the engine, and only
    // when some proxy is chosen. On Linux the engine comes with the system's Qt, with no
    // component folder; on Windows it is the browser component.
    if !prompt && (engine_folder.is_some() || !cfg!(windows)) {
        let sessions = linxterm_core::default_store_path()
            .ok()
            .and_then(|p| linxterm_core::SessionStore::load(&p).ok())
            .map(|s| s.sessions)
            .unwrap_or_default();
        let routes = linxterm_core::browser_router::Routes::from_sessions(
            &sessions,
            preferences.browser_proxy.as_ref(),
        );
        match linxterm_core::browser_router::start_for_browser(routes) {
            Ok(Some(flags)) => model::qobject::add_browser_flags(&QString::from(flags.as_str())),
            Ok(None) => {}
            Err(error) => eprintln!("{error}"),
        }
    }
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        engine
            .as_mut()
            .on_object_creation_failed(|_, _| {
                eprintln!("The LinXTerm window could not be created.");
                std::process::exit(1);
            })
            .release();
        model::qobject::initialize_rdp_images(engine.as_mut());
        model::qobject::initialize_vnc_images(engine.as_mut());
        model::qobject::initialize_glass_images(engine.as_mut());
        model::qobject::initialize_highlighting();
        model::qobject::initialize_terminal_grid();
        model::qobject::initialize_fun_surface();
        model::qobject::initialize_dialog_keys();
        model::qobject::initialize_pointer_dot();
        model::qobject::initialize_browser_blocker();
        engine.load(&QUrl::from(if prompt {
            "qrc:/qt/qml/app/linxterm/qml/AgentPrompt.qml"
        } else {
            "qrc:/qt/qml/app/linxterm/qml/Main.qml"
        }));
    }
    if let Some(app) = app.as_mut() {
        let code = app.exec();
        // LinXTerm's icon leaves the notification area with it.
        linxterm_core::notify::finish();
        // A trace recording goes on in the next run if it was kept after restart; otherwise
        // closing saves it, and the next run says where.
        if let Some(folder) = &data_folder {
            use linxterm_core::trace;
            if trace::enabled() && !prompt {
                if trace::kept_after_restart(folder) == Some(false) {
                    if let Ok(path) = trace::stop(folder) {
                        model::trace_saved_at_exit(folder, &path);
                    }
                } else {
                    trace::end_process();
                }
            }
        }
        // The window has closed: a background program polling reports may begin at once.
        if let Some(folder) = linxterm_core::default_store_path()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        {
            linxterm_core::reports_service::clear_window(&folder);
        }
        // Qt 6.4 (Ubuntu 24.04's) crashes destroying the window's items while Orca is connected
        //: its work done, the program ends here rather than tearing them down. Only
        // then: ending early skips the browser's last save of its cookies.
        if cfg!(target_os = "linux")
            && model::qobject::teardown_may_crash()
            && linxterm_core::agent_prompt::screen_reader_running()
        {
            use std::io::Write;
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().flush();
            std::process::exit(code);
        }
        return std::process::ExitCode::from(code as u8);
    }
    std::process::ExitCode::FAILURE
}
