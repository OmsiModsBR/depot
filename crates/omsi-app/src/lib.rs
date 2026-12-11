//! `omsi` - load an OMSI 2 map and render it.
//!
//! ```text
//! omsi --root "/path/to/OMSI 2" --map maps/Grundorf/global.cfg            # window
//! omsi --root ... --map ... --offscreen out.png --size 1600x900            # PNG
//! ```
//!
//! The game is this library; `main.rs` calls [`run`], and on Android the NativeActivity
//! calls `android_main` (see `core/implementation/android.rs`), which runs the launcher and
//! the game in one window of one process.

mod devtools;
mod frame;
mod gameplay;
mod hud;
mod launcher;
mod mapview;
mod output;
mod ui;
mod weather;
mod world;

mod settings;
mod showroom;

mod core;
mod input;
mod offscreen;
use crate::core::{admin, lan};


/// The crate's insides for the tests in `tests/` (see `testing`).
#[cfg(feature = "test-support")]
pub mod testing;

// the interface's translations (locales/app.yml; the English text is the key)
rust_i18n::i18n!("locales");
// (the tables are read when this crate compiles: this makes cargo compile it again when they
// change - the macro alone left the old texts in the program)
const _LOCALES: &str = include_str!("../locales/app.yml");

/// Show the interface in `code` (the settings' ENG / DEU / FRA / RUS).
pub(crate) fn ui_language(code: &str) {
    omsi_ui::i18n::set_lookup(|lang, text| {
        _rust_i18n_try_translate(lang, text)
            .map(|t| t.into_owned())
            .or_else(|| hud::tr_fill::fill(lang, text))
    });
    let iso = omsi_launcher_lib::language_iso(code);
    omsi_ui::i18n::set_language(iso);
    omsi_sim::vehicle_api::set_locale(iso);
}

use crate::core::cli::Args;
use crate::core::launcher_link::open_launcher;
use crate::core::startup::{self, graphics_instance, BUILD, VERSION};
use crate::core::{launcher_statics, make_app, prepare};
use anyhow::Result;
use clap::Parser;
use winit::event_loop::EventLoop;

/// The game (and its launcher) from the command line: what `main` does.
pub use crate::core::startup::say_final_error;

