//! PhotoCraft's full editor hosted by the native Be API: a `BApplication` and a `BWindow` per egui
//! viewport (`native/host.cpp`, `viewports`, `platform`): the main window, and the floating
//! panels', documents' and dialogs' own windows the desktop app opens.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(not(target_os = "haiku"), allow(dead_code))]
#[cfg(target_os = "haiku")]
#[path = "../../photocraft/src/crash_guard.rs"]
mod crash_guard;
mod damage;
mod displays;
mod texture_fit;
// Smart Object › Edit Contents in another application (an SVG editor such as Inkscape, chosen
// with Other application): the desktop app's session, which launches it and watches its saves.
#[cfg(target_os = "haiku")]
#[path = "../../photocraft/src/external_svg.rs"]
mod external_svg;
#[cfg(target_os = "haiku")]
mod gpu;
#[cfg(target_os = "haiku")]
mod host;
mod keys;
// Serialize the shared logging tests while they check ownership of file locks.
#[cfg(all(test, target_os = "haiku"))]
fn no_child_spawns() -> std::sync::RwLockWriteGuard<'static, ()> {
    static CHILD_SPAWNS: std::sync::RwLock<()> = std::sync::RwLock::new(());
    CHILD_SPAWNS.write().unwrap_or_else(std::sync::PoisonError::into_inner)
}
#[cfg(target_os = "haiku")]
#[path = "../../photocraft/src/logging.rs"]
mod logging;
mod native_menu;
#[cfg(target_os = "haiku")]
mod platform;
#[cfg(target_os = "haiku")]
mod present;
mod print;
mod raster;
#[cfg(target_os = "haiku")]
mod scanout;
#[cfg(target_os = "haiku")]
mod services;
#[cfg(target_os = "haiku")]
mod shell;
mod tablet;
// air/OS Mobile's touch layout (MobileShell).
mod touch;
mod viewports;

