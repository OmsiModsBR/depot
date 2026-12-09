//! Start-up: finding the OMSI 2 installation, the graphics instance, the build, the allocator and the console.

use crate::output::Backend;
use anyhow::{anyhow, Result};
use omsi_render::Renderer;
use std::path::{Path, PathBuf};
use winit::keyboard::KeyCode;

/// CPU seconds this process has used so far (all threads), from `ps`.
pub(crate) fn process_cpu_seconds() -> Option<f64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "cputime=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    // [[dd-]hh:]mm:ss.ss
    let (days, rest) = match text.trim().split_once('-') {
        Some((d, r)) => (d.parse::<f64>().ok()?, r.to_string()),
        None => (0.0, text.trim().to_string()),
    };
    let secs = rest.split(':').try_fold(0.0, |acc, part| {
        part.parse::<f64>().ok().map(|v| acc * 60.0 + v)
    })?;
    Some(days * 86400.0 + secs)
}

pub(crate) fn shift_held_now(keys: &hashbrown::HashSet<KeyCode>) -> bool {
    keys.contains(&KeyCode::ShiftLeft) || keys.contains(&KeyCode::ShiftRight)
}

/// The launcher ends when the program that started it (`depot-launcher`, process `pid`) does,
/// stopped by hand included: else it stayed open on its own, and its preview helper with it
/// (the helper ends with the launcher, its input closing). Sessions it started go on.
pub(crate) fn end_with(pid: u32) {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        }
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const INFINITE: u32 = 0xFFFF_FFFF;
        // SAFETY: a handle of the launcher's own, kept until the process ends (that program
        // waits for the launcher, so `pid` is still its own here)
        let h = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        if h == 0 {
            log::warn!(
                "launcher: the program that started it ({pid}) is not found; it is not followed"
            );
            return;
        }
        std::thread::spawn(move || {
            // SAFETY: as above
            unsafe { WaitForSingleObject(h, INFINITE) };
            log::warn!("launcher: the program that started it ended, so does the launcher");
            std::process::exit(0);
        });
    }
    #[cfg(unix)]
    std::thread::spawn(move || loop {
        // (a process whose parent ends is handed to another one)
        if std::os::unix::process::parent_id() != pid {
            log::warn!("launcher: the program that started it ended, so does the launcher");
            std::process::exit(0);
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    });
}

/// Log lines to the error output and to a log file's writer.
pub(crate) struct Tee<W: std::io::Write>(pub W);

/// Whether this run is the launcher: started bare, or with `--launcher` (`args` as the
/// process got them, the program's name first).
pub fn launcher_process(args: &[String]) -> bool {
    bare(args) || args.iter().any(|a| a == "--launcher")
}

/// The developer mode's parameter (docs/DEVELOPER_MODE.md).
pub const DEV_FLAG: &str = "--dev";

/// Whether the program was started with nothing asked of it (`args` as the process got
/// them, the program's name first): no parameter at all, or only the developer mode's,
/// which says how to run and not what. That start is the launcher's.
pub fn bare(args: &[String]) -> bool {
    args.iter().skip(1).all(|a| a == DEV_FLAG)
}

/// The name a line of this process carries in `launcher.log`, which the launcher and the
/// preview helper both write; None for a game, whose lines go to its own `game.log`.
pub fn log_source(args: &[String]) -> Option<&'static str> {
    if args.iter().any(|a| a == "--preview-helper") {
        Some("preview-helper")
    } else if launcher_process(args) {
        Some("launcher")
    } else {
        None
    }
}

/// What the parameter `name` (`--log-level`, `--log-channels`) says on the command line
/// `args` (`--log-level debug` or `--log-level=debug`; the last one counts), read before
/// the arguments are parsed: the logger starts first, so that parsing them can be logged.
pub fn early_arg<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut found = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == name {
            found = rest.next().map(String::as_str).or(found);
        } else if let Some(value) = arg
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('='))
        {
            found = Some(value);
        }
    }
    found
}

