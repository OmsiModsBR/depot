//! Reading and writing a situation: the `.osn` file and its riders and script textures, the
//! headers of a found bus, and building a situation from the running world. The rules are in
//! `domain/situation.rs`.

use super::super::domain::situation::*;
use crate::core::cli::Args;
use crate::gameplay::player::Player;
use crate::world::scene::{self, World};
use anyhow::{anyhow, Result};
use omsi_render::Camera;
use std::path::{Path, PathBuf};

/// The depot file of a vehicle for this map: `--hof`, else the hof named by the map's
/// `[aigroup_depot]`, else the first .hof next to the .bus file.
pub(crate) fn find_hof(
    args: &Args,
    world: &World,
    vt: &omsi_sim::VehicleType,
) -> Option<std::sync::Arc<omsi_vehicle::Hof>> {
    let dir = vt.def.dir();
    let mut names: Vec<String> = Vec::new();
    if let Some(h) = &args.hof {
        names.push(h.clone());
    }
    names.extend(world.ailists.groups.iter().filter_map(|g| g.hof.clone()));
    // every wanted name in order: the bus's own depot files first (by file name, then by
    // the [name] inside), then the map's depot as another vehicle folder has it (a mod bus
    // brings only the depot of its own map: see `omsi_vehicle::hof::depot_anywhere`), and
    // only then a bus file of a similar name: an exact file installed anywhere wins (#46)
    for n in &names {
        if let Some(h) = omsi_vehicle::hof::depot_in(dir, n) {
            log::info!("using depot file {} (name {n})", h.path.display());
            return Some(std::sync::Arc::new(h));
        }
    }
    for n in &names {
        if let Some(h) = omsi_vehicle::hof::depot_anywhere(n) {
            log::info!(
                "{} has no depot file '{n}'; using {}",
                dir.display(),
                h.path.display()
            );
            return Some(std::sync::Arc::new(h));
        }
    }
    // the bus's own depot of the same place under another name (its Spandau 2019 where the
    // map's buses use Spandau 1986: its displays know its own codes and pictures, #896), only
    // when the map's exact depot is installed nowhere
    let wanted: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
    if let Some(h) = omsi_vehicle::hof::depot_like(dir, &wanted) {
        log::info!(
            "using depot file {} (the bus's own of {wanted:?})",
            h.path.display()
        );
        return Some(std::sync::Arc::new(h));
    }
    // a map without a depot of its own: the bus's depot named like the map (#896)
    let folder = world
        .map_dir
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hints = [
        world.global.name.as_str(),
        world.global.friendly_name.as_str(),
        folder.as_str(),
    ];
    if let Some(h) = omsi_vehicle::hof::depot_like(dir, &hints) {
        log::info!("using depot file {} (named like the map)", h.path.display());
        return Some(std::sync::Arc::new(h));
    }
    let p = omsi_vehicle::hof::depot_files(dir).into_iter().next()?;
    log::info!("using depot file {}", p.display());
    omsi_vehicle::Hof::load(&p).ok().map(std::sync::Arc::new)
}

/// Fill the arguments from a situation file (`.osn`): the original's saved game state.
pub(crate) fn apply_situation(args: &mut Args) -> Result<()> {
    let Some(rel) = args.situation.clone() else {
        return Ok(());
    };
    // (an absolute path is the file itself: a situation saved elsewhere, a test's)
    let path = if Path::new(&rel).is_absolute() {
        PathBuf::from(&rel)
    } else {
        omsi_cfg::resolve_path(&args.root, &rel)
    };
    let sit = omsi_content::Situation::load(&path)
        .map_err(|e| anyhow!("loading {}: {e}", path.display()))?;
    log::info!(
        "situation \"{}\": map {} time {:?} vehicles {}",
        sit.name,
        sit.map,
        sit.time,
        sit.vehicles.len()
    );
    apply_situation_parsed(&sit, args);
    Ok(())
}