#[cfg(not(target_os = "haiku"))]
fn main() {
    eprintln!("PhotoCraft for air/OS requires Haiku; run `photocraft` on other platforms.");
    std::process::exit(1);
}
#[cfg(target_os = "haiku")]
fn main() {
    if let Err(e) = native_main() {
        eprintln!("PhotoCraft: {e}");
        std::process::exit(1);
    }
}
#[cfg(target_os = "haiku")]
fn native_main() -> Result<(), String> {
    use photocraft_ui_egui::PhotocraftApp;
    host::export_locale();
    let logger = logging::install();
    crash_guard::install_hook();
    // The editor's memory budgets: the kernel's figures (sysinfo has none on air/OS).
    photocraft_raster::memory::system::set_host_provider(host::memory);
    let mut files = Vec::new();
    let mut control = None;
    let mut token_file = None;
    let mut read_root = None;
    let mut write_root = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" => {
                println!("PhotoCraft {} for air/OS", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!("PhotoCraft [--control PORT --control-token-file FILE] [--automation-read-root DIR] [--automation-write-root DIR] [FILE…]");
                return Ok(());
            }
            "--control" => {
                control = Some(args.next().and_then(|s| s.parse::<std::num::NonZeroU16>().ok()).ok_or("--control requires a port from 1 to 65535")?.get());
            }
            "--control-token-file" => {
                token_file = Some(std::path::PathBuf::from(args.next().ok_or("missing token file")?));
            }
            "--automation-read-root" => read_root = Some(std::path::PathBuf::from(args.next().ok_or("missing read root")?)),
            "--automation-write-root" => write_root = Some(std::path::PathBuf::from(args.next().ok_or("missing write root")?)),
            _ if arg.starts_with('-') => return Err(format!("Unknown option: {arg}")),
            _ => files.push(arg),
        }
    }
    // Before the log file, the preferences or the recovery records are touched: a second launch
    // (from Terminal; Tracker hands documents to the running copy itself) passes its documents to
    // the running copy and ends. Automation keeps a process of its own in the desktop app, which
    // one executable file can't have here.
    if host::init(services::SIGNATURE)? == host::Launch::HandedOver {
        if control.is_some() {
            return Err("PhotoCraft is already running from this file; --control needs a copy of its own (run it from another file)".into());
        }
        std::process::exit(0);
    }
    let automation = if control.is_some() {
        Some(photocraft_automation::AuthorizedWorkspace::new(read_root.as_deref(), write_root.as_deref()).map_err(|e| e.to_string())?)
    } else {
        None
    };
    // Bound before the window opens, as the desktop app does: a port in use ends the launch.
    let control = match control {
        Some(port) => Some(std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("control server failed to bind 127.0.0.1:{port}: {e}"))?),
        None => None,
    };
    let token = if control.is_some() {
        let path = token_file.as_deref().ok_or("--control requires --control-token-file FILE")?;
        Some(photocraft_automation::security::server_token(None, Some(path)).map_err(|e| e.to_string())?)
    } else {
        None
    };
    if let Some(logger) = logger
        && let Some(dir) = services::config_dir()
    {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if let Err(e) = logger.attach_dir(&dir.join("logs")) {
            log::warn!(target: "photocraft_haiku", "Log file: {e}");
        }
    }
    services::claim_document_types();
    let workers = worker_threads(std::env::var("PHOTOCRAFT_THREADS").ok().as_deref(), std::thread::available_parallelism().map_or(4, std::num::NonZero::get));
    log::info!(target: "photocraft_haiku", "{workers} worker threads");
    if let Err(e) = rayon::ThreadPoolBuilder::new().num_threads(workers).build_global() {
        log::warn!(target: "photocraft_haiku", "Worker pool: {e}");
    }
    let scale = host::ui_scale();
    // The main window opens before the interface starts, so it shows at once.
    let root = host::open_window(&host::WindowSpec {
        title: "PhotoCraft".into(),
        position: None,
        size: [1440.0 * scale, 900.0 * scale],
        min_size: Some([640.0 * scale, 420.0 * scale]),
        max_size: None,
        decorations: true,
        resizable: true,
        visible: true,
        zoomed: false,
        fullscreen: false,
        floating: false,
        buttons: [true; 3],
    })
    .ok_or("couldn't open the window")?;
    let worker = std::thread::Builder::new()
        .name("PhotoCraft interface".into())
        .stack_size(16 << 20)
        .spawn(move || {
            let result = crash_guard::guard("Interface", || {
                let ctx = egui::Context::default();
                let mut services = services::native(automation, ctx.clone());
                services.preset_store = services::config_dir().map(|d| photocraft_engine::preset_store::open_dir_async(d.join("Presets")));
                use photocraft_engine::print_cmds::PrintExt;
                let mut session = photocraft_engine::Session::new();
                // File › Print: the print server's printers, and jobs through the print kit.
                *session.print_spooler_mut() = Some(services::print_spooler());
                *session.printer_source_mut() = Some(services::printer_source());
                let decision =
                    craft::window::policy::decide_for(craft::window::Prefix::new("PHOTOCRAFT"), craft::host::target::Backend::from_env(), Default::default());
                PhotocraftApp::setup_window(&ctx, Default::default(), decision, services::config_dir().as_deref());
                let mut app = PhotocraftApp::with_context(ctx.clone(), session, services);
                app.background_jobs = true;
                if let (Some(listener), Some(token)) = (control, token) {
                    let host = craft::ui::runtime::windows::WindowHost::of(&ctx);
                    let (requests, server) = craft::automation::server::serve(listener, token, host).map_err(|e| e.to_string())?;
                    app = app.with_control(requests);
                    app.services.agent_link = Some(craft::automation::agents::AgentLink::from_launch(server));
                }
                for path in files {
                    if let Err(e) = app.open_path(&path) {
                        app.open_failed(&path, &e);
                    }
                }
                let mut shell = shell::Shell::new(app, ctx, root, scale)?;
                shell.run();
                shell.finish();
                Ok(())
            });
            if let Err(e) = &result {
                log::error!(target: "photocraft_haiku", "{e}");
                // As upstream's start-up failure dialog does (#7643): name the log to attach.
                match logger.and_then(logging::AppLogger::path) {
                    Some(log) => host::alert("PhotoCraft", &format!("{e}\n\nThe log is in {}.", log.display())),
                    None => host::alert("PhotoCraft", e),
                }
            }
            host::quit();
            result
        })
        .map_err(|e| e.to_string())?;
    host::run();
    worker.join().map_err(|_| "Interface thread stopped unexpectedly".to_string())?
}

/// The worker pool's size: `PHOTOCRAFT_THREADS` when it is a number from 1 to 256, else the
/// processors, at most [`MAX_WORKERS`].
fn worker_threads(env: Option<&str>, cpus: usize) -> usize {
    match env.and_then(|v| v.trim().parse::<usize>().ok()) {
        Some(n @ 1..=256) => n,
        _ => cpus.clamp(1, MAX_WORKERS),
    }
}

/// See docs/haiku.md (Performance): on the X399 (16 cores) six workers paint a stroke in two
/// thirds of the time eight take, with the filters about as fast; 16 and 32 are slower at everything.
const MAX_WORKERS: usize = 6;

#[cfg(test)]
mod tests {
    #[test]
    fn worker_threads_take_the_variable_or_the_capped_processor_count() {
        use super::{MAX_WORKERS, worker_threads};
        assert_eq!(worker_threads(None, 32), MAX_WORKERS);
        assert_eq!(worker_threads(None, 2), 2);
        assert_eq!(worker_threads(None, 0), 1);
        assert_eq!(worker_threads(Some("16"), 32), 16);
        assert_eq!(worker_threads(Some(" 3 "), 32), 3);
        assert_eq!(worker_threads(Some("0"), 32), MAX_WORKERS);
        assert_eq!(worker_threads(Some("lots"), 4), 4);
    }
}