/// What the logger is set up with, and what to say about it once it runs.
#[derive(Debug, PartialEq, Eq)]
pub struct LogSetup {
    /// The logger's filter.
    pub filter: String,
    /// Warnings for the log's first lines: a level or a channel that was not understood, or
    /// a `RUST_LOG` that overrides what was asked for.
    pub warnings: Vec<String>,
    /// A note for the log's first lines: the level in use, when one was asked for.
    pub note: Option<String>,
}

/// The logger's filter for the command line's `--log-level` value `level`, its
/// `--log-channels` value `channels` and the environment's `RUST_LOG` value `env`. A
/// `RUST_LOG` that says something wins (the specialist's override, any filter the logger
/// reads); else the level asked for, `info` without one, with the channels given a level of
/// their own at theirs. A level that is none of the four is `info`, and a channel entry that
/// is not understood is left out, each with a warning.
pub fn log_setup(level: Option<&str>, channels: Option<&str>, env: Option<&str>) -> LogSetup {
    use omsi_cfg::logfile::{ChannelLevels, LogLevel};
    if let Some(env) = env.map(str::trim).filter(|e| !e.is_empty()) {
        let asked: Vec<String> = [("--log-level", level), ("--log-channels", channels)]
            .into_iter()
            .filter_map(|(name, value)| value.map(|v| format!("{name} {v}")))
            .collect();
        return LogSetup {
            filter: env.to_string(),
            warnings: if asked.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "log level: RUST_LOG={env} is set and wins over {}",
                    asked.join(" and ")
                )]
            },
            note: None,
        };
    }
    let mut warnings = Vec::new();
    let global = match level.map(|l| (l, LogLevel::parse(l))) {
        Some((_, Some(level))) => level,
        Some((asked, None)) => {
            warnings.push(format!(
                "log level: \"{asked}\" is none of error, warn, info, debug; using {}",
                LogLevel::default().name()
            ));
            LogLevel::default()
        }
        None => LogLevel::default(),
    };
    let own = ChannelLevels::parse(channels.unwrap_or(""));
    warnings.extend(
        own.rejected
            .iter()
            .map(|why| format!("log channels: {why}; the entry is left out")),
    );
    let mut said: Vec<String> = Vec::new();
    if level.is_some() {
        said.push(global.name().to_string());
    }
    said.extend(
        own.levels
            .iter()
            .map(|(channel, level)| format!("{channel}={}", level.name())),
    );
    LogSetup {
        filter: if own.levels.is_empty() {
            global.filter()
        } else {
            own.filter(global)
        },
        warnings,
        note: (!said.is_empty()).then(|| format!("log level: {}", said.join(", "))),
    }
}

impl<W: std::io::Write> std::io::Write for Tee<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        self.0.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stderr().flush();
        self.0.flush()
    }
}

/// When the program started (set first thing in `run`), for saying how long a window took.
pub(crate) static PROCESS_START: std::sync::OnceLock<std::time::Instant> =
    std::sync::OnceLock::new();

/// Milliseconds since the program started.
pub(crate) fn since_start_ms() -> f64 {
    PROCESS_START
        .get()
        .map(|t| t.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Does this folder look like an OMSI 2 installation?
pub(crate) fn is_omsi_root(p: &Path) -> bool {
    // a complete installation of the original game (openOMSI's own content folder has the
    // same layout, but it is a mod overlay, not the game)
    omsi_cfg::missing_original_essentials(p).is_empty()
}

/// Say that the game cannot start, where the player sees it: a dialog when there is no
/// terminal to print to (a double click, the launcher), and the log as always.
pub(crate) fn fatal_dialog(title: &str, text: &str) {
    log::error!("{title}: {text}");
    // started from a terminal (the message is right there) or by a test harness
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) || omsi_cfg::flags::BACKGROUND.is_set()
    {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display alert \"{}\" message \"{}\" as critical",
            esc(title),
            esc(text)
        );
        let _ = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .status();
    }
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(
                hwnd: *mut core::ffi::c_void,
                text: *const u16,
                caption: *const u16,
                kind: u32,
            ) -> i32;
        }
        let wide = |s: &str| {
            s.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let (t, c) = (wide(text), wide(title));
        // MB_OK | MB_ICONERROR
        unsafe {
            MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10);
        }
    }
}