/// The command line that starts the game again on the situation `file`, for a session
/// running with `args`: the launcher's own for a saved situation
/// (`omsi_launcher_lib::situation_args`), with this session's driver, traffic and people,
/// so a situation loaded from the game comes back as one continued from the launcher does.
/// Built by hand before, it left the traffic and the people out, and the passengers saved
/// with the situation were not seated again. `duty_typed`: the duty typed by itself goes on
/// being typed (`--autostart` with a situation).
pub fn reload_args(args: &Args, file: &Path, duty_typed: bool) -> Vec<String> {
    let mut a = omsi_launcher_lib::situation_args(&omsi_launcher_lib::SituationStart {
        root: &args.root,
        situation: &file.to_string_lossy(),
        driver: args.driver.as_deref(),
        traffic: args.traffic,
        passengers: args.passengers,
    });
    if duty_typed {
        a.push("--autostart".into());
    }
    // (on the screen the game was started on, and with its log level, as the launcher
    // starts it; one token each: a value starting with a minus sign is no option)
    if let Some(m) = args.monitor_at.as_deref().filter(|m| !m.trim().is_empty()) {
        a.push(format!("--monitor-at={}", m.trim()));
    }
    if let Some(l) = args.log_level.as_deref().filter(|l| !l.trim().is_empty()) {
        a.push(format!("--log-level={}", l.trim()));
    }
    a
}