pub fn run() -> Result<()> {
    let _ = startup::PROCESS_START.set(std::time::Instant::now());
    omsi_cfg::migrate_legacy_data_dir();
    #[cfg(target_os = "macos")]
    startup::restart_with_allocator_settings();
    #[cfg(windows)]
    // (not the preview helper: its output is the launcher's pipe, and a console taken over
    // from the launcher had no business with it)
    if !std::env::args().any(|a| a == "--preview-helper") {
        startup::attach_parent_console();
    }
    // The launcher (started bare, or with --launcher) writes its lines to `launcher.log` as
    // well: a session's go to its `game.log`, but the launcher's own window has no console on
    // Windows, and what it said went nowhere.
    let args_now: Vec<String> = std::env::args().collect();
    let launcher_process = startup::launcher_process(&args_now);
    // The level: `--log-level` (the launcher passes its setting) and the channels given one
    // of their own by `--log-channels`, unless `RUST_LOG` is set.
    let log_setup = startup::log_setup(
        startup::early_arg(&args_now, "--log-level"),
        startup::early_arg(&args_now, "--log-channels"),
        std::env::var("RUST_LOG").ok().as_deref(),
    );
    let mut logger = env_logger::Builder::new();
    logger.parse_filters(&log_setup.filter);
    // (the HTTP client writes each address it asks at debug level, a key in its query too -
    // OpenWeather's is one: never below warnings, whatever RUST_LOG says)
    logger.filter_module("ureq", log::LevelFilter::Warn);
    logger.filter_module("ureq::unit", log::LevelFilter::Warn);
    // Every log file stops at the cap (`omsi_cfg::logfile`), its last line saying so, and
    // holds a placeholder where the user's folder or name would show.
    let private = omsi_cfg::logfile::Redactor::of_this_machine();
    // (whether this program's lines go to a file: a game started by hand in a terminal
    // writes to the terminal, as it is)
    let mut log_is_a_file = true;
    match startup::log_source(&args_now) {
        Some(_) if launcher_process => {
            let file = omsi_launcher_lib::launcher_log_path();
            let _ = std::fs::create_dir_all(omsi_launcher_lib::data_dir());
            // (replaced at each start; the lines then go through the launcher's one handle
            // on it, opened to append: the preview helper writes the same file, and a
            // handle that is not appending would write over its lines)
            if std::fs::File::create(&file).is_ok() {
                logger.target(env_logger::Target::Pipe(Box::new(startup::Tee(
                    omsi_launcher_lib::LauncherLog,
                ))));
            }
        }
        // (the preview helper: its lines go to the launcher's file, which its error output
        // is too; the logger writes the file itself so that the cap is kept)
        Some(_) => {
            if let Ok(f) = omsi_cfg::logfile::CappedFile::open(
                &omsi_launcher_lib::launcher_log_path(),
                omsi_cfg::logfile::LOG_CAP_BYTES,
            ) {
                logger.target(env_logger::Target::Pipe(Box::new(
                    omsi_cfg::logfile::Redacting::new(f, private),
                )));
            }
        }
        // (a game: the launcher made its error output the session's `game.log`; started by
        // hand in a terminal, nothing is a file and nothing is capped)
        None => {
            log_is_a_file = !std::io::IsTerminal::is_terminal(&std::io::stderr());
            if log_is_a_file {
                logger.target(env_logger::Target::Pipe(Box::new(
                    omsi_cfg::logfile::Redacting::new(
                        omsi_cfg::logfile::Capped::new(
                            std::io::stderr(),
                            omsi_cfg::logfile::LOG_CAP_BYTES,
                        ),
                        private,
                    ),
                )));
            }
        }
    }
    // The launcher's file holds two programs' lines, so each says which wrote it; a game's own
    // lines (`game.log`) need no tag.
    if let Some(source) = startup::log_source(&args_now) {
        use std::io::Write;
        logger.format(move |buf, r| {
            writeln!(
                buf,
                "[{} {:<5} {}] [{source}] {}",
                buf.timestamp(),
                r.level(),
                r.target(),
                r.args()
            )
        });
    }
    logger.init();
    // a panic goes into the log (which the launcher keeps per session) with where it
    // happened and a backtrace, not only to a terminal that may not be there
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if omsi_render::catching() {
            log::warn!("caught by the renderer: {info}");
            return;
        }
        log::error!(
            "the game stopped on an error (build {BUILD}): {info}\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        // (the line above is the record in a log file; the standard message would say it
        // again past the logger, with the paths as they are and beyond the file's cap)
        if !log_is_a_file {
            default_hook(info);
        } else {
            // (a `RUST_LOG` that leaves this module out dropped the line above: the panic
            // is said all the same, with the same replacement as a log line)
            startup::say_past_the_logger(
                &format!("the game stopped on an error (build {BUILD}): {info}"),
                log::log_enabled!(log::Level::Error),
            );
        }
    }));
    for warning in &log_setup.warnings {
        log::warn!("{warning}");
    }
    if let Some(note) = &log_setup.note {
        log::info!("{note}");
    }
    log::info!(
        "Project Depot {VERSION}, build {BUILD}{}",
        if std::env::var_os("MallocLargeCache").is_some() {
            " (large allocations returned at once)"
        } else {
            ""
        }
    );
    let args = Args::parse();
    // Started by a double click or with no arguments at all: that is the launcher's job.
    // The launcher itself runs the game with a full command line (--no-menu, --map, ...).
    // (the developer mode's parameter alone asks for nothing: the launcher, in that mode)
    let bare = startup::bare(&args_now);
    let Some((args, server_cfg)) = prepare(args, bare)? else {
        return Ok(());
    };
    if args.preview_helper {
        return showroom::helper_main();
    }
    if args.launcher || (bare && !args.menu) {
        // the launcher window (the game started again by it with a full command line);
        // OMSI_LAUNCHER=<program> still opens another launcher instead
        if omsi_cfg::flags::LAUNCHER.is_set() && open_launcher()? {
            if args.dev {
                // (another program, with a command line of its own: nothing is handed on)
                log::warn!(
                    "developer mode: not handed to the launcher OMSI_LAUNCHER names; start the game with --dev to use it"
                );
            }
            return Ok(());
        }
        if let Some(pid) = args.parent_pid {
            startup::end_with(pid);
        }
        launcher_statics();
        // (developer mode is this run's only: the games started from here get it too)
        omsi_launcher_lib::set_dev_run(args.dev);
        if args.dev {
            log::info!("developer mode: on for this run and the games it starts");
        }
        return launcher::run(graphics_instance());
    }
    let Some(app) = make_app(args, server_cfg)? else {
        return Ok(());
    };
    let event_loop = EventLoop::new()?;
    // SIGTERM (the launcher's Stop) and Ctrl+C end the session the way Escape does
    let proxy = event_loop.create_proxy();
    frame::quit::install(move |_| {
        let _ = proxy.send_event(());
    });
    let mut app = app;
    let r = event_loop.run_app(&mut app);
    // the game's GPU resources go with it: letting the device's queue go waits for the GPU,
    // and wgpu panics when a card that hangs does not answer in time - the game had ended in
    // order, and that panic was its crash in the report (#48)
    if !close_app(app) {
        log::warn!("the graphics device did not close in order (the game had ended already)");
    }
    r?;
    Ok(())
}

/// Let `app` go, a panic in letting it go caught (see `run`). Whether it went in order.
pub fn close_app<T>(app: T) -> bool {
    omsi_render::catch(move || drop(app)).is_some()
}