/// openOMSI's own content folder: the folder of the game binary, laid out like an OMSI 2
/// installation (Vehicles, maps, Sceneryobjects ...). Mods live here; it is searched before
/// the original installation.
/// The `Inputs/keyboard.cfg` the game follows: the content folder's once the launcher has
/// saved key bindings there, else the original installation's (never written) - or, where
/// that has none, its `keyboard_reset.cfg`, the standard keys OMSI falls back to as well.
pub(crate) fn keyboard_cfg(root: &Path) -> PathBuf {
    if let Some(own) = content_dir()
        .map(|c| c.join("Inputs/keyboard.cfg"))
        .filter(|p| p.exists())
    {
        return own;
    }
    omsi_cfg::original_keyboard_cfg(root)
}

/// The keys (scan codes without a modifier) the player's own `keyboard.cfg` (the content
/// folder's, written by the launcher) binds to something the original's does not bind to
/// them: see `App::own_keys`.
pub(crate) fn own_keys(root: &Path) -> std::collections::HashSet<i32> {
    own_bindings(root, 0)
}

/// The keys held with `modifier` (a chord: `KEY_SHIFT` …) that the file in use binds otherwise than OMSI 2's
/// own assignment ([`omsi_content::input::stock_keys::STOCK_KEYS`]): the player's own. Told apart from the
/// built-in list, not from the installation's file - a player who edited that file had
/// every change overridden by the game's conveniences (Z / X / C, Shift+number).
pub fn own_bindings(root: &Path, modifier: i32) -> std::collections::HashSet<i32> {
    let Ok(m) = omsi_content::KeyboardCfg::load(&keyboard_cfg(root)) else {
        return Default::default();
    };
    let stock: std::collections::HashSet<(String, i32, i32)> =
        omsi_content::input::stock_keys::STOCK_KEYS
            .iter()
            .map(|(a, k, md)| (a.to_ascii_lowercase(), *k, *md))
            .collect();
    m.vehicles
        .iter()
        .chain(m.game.iter())
        .filter(|b| {
            b.chord() == modifier
                && b.scan_code != 0
                && !stock.contains(&(b.action.to_ascii_lowercase(), b.scan_code, b.modifier))
        })
        .map(|b| b.scan_code)
        .collect()
}