/// Write the `[scripttexture]` images of the situation's vehicles (in the order
/// `build_situation` wrote them) next to `osn`, as OMSI does: what the displays show
/// (destination signs, the IBIS, the ticket printer) is drawn by the scripts only when
/// something changes, so the variables alone bring them back empty (#34). The images of an
/// earlier save under the same name go first: a later bus does not get another's. The
/// number of images written.
pub fn save_script_textures(osn: &Path, vehicles: &[&omsi_sim::VehicleInstance]) -> usize {
    // (each vehicle's coupled parts are written after it, and counted)
    let vehicles: Vec<Option<&omsi_sim::VehicleInstance>> = vehicles
        .iter()
        .flat_map(|v| std::iter::once(Some(*v)).chain(v.trailers.iter().map(|_| None)))
        .collect();
    if let (Some(dir), Some(name)) = (
        osn.parent(),
        osn.file_name().map(|n| n.to_string_lossy().into_owned()),
    ) {
        let stale = |f: &str| {
            f.strip_prefix(name.as_str())
                .and_then(|r| r.strip_prefix('_'))
                .and_then(|r| r.strip_suffix(".dds"))
                .and_then(|r| r.split_once('_'))
                .is_some_and(|(a, b)| {
                    [a, b]
                        .iter()
                        .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                })
        };
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if stale(&e.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let mut written = 0;
    for (v, vehicle) in vehicles.iter().enumerate() {
        let (Some(vehicle), Some(prefix)) = (vehicle, script_texture_prefix(osn, v)) else {
            continue;
        };
        for (i, st) in vehicle.host.script_textures.iter().enumerate() {
            let file = script_texture_file(&prefix, i);
            let dds = omsi_texture::dds::encode_a8r8g8b8(st.width, st.height, st.shown());
            match std::fs::write(&file, dds) {
                Ok(()) => written += 1,
                Err(e) => log::warn!("situation: script texture {}: {e}", file.display()),
            }
        }
    }
    written
}

/// Draw a vehicle's saved `[scripttexture]` images back into it, as OMSI loads them: each
/// file there takes its texture's place at the file's own size (`ScriptTexture::load`); a
/// texture without a file stays as the scripts left it, and a file that cannot be read
/// leaves it empty, with a line in the log. The number restored.
pub fn restore_script_textures(vehicle: &mut omsi_sim::VehicleInstance, prefix: &Path) -> usize {
    let mut restored = 0;
    for (i, st) in vehicle.host.script_textures.iter_mut().enumerate() {
        let file = script_texture_file(prefix, i);
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        match omsi_texture::dds::decode(&bytes) {
            Ok(img)
                if img.width <= omsi_sim::scripttex::MAX_SCRIPT_TEXTURE_SIDE
                    && img.height <= omsi_sim::scripttex::MAX_SCRIPT_TEXTURE_SIDE =>
            {
                st.load(img.width, img.height, &img.rgba);
                restored += 1;
            }
            Ok(img) => {
                log::warn!(
                    "situation: script texture {} is {}x{}, above {}; left empty",
                    file.display(),
                    img.width,
                    img.height,
                    omsi_sim::scripttex::MAX_SCRIPT_TEXTURE_SIDE
                );
                st.clear();
            }
            Err(e) => {
                log::warn!(
                    "situation: script texture {} could not be read ({e}); left empty",
                    file.display()
                );
                st.clear();
            }
        }
    }
    restored
}

/// FNV-1a of the situation file's bytes (0 for one that cannot be read): the `.riders` file
/// belongs to exactly the `.osn` it was written beside. Another game saving over the `.osn`
/// (OMSI 2, openOMSI) changes it, and the passengers of the older save are then not seated
/// into a different trip.
fn osn_fingerprint(osn: &Path) -> u64 {
    let Ok(bytes) = std::fs::read(osn) else {
        return 0;
    };
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Write the riders next to `osn`, or remove an older file of that name when nobody rides
/// (a later save under the same name must not bring back the passengers of an earlier one).
/// The number written.
pub fn save_riders(osn: &Path, riders: &[SavedRider]) -> usize {
    let Some(file) = riders_file(osn) else {
        return 0;
    };
    if riders.is_empty() {
        let _ = std::fs::remove_file(&file);
        return 0;
    }
    let mut t = format!("{RIDERS_HEADER} {:016x}\n", osn_fingerprint(osn));
    for r in riders.iter().take(MAX_RIDERS) {
        let seat = r.seat.map_or("none".to_string(), |k| k.to_string());
        t.push_str(&format!(
            "seat={seat}\tleft_km={}\trandom={}",
            r.left_km, r.request_random
        ));
        if let Some(d) = &r.dest {
            t.push_str(&format!("\tdest={}", escape(d)));
        }
        if let Some(a) = &r.alt {
            t.push_str(&format!("\talt={}", escape(a)));
        }
        if r.alt_seen {
            t.push_str("\talt_seen=1");
        }
        if r.alt_m != 0.0 {
            t.push_str(&format!("\talt_m={}", r.alt_m));
        }
        t.push('\n');
    }
    // (written whole under another name, then renamed over: a crash while saving, the very
    // case this is for, leaves the old file or the new one, never half of one)
    let tmp = file.with_extension("riders.tmp");
    let done = write_synced(&tmp, t.as_bytes()).and_then(|()| std::fs::rename(&tmp, &file));
    match done {
        Ok(()) => riders.len().min(MAX_RIDERS),
        Err(e) => {
            log::warn!("situation: riders {}: {e}", file.display());
            // (an older roster must not stay beside the new situation)
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_file(&file);
            0
        }
    }
}

/// Write `bytes` to `path` and flush them to the disk before returning, so a rename of it
/// over an older file never leaves an empty or half-written one after a crash.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// The riders saved next to `osn`: none without a file; a file that cannot be read, from a
/// newer format or damaged in places keeps what it can and says so in the log.
pub fn load_riders(osn: &Path) -> Vec<SavedRider> {
    let Some(file) = riders_file(osn) else {
        return Vec::new();
    };
    let Ok(meta) = std::fs::metadata(&file) else {
        return Vec::new();
    };
    if meta.len() > MAX_RIDERS_FILE {
        log::warn!("situation: riders {} is too large; ignored", file.display());
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(&file) else {
        log::warn!(
            "situation: riders {} could not be read; ignored",
            file.display()
        );
        return Vec::new();
    };
    let mut lines = text.lines();
    let want = format!("{RIDERS_HEADER} {:016x}", osn_fingerprint(osn));
    match lines.next().map(str::trim) {
        Some(h) if h == want => {}
        Some(h) if h.starts_with(RIDERS_HEADER) => {
            log::warn!(
                "situation: riders {} belongs to an earlier save of this situation; ignored",
                file.display()
            );
            return Vec::new();
        }
        _ => {
            log::warn!(
                "situation: riders {} is of another format; ignored",
                file.display()
            );
            return Vec::new();
        }
    }
    let mut out = Vec::new();
    for (n, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if out.len() >= MAX_RIDERS {
            break;
        }
        let mut r = SavedRider::default();
        let mut seat = false;
        for kv in line.split('\t') {
            let Some((k, v)) = kv.split_once('=') else {
                continue;
            };
            match k {
                "seat" if v == "none" => {
                    r.seat = None;
                    seat = true;
                }
                "seat" => {
                    if let Ok(x) = v.parse() {
                        r.seat = Some(x);
                        seat = true;
                    }
                }
                "left_km" => {
                    r.left_km = v
                        .parse()
                        .ok()
                        .filter(|x: &f32| x.is_finite())
                        .unwrap_or(0.0)
                        .clamp(0.0, MAX_RIDE_KM)
                }
                "random" => {
                    r.request_random = v
                        .parse()
                        .ok()
                        .filter(|x: &f64| x.is_finite())
                        .unwrap_or(0.5)
                }
                "dest" => r.dest = Some(unescape(v)),
                "alt" => r.alt = Some(unescape(v)),
                "alt_seen" => r.alt_seen = v == "1",
                "alt_m" => {
                    r.alt_m = v
                        .parse()
                        .ok()
                        .filter(|x: &f32| x.is_finite())
                        .unwrap_or(0.0)
                        .clamp(0.0, MAX_ALT_M)
                }
                _ => {}
            }
        }
        if seat {
            out.push(r);
        } else {
            log::warn!(
                "situation: riders {} line {}: no place; skipped",
                file.display(),
                n + 2
            );
        }
    }
    out
}

/// Build a `.osn` situation from the running world: map, clock, weather and every vehicle
/// with its script variables (the player's marked as `[ismyVehicle]`). Like OMSI, only
/// the vehicles the player placed are written - never the AI traffic, which a loaded
/// situation brings back by itself (every stock situation holds exactly one vehicle; the
/// AI cars within 900 m written before came back in OMSI as placed, standing vehicles).
pub(crate) fn build_situation(
    args: &Args,
    world: &scene::World,
    clock: &omsi_sim::SimClock,
    weather: Option<&str>,
    player: Option<&Player>,
    placed: &[Player],
    camera: &Camera,
    duty: Option<&crate::gameplay::schedule::PlayerDuty>,
    name: &str,
) -> omsi_content::situation::Situation {
    use omsi_content::situation::{Situation, SituationVehicle};
    let rel = |p: &std::path::Path| -> String {
        p.strip_prefix(&args.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('/', "\\")
    };
    // the body's rotation as OMSI writes it: a quaternion (x, y, z, w) about the up axis,
    // then three more numbers (zero for a standing vehicle)
    let orientation = |heading: f64| {
        let h = heading.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos(), 0.0, 0.0, 0.0, 0.0, 0.0]
    };
    // the tile and the place in it: x, height, y (a height under the world - the vehicle
    // fell through an unloaded tile - is not saved: the ground of the place is, #33)
    let place = |p: glam::DVec3| {
        let (tile, (lx, ly)) = omsi_map::world_to_tile_local(p.x, p.y);
        let z = if plausible_height(p.z) {
            p.z
        } else {
            world.ground_height(p.x, p.y).unwrap_or(0.0)
        };
        (tile, [lx, z, ly])
    };
    let vehicle_record = |v: &omsi_sim::VehicleInstance, mine: bool| -> SituationVehicle {
        let (tile, pos) = place(v.position);
        let orientation = orientation(v.heading);
        let vars: Vec<(String, f64)> =
            v.ty.program
                .var_names
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    (
                        n.clone(),
                        v.state.vars.get(i).copied().unwrap_or(0.0) as f64,
                    )
                })
                .collect();
        let string_vars: Vec<(String, String)> =
            v.ty.program
                .str_var_names
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    (
                        n.clone(),
                        v.state.str_vars.get(i).cloned().unwrap_or_default(),
                    )
                })
                .collect();
        SituationVehicle {
            file: rel(&v.ty.def.path),
            pos,
            orientation,
            tile,
            odometer_km: v.odometer_km(),
            paint: v
                .host
                .hof
                .as_ref()
                .map(|h| h.name.clone())
                .unwrap_or_default(),
            coupled_with: None,
            is_my_vehicle: mine,
            vars,
            string_vars,
            timetable: Vec::new(),
        }
    };
    // the parts coupled behind a vehicle (an articulated bus's rear sections), each where it
    // stands and turned as it is, after the vehicle and coupled to the one before it
    // (`[coupledWith]` -1): loaded, the bus comes back bent as it was left. They keep no
    // variables of their own (the vehicle's scripts work them).
    let trailer_records = |v: &omsi_sim::VehicleInstance| -> Vec<SituationVehicle> {
        v.trailers
            .iter()
            .map(|t| {
                let (tile, pos) = place(t.position);
                SituationVehicle {
                    file: rel(&t.ty.def.path),
                    pos,
                    orientation: orientation(t.body_heading()),
                    tile,
                    odometer_km: v.odometer_km(),
                    paint: v
                        .host
                        .hof
                        .as_ref()
                        .map(|h| h.name.clone())
                        .unwrap_or_default(),
                    coupled_with: Some(-1),
                    ..Default::default()
                }
            })
            .collect()
    };
    let mut vehicles = Vec::new();
    let mut my = -1;
    if let Some(p) = player {
        my = 0;
        let mut rec = vehicle_record(&p.vehicle, true);
        // the duty: line, tour, the trip under way and its next stop (OMSI writes two more
        // numbers whose meaning is not settled; they are left at 0 and not read back)
        if let Some(d) = duty {
            rec.timetable = vec![
                d.line.clone(),
                d.tour.clone(),
                (d.first_trip + d.trip_index).to_string(),
                d.next_stop.to_string(),
                "0".into(),
                "0".into(),
            ];
        }
        vehicles.push(rec);
        vehicles.extend(trailer_records(&p.vehicle));
    }
    // and the vehicles placed besides it, standing where they are (only the driven one was
    // written: a session continued with the last one alone, #139)
    for q in placed {
        vehicles.push(vehicle_record(&q.vehicle, false));
        vehicles.extend(trailer_records(&q.vehicle));
    }
    let (cam_tile, cam_local) = omsi_map::world_to_tile_local(camera.position.x, camera.position.y);
    Situation {
        path: Default::default(),
        name: name.to_string(),
        description: format!(
            "Saved by Project Depot at {:02}:{:02}",
            (clock.time / 3600.0) as i32,
            ((clock.time % 3600.0) / 60.0) as i32
        ),
        map: rel(&world.global.path),
        weather: weather.map(|w| w.to_string()),
        time: (
            clock.year,
            clock.day_of_year,
            (clock.time / 3600.0) as i32,
            ((clock.time % 3600.0) / 60.0) as i32,
            (clock.time % 60.0) as f64,
        ),
        // the map camera is written in the centre tile's frame
        center_tile: cam_tile,
        map_cam: vec![
            cam_local.0,
            camera.position.z,
            cam_local.1,
            camera.yaw as f64,
            camera.pitch as f64,
            25.0,
        ],
        ego_pos: vec![10.0, 0.0, 10.0, 0.0, 0.0],
        timetable_active: args.schedule,
        my_vehicle: my,
        view: 0,
        vehicles,
    }
}

