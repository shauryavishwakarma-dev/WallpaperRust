#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! `frame-ui` desktop manager entry point.
//!
//! Launches the Wallpaper Engine–inspired library browser, property inspector, display map,
//! settings panel, and persistent Windows system tray supervisor.

use std::path::PathBuf;

use frame_ui::{UiApp, UiAppConfig};

#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn attach_parent_console_if_cli(args: &[String]) {
    if args
        .iter()
        .any(|a| a == "--help" || a == "-h" || a == "--probe-workshop" || a == "--probe-sources")
    {
        // SAFETY: `AttachConsole(ATTACH_PARENT_PROCESS)` only attaches to an already-existing
        // parent terminal when CLI flags are explicitly passed; it never creates a new CMD window.
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(
                windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
    }
}

fn init_logging() {
    let dir = frame_ui::logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log_path = dir.join("frame-rust.log");
    // Cap log file growth on startup so disk usage never exceeds ~2 MiB.
    if let Ok(meta) = std::fs::metadata(&log_path)
        && meta.len() > 2 * 1024 * 1024
    {
        let backup = dir.join("frame-rust.prev.log");
        let _ = std::fs::rename(&log_path, &backup);
    }

    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        let writer = std::sync::Mutex::new(file);
        tracing_subscriber::fmt()
            .with_target(false)
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(writer)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_target(false)
            .with_max_level(tracing::Level::INFO)
            .init();
    }
}

#[cfg(target_os = "linux")]
fn configure_linux_allocator() {
    unsafe extern "C" {
        fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
    }
    // `M_TRIM_THRESHOLD` (-1), `M_MMAP_THRESHOLD` (-3), `M_ARENA_MAX` (-8):
    // cap multi-thread glibc arenas to 1 and direct-mmap allocations >= 64 KiB
    // so freed video decoder / frame buffers return to the OS immediately.
    // SAFETY: Standard glibc `mallopt` parameters invoked before worker threads spawn.
    unsafe {
        mallopt(-8, 1);
        mallopt(-3, 65_536);
        mallopt(-1, 65_536);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    configure_linux_allocator();

    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    attach_parent_console_if_cli(&args);

    init_logging();
    #[cfg(target_os = "windows")]
    if args.iter().any(|a| a == "--probe-workshop") {
        let q = frame_ui::workshop::WorkshopQuery {
            sort: "trend".to_string(),
            search: String::new(),
            wallpaper_type: String::new(),
            age_rating: "Everyone".to_string(),
            required_tags: Vec::new(),
            hide_anime: false,
            page: 1,
        };
        let res = frame_ui::workshop::fetch_workshop_page(&q, &std::collections::BTreeSet::new());
        if let Some(err) = res.error {
            eprintln!("Workshop probe error: {err}");
            std::process::exit(1);
        }
        println!(
            "Steam Workshop live OK: page={}/{} total={} fetched={}",
            res.page,
            res.total_pages,
            res.total_count,
            res.items.len()
        );
        for item in res.items.iter().take(5) {
            println!(
                "  [{}] {} ({}, subs={})",
                item.id, item.title, item.wallpaper_type, item.subscriptions
            );
        }
        return;
    }
    #[cfg(target_os = "windows")]
    if args.iter().any(|a| a == "--probe-sources") {
        let mut failed = false;
        for src in ["wallhaven", "nasa", "wikimedia"] {
            let q = frame_ui::sources::ExternalSourceQuery {
                source: src.to_string(),
                search: String::new(),
                category: String::new(),
                sort: if src == "wallhaven" {
                    "toplist".to_string()
                } else {
                    String::new()
                },
                resolution: String::new(),
                hide_anime: false,
                page: 1,
            };
            let res = frame_ui::sources::fetch_external_source_page(
                &q,
                &std::collections::BTreeSet::new(),
            );
            if let Some(err) = res.error {
                eprintln!("[FAIL] {src}: {err}");
                failed = true;
            } else {
                println!(
                    "[OK]   {src}: page={}/{} total={} fetched={}",
                    res.page,
                    res.total_pages,
                    res.total_count,
                    res.items.len()
                );
                for it in res.items.iter().take(2) {
                    println!(
                        "       - [{}] {} ({}, {}, {})",
                        it.id,
                        it.title,
                        it.wallpaper_type,
                        it.resolution.as_deref().unwrap_or("-"),
                        it.license
                    );
                }
            }
        }
        if failed {
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "frame-ui — Live Wallpaper Engine Desktop Manager\n\
             Usage: frame-ui [--minimized] [--devtools] [--no-resume] [--seconds N] [--config <path>]\n\n\
             Flags:\n\
               --minimized      Start directly in the system tray (0 MB UI RAM)\n\
               --devtools       Enable WebView2 DevTools (F12)\n\
               --no-resume      Do not auto-launch the saved default wallpaper on startup\n\
               --seconds N      Auto-exit after N seconds (for smoke testing)\n\
               --config <path>  Override settings.json path"
        );
        return;
    }

    #[cfg(target_os = "windows")]
    {
        let config = UiAppConfig {
            start_minimized: args.iter().any(|a| a == "--minimized"),
            devtools: args.iter().any(|a| a == "--devtools"),
            auto_resume: !args.iter().any(|a| a == "--no-resume"),
            max_seconds: parse_u64_flag(&args, "--seconds"),
            config_path: parse_str_flag(&args, "--config").map(PathBuf::from),
        };

        // Enforce single-instance for normal desktop launches: if another frame-rust is already
        // running (even minimized to tray), wake & focus it and exit this duplicate process cleanly.
        let instance_guard = if config.max_seconds.is_none() {
            match frame_ui::instance::SingleInstanceGuard::acquire() {
                Ok(Some(guard)) => Some(guard),
                Ok(None) => {
                    tracing::info!(
                        "frame-rust is already running; signaled existing instance to focus"
                    );
                    return;
                }
                Err(err) => {
                    tracing::warn!("single-instance check failed ({err}); continuing launch");
                    None
                }
            }
        } else {
            None
        };

        let start_res = UiApp::start(config).map(|app| match instance_guard {
            Some(g) => app.with_single_instance(g),
            None => app,
        });
        match start_res.and_then(UiApp::run) {
            Ok(()) => {}
            Err(err) => {
                eprintln!("frame-ui error: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if args.iter().any(|a| a == "--manager-ui") {
            let subtitle = parse_str_flag(&args, "--subtitle").unwrap_or("Linux");
            if let Err(err) = frame_ui::linux_app::run_manager_ui_process(subtitle) {
                eprintln!("frame-ui manager error: {err}");
                std::process::exit(1);
            }
            return;
        }
        let config = UiAppConfig {
            start_minimized: args.iter().any(|a| a == "--minimized"),
            auto_resume: !args
                .iter()
                .any(|a| a == "--no-resume" || a == "--no-restore"),
            config_path: parse_str_flag(&args, "--config").map(PathBuf::from),
            tools_exe: parse_str_flag(&args, "--tools-exe").map(PathBuf::from),
        };
        let mut app = match UiApp::new(config) {
            Ok(a) => a,
            Err(err) => {
                eprintln!("frame-ui error: {err}");
                std::process::exit(1);
            }
        };
        if let Err(err) = app.run() {
            eprintln!("frame-ui error: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(target_os = "windows")]
fn parse_u64_flag(args: &[String], name: &str) -> Option<u64> {
    parse_str_flag(args, name).and_then(|v| v.parse::<u64>().ok())
}

fn parse_str_flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}
