//! The command line: `Args` and the small parsers of its values.

use anyhow::{anyhow, Result};
use clap::Parser;
use glam::DVec3;
use omsi_render::Camera;
use std::path::PathBuf;

/// The window and picture size when `--size` is not given.
pub(crate) const DEFAULT_SIZE: &str = "1600x900";

#[derive(Parser, Debug, Clone)]
#[command(name = "depot", version = crate::core::startup::VERSION, about = "Project Depot")]
pub struct Args {
    /// OMSI 2 installation root (the folder that contains `maps`, `Vehicles`, …).
    /// Found by itself when left out: $OMSI_ROOT, the folder remembered from last time,
    /// a folder next to this program, or the usual Steam locations.
    #[arg(long, default_value = ".")]
    pub root: PathBuf,
    /// Map to load, relative to root (e.g. maps/Grundorf/global.cfg).
    #[arg(long, default_value = "maps/Grundorf/global.cfg")]
    pub map: String,
    /// How much the log holds: error, warn, info (the default) or debug (also every file
    /// the game loads and every failure). Anything else is info, with a warning in the log.
    /// A `RUST_LOG` in the environment wins over it.
    #[arg(long = "log-level")]
    pub log_level: Option<String>,
    /// A level of their own for parts of the program, over `--log-level`:
    /// `channel=level` entries separated by commas (`physics=debug,render=warn`). The
    /// channels are script, content, audio, physics, ai, network, render, input and app.
    /// An entry that is not understood is left out, with a warning in the log.
    #[arg(long = "log-channels")]
    pub log_channels: Option<String>,
    /// Render one frame to this PNG instead of opening a window.
    #[arg(long)]
    pub offscreen: Option<PathBuf>,
    /// Offscreen image size.
    #[arg(long, default_value = DEFAULT_SIZE)]
    pub size: String,
    /// Camera: x,y,z,yaw,pitch (world metres / degrees). Default: the map's editor camera.
    #[arg(long)]
    pub cam: Option<String>,
    /// Only load tiles within this many tiles of the camera/spawn tile, all at once
    /// (default: 2 for offscreen renders; the window streams the tiles around the camera).
    #[arg(long)]
    pub radius: Option<i32>,
    /// How far around the camera the window keeps tiles loaded (m); `view_distance` in the
    /// settings file, 1200 m by default.
    #[arg(long = "view-distance")]
    pub view_distance: Option<f64>,
    /// Load every tile of the map.
    #[arg(long)]
    pub all: bool,
    /// Vehicle to spawn (relative to root, e.g. Vehicles/MAN_SD200/MAN_SD80.bus).
    #[arg(long)]
    pub bus: Option<String>,
    /// Entry point index (from global.cfg) where the vehicle is placed.
    #[arg(long, default_value_t = 0)]
    pub entry: usize,
    /// View: driver, pax, outside, or free; mirror<n> shows what mirror n's camera sees (a check).
    #[arg(long, default_value = "driver")]
    pub view: String,
    /// Put the bus into service at the start of the run (the Shift+U auto-start). With
    /// `--situation` the bus is not started up again (it keeps its saved state and IBIS);
    /// the flag then only has the duty's next trips typed into the IBIS as they come.
    #[arg(long)]
    pub autostart: bool,
    /// Start as a pedestrian where the bus would stand (the bus left out): one is placed
    /// from the game menu, or a placed one taken over at its driver's door (G).
    #[arg(long)]
    pub on_foot: bool,
    /// Control preset: `simple` (W/S/A/D and Up/Down drive, Left/Right switch the interior
    /// camera as in OMSI; the default), `wasd`,
    /// `arrows` (leaves W, S and D to the jobs `Inputs/keyboard.cfg` gives them - wipers,
    /// viewpoint and the D of the automatic gearbox) or `omsi` (only the original layout,
    /// Shift + numpad). With WASD driving, hold shift for the OMSI meaning of a key.
    #[arg(long, default_value = "simple")]
    pub drive_keys: String,
    /// LAN play: host a session on this UDP port (27015 when the value is 0).
    #[arg(long)]
    pub lan_host: Option<u16>,
    /// LAN play: join the host at ip[:port], or `auto` to find one on the local network.
    #[arg(long)]
    pub lan_join: Option<String>,
    /// Dedicated server: host a session from this server.cfg (written with the defaults when
    /// missing), with no window, no sound and no graphics card.
    #[arg(long)]
    pub server: Option<PathBuf>,
    /// Your name as the other players see it.
    #[arg(long, default_value = "Driver")]
    pub lan_name: String,
    /// Fire script triggers after spawning: name[@seconds],… (times apply during --drive).
    #[arg(long)]
    pub triggers: Option<String>,
    /// Set script variables after spawning: name=value[,name=value…].
    #[arg(long)]
    pub setvar: Option<String>,
    /// Offscreen: simulate this many seconds with full throttle before rendering.
    #[arg(long)]
    pub drive: Option<f32>,
    /// Number of AI traffic vehicles to keep around the camera (0 = none).
    #[arg(long, default_value_t = 0)]
    pub traffic: usize,
    /// Paint scheme / advert of the player vehicle: item name or index from its .cti files.
    #[arg(long)]
    pub paint: Option<String>,
    /// Number plate (registration) of the player vehicle, e.g. `--plate "B-AB 1234"`: it goes
    /// into the bus's `ident` string variable instead of the plate its `[number]` list, its
    /// `[registration_*]` mode or the map's `registrations.txt` gives it.
    #[arg(long)]
    pub plate: Option<String>,
    /// Fleet number of the player vehicle from its `[number]` list, e.g. `--number 4711`
    /// (the first entry when absent or not in the list); it goes into the `number` string
    /// variable and, unless the plate is free, gives the plate that list pairs with it.
    #[arg(long)]
    pub number: Option<String>,
    /// Time of day at start, HH:MM (default 09:00).
    #[arg(long, default_value = "09:00")]
    pub time: String,
    /// Run the timetable: scheduled AI buses from the map's TTData (needs --traffic > 0 or this).
    #[arg(long)]
    pub schedule: bool,
    /// With --schedule: the timetable for the player's own duty only, no timetable AI
    /// buses (the launcher's "Disable timetable buses" with a line chosen).
    #[arg(long)]
    pub no_timetable_buses: bool,
    /// Date at start, YYYY-MM-DD (default 1989-05-30).
    #[arg(long)]
    pub date: Option<String>,
    /// Window mode: quit after this many seconds (automated runs).
    #[arg(long)]
    pub exit_after: Option<f32>,
    /// Depot (.hof) name for the player vehicle (default: the map's depot group).
    #[arg(long)]
    pub hof: Option<String>,
    /// Set script string variables after spawning: name=value[,name=value…].
    #[arg(long)]
    pub setstr: Option<String>,
    /// Weather file (relative to root), e.g. Weather/Bodennebel.owt; `natural` (or none) is
    /// the physical weather model, `cycle` the weather cycle.
    #[arg(long)]
    pub weather: Option<String>,
    /// The real world (OpenWeather, the player's own key in `~/.depot`): the weather of
    /// `--real-place` follows the real one, every few minutes.
    #[arg(long)]
    pub real_weather: bool,
    /// The real world: the clock follows the local date and time of `--real-place`.
    #[arg(long)]
    pub real_time: bool,
    /// The real world's place, `lat,lon`.
    #[arg(long, allow_hyphen_values = true)]
    pub real_place: Option<String>,
    /// What the player calls the real world's place.
    #[arg(long)]
    pub real_place_name: Option<String>,
    /// The place's offset from UTC in seconds, when the launcher already knows it.
    #[arg(long, allow_hyphen_values = true)]
    pub real_place_offset: Option<i32>,
    /// Passengers at bus stops (window and offscreen).
    #[arg(long)]
    pub passengers: bool,
    /// Start with this many passengers already seated in the player's bus.
    #[arg(long, default_value_t = 0)]
    pub riders: usize,
    /// Personnel file of the driver (e.g. Drivers/OMSI-Fan.odr): the run is added to it.
    #[arg(long)]
    pub driver: Option<String>,
    /// Offscreen: click the cockpit at this pixel (x,y of the rendered image) and report
    /// which switch was hit.
    #[arg(long)]
    pub click: Option<String>,
    /// Offscreen: turn the head (or swing the outside camera) by yaw,pitch degrees.
    #[arg(long)]
    pub look: Option<String>,
    /// How dirty the bus starts (0..1); it keeps collecting dirt as it drives.
    #[arg(long)]
    pub dirt: Option<f32>,
    /// Fill the tank before the run starts (the depot's fuel pump).
    #[arg(long)]
    pub refuel: bool,
    /// Run the bus through the wash before the run starts.
    #[arg(long)]
    pub wash: bool,
    /// Have the workshop repair the bus before the run starts.
    #[arg(long)]
    pub repair: bool,
    /// Spawn the player vehicle here instead of the entry point: x,y,heading[,z] (z: the
    /// road's height, when it lies above the ground).
    #[arg(long)]
    pub spawn: Option<String>,
    /// Open the window on the monitor that holds this desktop point (x,y in pixels; the
    /// launcher passes a point of its own window). Default: the primary monitor.
    #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
    pub monitor_at: Option<String>,
    /// Start without the menu (the command line defines everything).
    #[arg(long)]
    pub no_menu: bool,
    /// Situation file (.osn): map, date/time, weather, the player's vehicle and its tour.
    #[arg(long)]
    pub situation: Option<String>,
    /// Write the state after --drive to this .osn file (offscreen runs only; the window has no key for it).
    #[arg(long)]
    pub save_situation: Option<PathBuf>,
    /// Offscreen: put the camera behind AI car with this id (from OMSI_DEBUG_TRAFFIC logs),
    /// or "auto" = the first car that overtakes (then --snapshots are seconds after that).
    #[arg(long)]
    pub follow: Option<String>,
    /// Offscreen: also save images at these seconds of the --drive run (out_<t>.png).
    #[arg(long)]
    pub snapshots: Option<String>,
    /// Day of year override (set by --situation).
    #[arg(long, hide = true)]
    pub day_of_year: Option<i32>,
    /// The launcher's bus preview, drawn for it with no window (see `showroom`).
    #[arg(long, hide = true)]
    pub preview_helper: bool,
    /// The program that started the launcher (`depot-launcher`): the launcher ends with it.
    #[arg(long, hide = true)]
    pub parent_pid: Option<u32>,
    /// Vehicle state snapshot applied after spawning (set by --situation): name=value pairs.
    #[arg(skip)]
    pub situation_vars: Vec<(String, f32)>,
    #[arg(skip)]
    pub situation_strvars: Vec<(String, String)>,
    /// The saved bus odometer, applied after spawning so initialization cannot replace it.
    #[arg(skip)]
    pub situation_odometer_km: Option<f64>,
    /// The saved script textures' files without `_<n>.dds` (`<situation>.osn_<vehicle>`),
    /// drawn back into the bus after spawning (`situation::restore_script_textures`).
    #[arg(skip)]
    pub situation_script_textures: Option<std::path::PathBuf>,
    /// The passengers the bus carried when the situation was saved (`situation::load_riders`),
    /// seated again once the people exist.
    #[arg(skip)]
    pub situation_riders: Vec<crate::core::situation::SavedRider>,
    /// Saved ordinal in the current timetable trip; absent in older situations.
    #[arg(skip)]
    pub situation_next_stop: Option<usize>,
    /// How the coupled parts (an articulated bus's rear sections) stood against the bus when
    /// it was saved: each part's heading less the bus's (degrees, from the front), set by
    /// --situation and put back after spawning (`VehicleInstance::bend_trailers`).
    #[arg(skip)]
    pub situation_trailers: Vec<f64>,
    /// The situation's further vehicles (besides the one driven): each stands where it was
    /// saved with its variables.
    #[arg(skip)]
    pub situation_others: Vec<SituationOther>,
    /// The trip of the duty the bus was placed at (`duty_start::place_on_duty`).
    #[arg(skip)]
    pub duty_trip: Option<usize>,
    /// The stop of that trip the duty starts at (a first stop no road leads to is skipped).
    #[arg(skip)]
    pub duty_first_stop: usize,
    /// The duty's first trip was hours away at the start time: the clock was moved on to
    /// shortly before the bus has to set off (what the HUD says at the start).
    #[arg(skip)]
    pub clock_moved: Option<String>,
    /// With a duty: start at the entry point nearest to its first stop by road (the
    /// launcher's "Automatic") instead of `--entry`.
    #[arg(long)]
    pub auto_entry: bool,
    /// With a duty: the clock stays at `--time` however late its first trip leaves (the
    /// launcher's start at the real time).
    #[arg(long)]
    pub keep_time: bool,
    /// OMSI's tutorial 1..4 (its situation, and its pages beside the picture).
    #[arg(long)]
    pub tutorial: Option<usize>,
    /// Player's line and tour from the timetable (needs --schedule), e.g. --line 76 --tour 1.
    #[arg(long)]
    pub line: Option<String>,
    #[arg(long)]
    pub tour: Option<String>,
    /// The trip of the tour to start with, as OMSI's timetable dialog picks it: its
    /// departure time (HH:MM) or its place in the tour (1 = the first). Without it the duty
    /// starts with the trip under way at --time, else the next to leave.
    #[arg(long)]
    pub trip: Option<String>,
    /// With --trip: drive on with the rest of the tour after that trip instead of ending the
    /// duty at its terminus.
    #[arg(long)]
    pub whole_tour: bool,
    /// Write the player's vehicle (with --bus and --paint) as a binary glTF file for the
    /// launcher's 3D preview, and quit.
    #[arg(long)]
    pub export_glb: Option<PathBuf>,
    /// Enhanced graphics for this run, as the settings' `graphics=enhanced`: the physically based renderer
    /// (high-range lighting with GGX reflections, a computed sky, soft sun shadows,
    /// automatic exposure, a glow around real highlights and the PBR Neutral tone curve).
    #[arg(long)]
    pub enhanced: bool,
    /// Enhanced+ graphics were removed: the argument is still taken, so that an old shortcut
    /// starts the game, and ignored with a line in the log.
    #[arg(long, hide = true)]
    pub enhanced_plus: bool,
    /// Open the launcher (the default when the program is started without arguments).
    #[arg(long)]
    pub launcher: bool,
    /// Skip the launcher and show the in-game start menu instead.
    #[arg(long)]
    pub menu: bool,
    /// Developer mode, for this run only (docs/DEVELOPER_MODE.md): the game's developer
    /// tools exist, and the launcher started with it hands it to the games it starts.
    /// Nothing else switches them on - no setting, no `env.txt`, no variable - and nothing
    /// of them exists without it, so the option is not listed in `--help` either.
    #[arg(long, hide = true)]
    pub dev: bool,
    /// A mod or map archive (.zip) read in place as a content root, without unpacking it;
    /// may be given several times. `OMSI_CONTENT_ZIP` (separated like PATH) does the same.
    #[arg(long = "content-zip")]
    pub content_zip: Vec<PathBuf>,
}