/// The key `Inputs/keyboard.cfg` gives `ticket_give`, as the key names file spells it.
pub(crate) fn ticket_key_name(root: &Path, bindings: &[omsi_content::KeyBinding]) -> String {
    let Some(b) = bindings
        .iter()
        .find(|b| b.action.eq_ignore_ascii_case("ticket_give"))
    else {
        return "T".into();
    };
    let names =
        omsi_content::input::load_key_names(&root.join("Inputs/ENG.kyb")).unwrap_or_default();
    let key = names
        .iter()
        .find(|(c, _)| *c == b.scan_code)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| format!("key {}", b.scan_code));
    let mut out = String::new();
    for (bit, name) in [
        (omsi_content::input::KEY_SHIFT, "Shift+"),
        (omsi_content::input::KEY_CTRL, "Ctrl+"),
        (omsi_content::input::KEY_ALT, "Alt+"),
    ] {
        if b.modifier & bit != 0 {
            out.push_str(name);
        }
    }
    out + &key
}

pub fn apply_situation_parsed(sit: &omsi_content::situation::Situation, args: &mut Args) {
    args.situation_odometer_km = None;
    args.situation_script_textures = None;
    args.situation_riders = Vec::new();
    args.map = sit.map.replace('\\', "/");
    // A map from an archive was saved as its whole path (`\Users\…\Archives\x.zip\Maps\
    // Novi Sad\global.cfg`), which then went after the root and the game closed at once:
    // from its `maps/` folder on, as every map is named.
    args.map = content_relative(&args.map, "maps");
    args.date = Some(format!("{}-01-01", sit.time.0));
    args.day_of_year = Some(sit.time.1);
    args.time = format!("{:02}:{:02}:{}", sit.time.2, sit.time.3, sit.time.4 as i32);
    if let Some(w) = &sit.weather {
        args.weather = Some(w.clone());
    }
    args.schedule = true;
    args.no_menu = true;
    // the player's vehicle: [ismyVehicle] or [myvehicle] index
    let mine = sit
        .vehicles
        .iter()
        .position(|v| v.is_my_vehicle)
        .or_else(|| {
            sit.vehicles
                .get(sit.my_vehicle.max(0) as usize)
                .map(|_| sit.my_vehicle as usize)
        });
    // Older openOMSI wrote ordinal ids here, not mileage: 1 for the player, then 2+k
    // for placed buses (or 2+k alone without a player). Recognize the complete old
    // writer's pattern, including its description, so genuine OMSI starts at 8..10 km
    // survive and even the tenth legacy bus does not acquire a 10 km reading.
    let legacy_odometer_ids = sit.description.starts_with("Saved by the openOMSI at ")
        && sit
            .vehicles
            .iter()
            .enumerate()
            .all(|(i, v)| v.odometer_km == (i + if mine == Some(0) { 1 } else { 2 }) as f64);
    // the map's tile grid first: a position is a tile and a place in it, and a
    // `[worldcoordinates]` map's tiles are ~372 m and scaled onto the grid
    let global_path = omsi_cfg::resolve_path(&args.root, &args.map);
    match omsi_map::GlobalCfg::load(&global_path) {
        Ok(g) => omsi_map::configure_grid(&g),
        Err(e) => log::warn!("situation: map {}: {e}", global_path.display()),
    }
    if let Some(i) = mine {
        let v = &sit.vehicles[i];
        args.bus = Some(content_relative(&v.file.replace('\\', "/"), "vehicles"));
        // tile-local x, height, y, then the body's rotation as a Direct3D quaternion
        // (x, y, z, w; y is up): a bus standing level has (0, sin a/2, 0, cos a/2) with a
        // its heading. "Linie 5" (0, 0.976, 0, -0.219) is 205.3 degrees, along the road
        // there; reading the pair as sin/cos of the heading itself turned it by half.
        let (x, y) = omsi_map::tile_local_to_world(v.tile.0, v.tile.1, v.pos[0], v.pos[2]);
        let heading = situation_heading(&v.orientation);
        // (with its height: a bus saved on a bridge stays on it)
        args.spawn = Some(spawn_arg(x, y, heading, v.pos[1]));
        if !v.paint.trim().is_empty() {
            args.hof = Some(v.paint.clone());
        }
        args.situation_next_stop = None;
        if v.timetable.len() >= 2 {
            args.line = Some(v.timetable[0].clone());
            args.tour = Some(v.timetable[1].clone());
            args.situation_next_stop = v.timetable.get(3).and_then(|s| s.trim().parse().ok());
            // the third value is the trip of the tour under way (0 = the first); the duty
            // goes on from there with the rest of the tour, as it was driven (taken as a
            // picked trip, it was the whole duty, and the next save wrote it as trip 0 of
            // a one-trip duty: the game after that started at the tour's first trip, #653)
            if let Some(t) = v
                .timetable
                .get(2)
                .and_then(|t| t.trim().parse::<usize>().ok())
            {
                args.trip = Some((t + 1).to_string());
                args.whole_tour = true;
            }
        }
        args.situation_vars = v.vars.iter().map(|(n, x)| (n.clone(), *x as f32)).collect();
        args.situation_odometer_km = saved_odometer_km(v, legacy_odometer_ids);
        // the livery it was driven in: the scheme's index is the `Colorscheme` variable (the
        // bus came back in its default paint - the variable alone repaints nothing)
        if let Some((_, c)) = v
            .vars
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("Colorscheme"))
            .filter(|(_, c)| *c >= 0.0)
        {
            args.paint = Some(format!("{}", *c as i64));
        }
        args.situation_strvars = v.string_vars.clone();
        args.situation_script_textures = script_texture_prefix(&sit.path, i);
        // (the passengers it carried: a situation read from a file only)
        if !sit.path.as_os_str().is_empty() {
            args.situation_riders = load_riders(&sit.path);
        }
        args.situation_trailers = coupled_bends(&sit.vehicles, i);
        log::info!(
            "situation: player {} at {:?} line {:?} tour {:?} hof {:?}, {} vars",
            v.file,
            args.spawn,
            args.line,
            args.tour,
            args.hof,
            v.vars.len()
        );
    } else {
        log::warn!("situation: no player vehicle found");
    }
    // the vehicles placed besides the one driven: they stand where they were saved, in the
    // state their variables say (lights, doors, the engine), as OMSI loads them
    args.situation_others = sit
        .vehicles
        .iter()
        .enumerate()
        .filter(|(i, v)| Some(*i) != mine && v.coupled_with.is_none())
        .map(|(i, v)| {
            let (x, y) = omsi_map::tile_local_to_world(v.tile.0, v.tile.1, v.pos[0], v.pos[2]);
            let paint = v
                .vars
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("Colorscheme"))
                .filter(|(_, c)| *c >= 0.0)
                .map(|(_, c)| format!("{}", *c as i64));
            crate::core::cli::SituationOther {
                bus: content_relative(&v.file.replace('\\', "/"), "vehicles"),
                spawn: spawn_arg(x, y, situation_heading(&v.orientation), v.pos[1]),
                hof: Some(v.paint.clone()).filter(|p| !p.trim().is_empty()),
                paint,
                vars: v.vars.iter().map(|(n, x)| (n.clone(), *x as f32)).collect(),
                strvars: v.string_vars.clone(),
                odometer_km: saved_odometer_km(v, legacy_odometer_ids),
                script_textures: script_texture_prefix(&sit.path, i),
                trailers: coupled_bends(&sit.vehicles, i),
            }
        })
        .collect();
    if !args.situation_others.is_empty() {
        log::info!(
            "situation: {} more vehicle(s) placed",
            args.situation_others.len()
        );
    }
}