pub(crate) fn content_dir() -> Option<PathBuf> {
    if let Some(d) = omsi_cfg::flags::CONTENT.os() {
        return Some(PathBuf::from(d));
    }
    // (the folder chosen under Setup, as the launcher installs mods into it)
    if let Some(d) = omsi_launcher_lib::chosen_content() {
        let _ = omsi_cfg::ensure_content_layout(&d);
        return Some(d);
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    // inside an .app bundle the binary sits in Contents/MacOS: use the folder beside the bundle
    let dir = if dir.ends_with("Contents/MacOS") {
        dir.parent()?.parent()?.parent()?.to_path_buf()
    } else {
        dir
    };
    let cand = omsi_cfg::content_folder_of(&dir);
    if !omsi_cfg::is_programs_folder(&cand)
        && (cand.exists() || std::fs::create_dir_all(&cand).is_ok())
        && omsi_cfg::is_writable(&cand)
    {
        Some(cand)
    } else {
        let fallback = omsi_cfg::paths::data_dir()?.join("content");
        let _ = omsi_cfg::ensure_content_layout(&fallback);
        Some(fallback)
    }
}

/// Where a save goes when the content folder takes none (`~/.depot/content`): a game
/// unpacked into Program Files, or a folder Windows' controlled folder access guards, said
/// "Could not save: access is denied (os error 5)" (#1673). The launcher lists the saves
/// there as well.
pub(crate) fn save_fallback_dir() -> Option<PathBuf> {
    Some(omsi_cfg::paths::data_dir()?.join("content"))
}

/// Where the last working installation was remembered.
pub(crate) fn root_memo() -> Option<PathBuf> {
    omsi_cfg::paths::root_memo()
}

/// Find the OMSI 2 installation without being told where it is.
pub(crate) fn find_root() -> Option<PathBuf> {
    let mut first: Vec<PathBuf> = Vec::new();
    if let Some(p) = omsi_cfg::flags::ROOT.os().map(PathBuf::from) {
        first.push(p);
    }
    if let Some(memo) = root_memo() {
        if let Ok(text) = std::fs::read_to_string(&memo) {
            first.push(PathBuf::from(text.trim()));
        }
    }
    // the folder the launcher was told about (Setup)
    if let Some(data) = omsi_cfg::paths::data_dir() {
        if let Ok(t) = std::fs::read_to_string(data.join("launcher.json")) {
            if let Some(r) = serde_json::from_str::<serde_json::Value>(&t)
                .ok()
                .and_then(|v| v.get("root").and_then(|r| r.as_str()).map(PathBuf::from))
            {
                first.push(r);
            }
        }
    }
    omsi_cfg::find_original_install(&first)
}

/// Of the card's memory budget (as DirectX 12 and Vulkan's memory budget report it), the
/// percentage from which wgpu refuses to make a texture or a buffer, as an "out of memory"
/// the game gets over (the texture left out, fewer textures from then on). Without it the
/// driver itself ran out, and wgpu takes that - in a submit, a present - as the device
/// lost (#48). Not a threshold for losing the device: that stays the driver's.
pub const RESOURCE_MEMORY_PERCENT: u8 = 95;

/// The instance's settings for `backends` (None: wgpu's default set).
pub fn instance_descriptor(backends: Option<wgpu::Backends>) -> wgpu::InstanceDescriptor {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    if let Some(b) = backends {
        d.backends = b;
    }
    d.memory_budget_thresholds = wgpu::MemoryBudgetThresholds {
        for_resource_creation: Some(RESOURCE_MEMORY_PERCENT),
        for_device_loss: None,
    };
    d
}

/// Use the native supported API for both windowed and offscreen rendering.
pub fn graphics_instance() -> wgpu::Instance {
    let descriptor = instance_descriptor(None);
    // (an interface whose only adapter is a software renderer - DirectX 12's "Microsoft
    // Basic Render Driver" on a chip without a DirectX 12 driver - comes after the others)
    let (mut software, mut last) = (None, None);
    for b in backend_order() {
        let instance = backend_instance(b);
        let adapters = pollster::block_on(instance.enumerate_adapters(b));
        if adapters.iter().any(|a| !is_software(&a.get_info())) {
            log::info!(
                "graphics: {:?} ({})",
                b,
                adapters
                    .iter()
                    .map(|a| a.get_info().name)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            return instance;
        }
        if adapters.is_empty() {
            log::info!("graphics: no {b:?} adapter here");
            last = Some(instance);
        } else {
            log::info!(
                "graphics: {b:?} has only a software renderer ({})",
                adapters
                    .iter()
                    .map(|a| a.get_info().name)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            software.get_or_insert(instance);
        }
    }
    software
        .or(last)
        .unwrap_or_else(|| wgpu::Instance::new(descriptor))
}

/// wgpu's device that draws nothing (the books of [`Backend::D3d9`]).
fn noop_instance() -> wgpu::Instance {
    let mut descriptor = instance_descriptor(None);
    descriptor.backends = wgpu::Backends::NOOP;
    descriptor.backend_options.noop = wgpu::NoopBackendOptions { enable: true };
    wgpu::Instance::new(descriptor)
}

/// The game window's instance: [`graphics_instance`], or wgpu's noop device under
/// [`Backend::D3d9`], where `omsi-render` only keeps the books.
pub(crate) fn game_instance() -> wgpu::Instance {
    if Backend::wanted() == Backend::D3d9 {
        log::info!("graphics: DirectX9 (D3D9Ex) chosen; wgpu runs on its noop device for the scene's books");
        return noop_instance();
    }
    graphics_instance()
}

/// The graphics interfaces in the order they are tried: Metal on a Mac; on Windows DirectX
/// 12 first (the Windows drivers' best-kept path: on Vulkan they reset the device -
/// "the graphics device was lost" - far more often), then Vulkan, then OpenGL for a card
/// without either (a GeForce GT 530); elsewhere Vulkan, then OpenGL. Settings → Graphics API
/// (`graphics_api`) or OMSI_BACKEND=vulkan|dx12|gl puts one first: a driver whose Vulkan
/// misbehaves is got round.
pub(crate) fn backend_order() -> Vec<wgpu::Backends> {
    if cfg!(target_os = "macos") {
        return vec![wgpu::Backends::METAL];
    }
    let settings = crate::settings::Settings::load();
    let wanted = if settings.vr_requested() {
        "dx12".to_owned()
    } else {
        omsi_cfg::flags::BACKEND
            .text()
            .unwrap_or(settings.graphics_api)
    };
    let all: Vec<wgpu::Backends> = if cfg!(windows) {
        vec![
            wgpu::Backends::DX12,
            wgpu::Backends::VULKAN,
            wgpu::Backends::GL,
        ]
    } else {
        vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
    };
    let first = match wanted.trim().to_ascii_lowercase().as_str() {
        "vulkan" => Some(wgpu::Backends::VULKAN),
        "dx12" | "directx" | "d3d12" if cfg!(windows) => Some(wgpu::Backends::DX12),
        "gl" | "opengl" | "gles" => Some(wgpu::Backends::GL),
        _ => None,
    };
    // (the one asked for first, the others after it: a machine without it still starts)
    first
        .into_iter()
        .chain(all.into_iter().filter(|b| Some(*b) != first))
        .collect()
}

/// A renderer in software on the processor (wgpu calls it a CPU adapter: WARP, llvmpipe,
/// SwiftShader).
fn is_software(info: &wgpu::AdapterInfo) -> bool {
    software_adapter(&info.name, info.device_type)
}

pub fn software_adapter(name: &str, device_type: wgpu::DeviceType) -> bool {
    device_type == wgpu::DeviceType::Cpu
        || name.contains("Microsoft Basic Render Driver")
        || name.contains("llvmpipe")
}

fn backend_instance(b: wgpu::Backends) -> wgpu::Instance {
    wgpu::Instance::new(instance_descriptor(Some(b)))
}

/// The renderer of "DirectX9 (D3D9Ex)": on `instance` (wgpu's noop device, see
/// [`game_instance`]), keeping the books of the scene for the Direct3D 9Ex device.
pub(crate) fn books_renderer(
    instance: &wgpu::Instance,
    options: omsi_render::RenderOptions,
) -> Result<Renderer> {
    pollster::block_on(Renderer::new_with(
        instance,
        None,
        Some(wgpu::TextureFormat::Bgra8UnormSrgb),
        options,
    ))
}

/// The renderer for a window: on `instance` if it can, else on the next graphics interface
/// and adapter that can (`instance` then becomes that one's). Laptops with a GeForce GT or
/// GTX beside the processor's graphics listed a Vulkan adapter whose device then could not
/// be opened (an old driver, the switchable graphics), or whose opening took wgpu down: the
/// game and the launcher ended before their window showed anything. Now each adapter that
/// can show the window is tried in turn - the card, then the processor's graphics - on
/// Vulkan, DirectX 12 and OpenGL, and only when none opens is the game given up, saying so.
pub(crate) fn window_renderer(
    instance: &mut wgpu::Instance,
    window: &std::sync::Arc<winit::window::Window>,
    options: omsi_render::RenderOptions,
) -> Result<Renderer> {
    for_window(instance, window, |adapter, surface| {
        pollster::block_on(Renderer::new_on(adapter, Some(surface), None, options))
    })
}

/// What `open` makes for a window (the game's renderer, or the launcher's plain device for
/// its interface): on `instance` if it can, else on the next graphics interface and adapter
/// that can, the way `window_renderer` says.
pub(crate) fn for_window<T>(
    instance: &mut wgpu::Instance,
    window: &std::sync::Arc<winit::window::Window>,
    mut open: impl FnMut(wgpu::Adapter, &wgpu::Surface<'static>) -> Result<T>,
) -> Result<T> {
    let mut failures: Vec<String> = Vec::new();
    // The instance made for the settings' interface first, then every interface in turn -
    // each made only when the ones before it could not draw. Made all at once, a Windows
    // machine drawing on DirectX 12 loaded the Vulkan loader and its layers (Optimus,
    // overlays) and made an OpenGL context for nothing, and when those were dropped right
    // after the renderer was made, the game and the launcher went down ("[Vulkan Loader]
    // vkDestroyFramebuffer: Invalid device", #1058, #1044) or hung (#746).
    // A software renderer (DirectX 12's "Microsoft Basic Render Driver", llvmpipe) only
    // when no graphics chip opens on any interface: an Intel HD 2500 has no DirectX 12
    // driver, DirectX 12 listed that renderer alone, and the game "started" on it at a
    // frame every few seconds instead of on the chip's OpenGL (#770).
    let mut made: Vec<(Option<wgpu::Backends>, wgpu::Instance)> = vec![(None, instance.clone())];
    let mut order = backend_order().into_iter();
    let mut no_surface: Vec<usize> = Vec::new();
    for software_round in [false, true] {
        let mut k = 0;
        loop {
            if k == made.len() {
                let Some(b) = order.next() else { break };
                log::info!("graphics: trying {b:?}");
                made.push((Some(b), backend_instance(b)));
            }
            let (b, inst) = made[k].clone();
            k += 1;
            if no_surface.contains(&(k - 1)) {
                continue;
            }
            let surface = match inst.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    failures.push(format!(
                        "{}: no surface ({e})",
                        b.map(|b| format!("{b:?}"))
                            .unwrap_or_else(|| "first choice".into())
                    ));
                    no_surface.push(k - 1);
                    continue;
                }
            };
            for adapter in Renderer::adapters_for(&inst, &surface) {
                let info = adapter.get_info();
                if is_software(&info) != software_round {
                    continue;
                }
                let what = format!("{} ({:?})", info.name, info.backend);
                if failures.iter().any(|f| f.starts_with(&what)) {
                    continue;
                }
                if software_round {
                    log::warn!("graphics: no graphics chip could be opened; trying the software renderer {what} (a few frames a second at best)");
                }
                match omsi_render::catch(|| open(adapter, &surface)) {
                    Some(Ok(r)) => {
                        if !failures.is_empty() {
                            log::warn!(
                                "graphics: drawing on {what}; before it {}",
                                failures.join("; ")
                            );
                        }
                        drop(surface);
                        *instance = inst;
                        return Ok(r);
                    }
                    Some(Err(e)) => {
                        log::warn!("graphics: {what} could not be opened: {e:#}");
                        failures.push(format!("{what}: {e:#}"));
                    }
                    None => {
                        log::warn!("graphics: {what} failed while being opened");
                        failures.push(format!("{what}: failed while being opened"));
                    }
                }
            }
        }
    }
    Err(anyhow!(
        "no graphics device could be opened ({}); updating the graphics driver usually helps",
        if failures.is_empty() {
            "no adapter can show a window".to_string()
        } else {
            failures.join("; ")
        }
    ))
}

/// What the program writes to its error output itself, past the logger, for a text the
/// logger was given too (`logged`: whether it took it). The error output of a game started
/// from the launcher is its `game.log`, so:
/// - in a terminal the text is printed as it is, as everything there is;
/// - anywhere else nothing is printed when the logger wrote the line (it is in the log
///   once, with the user's folder replaced and within the size cap);
/// - and a text the logger left out (a `RUST_LOG` without errors, no logger yet) is printed
///   with the same replacement as a log line.
pub fn past_the_logger(text: &str, terminal: bool, logged: bool) -> Option<String> {
    if terminal {
        Some(text.to_string())
    } else if logged {
        None
    } else {
        Some(
            omsi_cfg::logfile::Redactor::of_this_machine()
                .redact(text)
                .into_owned(),
        )
    }
}

/// Prints what [`past_the_logger`] says of `text` to the error output.
pub(crate) fn say_past_the_logger(text: &str, logged: bool) {
    let terminal = std::io::IsTerminal::is_terminal(&std::io::stderr());
    if let Some(said) = past_the_logger(text, terminal, logged) {
        eprintln!("{said}");
    }
}

/// The error the program ended on, said once: in a terminal as the standard message of a
/// failed `main`, anywhere else as an error line of the log (see [`past_the_logger`]).
pub fn say_final_error(error: &anyhow::Error) {
    let text = format!("Error: {error:?}");
    if !std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        log::error!("{text}");
    }
    say_past_the_logger(&text, log::log_enabled!(log::Level::Error));
}

/// Tell the player why the game cannot go on, also where there is no window yet (a message
/// box on Windows; the log and the terminal elsewhere).
pub(crate) fn fatal_message(text: &str) {
    log::error!("{text}");
    say_past_the_logger(
        &format!("Project Depot: {text}"),
        log::log_enabled!(log::Level::Error),
    );
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let wide = |s: &str| {
            s.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let (t, c) = (wide(text), wide("Project Depot"));
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(t.as_ptr()),
                PCWSTR(c.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

/// The commit this binary was built from (see `build.rs`), so a log or a screenshot says
/// which version is running.
pub const BUILD: &str = env!("OMSI_BUILD");

/// The release version, `MAJOR.MINOR.COMMIT` (see `build.rs` and docs/VERSIONING.md).
pub const VERSION: &str = env!("OPENOMSI_VERSION");

/// A window of `w` x `h` points made to fit the screen it opens on, and placed in its
/// middle: 1600 x 900 points at 125 % are 2000 x 1125 pixels, wider than a 1920 screen, and
/// the window opened partly off it (#771). Where the system tells no screen (Wayland), the
/// size as asked and no place.
/// The game runs inside gamescope (a Steam Deck's Gaming Mode, a Steam Machine): one
/// window, shown over the whole screen.
pub(crate) fn under_gamescope() -> bool {
    std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|d| d.to_ascii_lowercase().contains("gamescope"))
}

/// The monitor whose area holds the desktop point `at` (`rects`: each monitor's top left
/// and size in pixels, in the order of the system's list).
pub fn monitor_holding(rects: &[((i32, i32), (u32, u32))], at: (i32, i32)) -> Option<usize> {
    rects.iter().position(|&((x, y), (w, h))| {
        at.0 >= x
            && at.1 >= y
            && (at.0 as i64) < x as i64 + w as i64
            && (at.1 as i64) < y as i64 + h as i64
    })
}

/// `--monitor-at X,Y` as a point.
pub fn parse_point(text: &str) -> Option<(i32, i32)> {
    let (a, b) = text.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// The monitor a window opens on: the one that holds `prefer` (the launcher's, when it
/// hands the game its place), else the primary one, else the first.
pub(crate) fn window_monitor(
    event_loop: &winit::event_loop::ActiveEventLoop,
    prefer: Option<(i32, i32)>,
) -> Option<winit::monitor::MonitorHandle> {
    if let Some(at) = prefer {
        let monitors: Vec<_> = event_loop.available_monitors().collect();
        let rects: Vec<_> = monitors
            .iter()
            .map(|m| {
                (
                    (m.position().x, m.position().y),
                    (m.size().width, m.size().height),
                )
            })
            .collect();
        if let Some(i) = monitor_holding(&rects, at) {
            return monitors.into_iter().nth(i);
        }
    }
    event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next())
}

pub(crate) fn fit_window(
    event_loop: &winit::event_loop::ActiveEventLoop,
    w: f64,
    h: f64,
    prefer: Option<(i32, i32)>,
) -> (
    winit::dpi::LogicalSize<f64>,
    Option<winit::dpi::PhysicalPosition<i32>>,
) {
    let Some(m) = window_monitor(event_loop, prefer) else {
        return (winit::dpi::LogicalSize::new(w, h), None);
    };
    let (screen, scale) = (m.size(), m.scale_factor().max(0.5));
    let ((lw, lh), (x, y)) = fit_rect((w, h), (screen.width as f64, screen.height as f64), scale);
    let at = winit::dpi::PhysicalPosition::new(m.position().x + x, m.position().y + y);
    (winit::dpi::LogicalSize::new(lw, lh), Some(at))
}

/// `want` points fitted into a screen of `screen` pixels at `scale` (the size kept to 90 %
/// of its width and 85 % of its height - a title bar and a task bar take some - with the
/// shape kept), and where it starts for the screen's middle (pixels).
pub fn fit_rect(want: (f64, f64), screen: (f64, f64), scale: f64) -> ((f64, f64), (i32, i32)) {
    let (sw, sh) = (screen.0 / scale, screen.1 / scale);
    let k = (sw * 0.9 / want.0).min(sh * 0.85 / want.1).min(1.0);
    let (w, h) = ((want.0 * k).round(), (want.1 * k).round());
    let x = ((screen.0 - w * scale) * 0.5).max(0.0) as i32;
    // (a little above the middle: the title bar sits over the window's top)
    let y = ((screen.1 - h * scale) * 0.4).max(0.0) as i32;
    ((w, h), (x, y))
}

/// The application icon for the window (Windows and Linux; macOS takes the bundle's).
pub(crate) fn window_icon() -> Option<winit::window::Icon> {
    static PNG: &[u8] = include_bytes!("../../../../../assets/icons/app/depot-256.png");
    let img = image::load_from_memory(PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

/// The graphics mode of this run: the settings' (the file, or `OMSI_GRAPHICS`), or Enhanced
/// with `--enhanced` (`enhanced_flag`). A Vanilla that the Direct3D 9Ex renderer draws stays
/// Vanilla: its window is opened from the settings before the arguments are read.
pub fn resolved_graphics(
    settings: &crate::settings::Settings,
    enhanced_flag: bool,
) -> omsi_cfg::GraphicsMode {
    use omsi_cfg::GraphicsMode;
    if settings.backend() == Backend::D3d9 {
        if enhanced_flag {
            log::info!("--enhanced ignored: the mode is Vanilla, drawn by Direct3D 9Ex (choose Enhanced in the launcher, or OMSI_GRAPHICS=enhanced)");
        }
        return GraphicsMode::Vanilla;
    }
    if enhanced_flag {
        GraphicsMode::Enhanced
    } else {
        settings.graphics
    }
}

/// Volume of the AI vehicles and of the scenery's own sounds (OMSI's `sound_ai` and
/// `sound_scenery`), as the bits of an f32.
pub(crate) static SOUND_AI: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0x3f80_0000);
pub(crate) static SOUND_SCENERY: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// Edge of a mirror's picture (the `mirror_size` setting, OMSI's reflTexSize).
pub(crate) static MIRROR_SIZE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(256);

pub(crate) fn sound_gain(which: &std::sync::atomic::AtomicU32) -> f32 {
    f32::from_bits(which.load(std::sync::atomic::Ordering::Relaxed))
}

/// The `clouds` setting: clouds in the sky (off: a clear sky whatever the weather says).
pub(crate) static CLOUDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// `Settings::fair_weather_clouds`: a clear default sky gets a few clouds.
pub(crate) static FAIR_CLOUDS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
/// The `storm_clouds` setting: Enhanced draws a storm's cells (off: the overcast sky of the
/// other modes).
pub(crate) static STORM_CLOUDS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

/// macOS's allocator keeps freed large blocks for reuse, and they count as the game's
/// memory: after loading and unloading tiles it held more than half a gigabyte of them, and
/// `malloc_zone_pressure_relief` does not give them back. `MallocLargeCache=0` (read when
/// the process starts) returns them at once, so the game starts itself again with it, in
/// the same process (exec keeps the pid the launcher knows). `OMSI_KEEP_ALLOCATOR=1` skips it.
#[cfg(target_os = "macos")]
pub(crate) fn restart_with_allocator_settings() {
    use std::os::unix::process::CommandExt;
    if std::env::var_os("MallocLargeCache").is_some() || omsi_cfg::flags::KEEP_ALLOCATOR.is_set() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let err = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env("MallocLargeCache", "0")
        .exec();
    // only comes back when the exec failed: go on as we are
    eprintln!("could not restart with MallocLargeCache=0: {err}");
}

/// A Windows GUI program has no console; when it was started from one (cmd, PowerShell)
/// the log and --help still belong there.
#[cfg(windows)]
pub(crate) fn attach_parent_console() {
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // fails harmlessly when there is no parent console (a double click, the launcher, whose
    // redirected log file stays the output)
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