pub(crate) fn parse_time(s: &str) -> f64 {
    let mut it = s.split(':');
    let h: f64 = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(9.0);
    let m: f64 = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0.0);
    let sec: f64 = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0.0);
    h * 3600.0 + m * 60.0 + sec
}

pub(crate) fn parse_cam(s: &str) -> Result<Camera> {
    let v: Vec<f32> = s
        .split(',')
        .map(|x| x.trim().parse::<f32>())
        .collect::<Result<_, _>>()?;
    // (a sixth number is the field of view)
    if v.len() != 5 && v.len() != 6 {
        return Err(anyhow!("--cam needs x,y,z,yaw,pitch[,fov]"));
    }
    Ok(Camera {
        position: DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64),
        yaw: v[3],
        pitch: v[4],
        roll: 0.0,
        fov_deg: v.get(5).copied().unwrap_or(60.0),
        near: 0.1,
        far: 6000.0,
    })
}

/// `--triggers a,b@2.5,c@4`: trigger names with an optional time in seconds.
pub(crate) fn parse_triggers(args: &Args) -> Vec<(String, f32)> {
    args.triggers
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| match s.split_once('@') {
            Some((n, t)) => (n.trim().to_string(), t.trim().parse().unwrap_or(0.0)),
            None => (s.trim().to_string(), 0.0),
        })
        .collect()
}

impl Args {
    pub fn is_resuming(&self) -> bool {
        self.situation.is_some()
            || self.situation_odometer_km.is_some()
            || !self.situation_vars.is_empty()
            || !self.situation_strvars.is_empty()
    }
}

/// A vehicle of a situation that is not the one driven.
#[derive(Debug, Clone, Default)]
pub struct SituationOther {
    pub bus: String,
    /// x,y,heading,z as `--spawn` takes it
    pub spawn: String,
    pub hof: Option<String>,
    pub paint: Option<String>,
    pub vars: Vec<(String, f32)>,
    pub strvars: Vec<(String, String)>,
    pub odometer_km: Option<f64>,
    pub script_textures: Option<std::path::PathBuf>,
    /// Its coupled parts' headings less its own (see `Args::situation_trailers`).
    pub trailers: Vec<f64>,
}
