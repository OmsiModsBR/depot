//! The objects of the running game the inspector can look at, and the reading of one:
//! the player's vehicle, the vehicles placed, the AI traffic's and the scenery objects with
//! scripts. The readings change nothing; the one write is a command's (`apply_to_vehicle`,
//! `apply_to_scenery`), which the game makes at the start of a frame.

use super::super::domain::edit::Outcome;
use super::super::domain::inspect::{
    order_targets, scenery_key, Reading, Sample, Target, TargetInfo,
};
use super::super::domain::physics::{PhysicsReading, TyreReading, WheelReading};
use super::super::domain::world::{ahead_m, DutyReading, LaneReading, WorldReading};
use super::super::interface::output::App;
use glam::DVec3;
use omsi_devtools_proto::{Command, VarValue};
use std::sync::Arc;

/// The most objects of one kind the list offers (the nearest ones).
const MOST_OF_A_KIND: usize = 60;
/// How far from the camera a scenery object is still listed, in metres.
const SCENERY_REACH_M: f64 = 400.0;

/// How far from an object a street lane still counts as its nearest, in metres.
const LANE_REACH_M: f64 = 60.0;
/// How far ahead, and how far to either side of its line of travel, a vehicle looks for
/// the one in front of it on the World page, in metres.
const AHEAD_REACH_M: f64 = 150.0;
const AHEAD_HALF_WIDTH_M: f64 = 2.0;

/// A vehicle's name for the list: its folder and its file.
fn vehicle_name(v: &omsi_sim::VehicleInstance) -> String {
    file_name(&v.ty.def.path)
}

/// The last folder and the file of `path`.
fn file_name(path: &std::path::Path) -> String {
    let file = path.file_name().map(|f| f.to_string_lossy().to_string());
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|f| f.to_string_lossy().to_string());
    match (folder, file) {
        (Some(folder), Some(file)) => format!("{folder}/{file}"),
        (None, Some(file)) => file,
        _ => String::new(),
    }
}

/// Read a vehicle's variables into `sample` at the run's time `now`.
pub fn read_vehicle(v: &omsi_sim::VehicleInstance, sample: &mut Sample, now: f64) {
    let program = &v.ty.program;
    let reading = Reading {
        // (the type's slot: the same after a reload, whose variables are the same ones)
        program: program as *const omsi_sim::ProgramSlot as usize,
        names: &program.var_names,
        values: &v.state.vars,
        str_names: &program.str_var_names,
        str_values: &v.state.str_vars,
    };
    // (the variables the engine adds past the scripts' own have their names with the vehicle)
    sample.take(&reading, now, |i| {
        v.var_name(i)
            .map(str::to_string)
            .unwrap_or_else(|| format!("#{i}"))
    });
}

/// A whole turn folded into -180..180 degrees.
fn wrap_deg(a: f64) -> f64 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// A vehicle's motion as the physics left it after the last frame, copied. Reads only.
pub fn read_physics(v: &omsi_sim::VehicleInstance) -> PhysicsReading {
    let motion = v.motion();
    let controls = v.controls();
    let rigid = v.rigid();
    let wheels = motion
        .wheels
        .iter()
        .enumerate()
        .map(|(a, axle)| {
            [0, 1].map(|side| {
                let w = &axle[side];
                // (the body's wheels: an axle's left one, then its right one)
                let tyre = rigid
                    .and_then(|rb| rb.wheels().get(a * 2 + side))
                    .map(|rw| TyreReading {
                        load_n: rw.load(),
                        on_ground: rw.on_ground(),
                        slipping: rw.slipping(),
                        locked: rw.locked(),
                        mu: rw.mu(),
                        surface: rw.surface_id() as u8,
                    });
                WheelReading {
                    driven: w.driven,
                    rpm: w.rpm,
                    suspension_m: w.suspension,
                    tyre,
                }
            })
        })
        .collect();
    let mut before = v.body_heading();
    let joints_deg = v
        .trailers
        .iter()
        .map(|part| {
            let own = part.body_heading();
            let angle = wrap_deg(before - own) as f32;
            before = own;
            angle
        })
        .collect();
    PhysicsReading {
        model: if rigid.is_some() {
            "Rigid body"
        } else {
            "Kinematic model"
        },
        mode: match v.engine() {
            omsi_sim::physics::Engine::Classic => "OMSI Classic",
            omsi_sim::physics::Engine::Depot => "Project Depot Physics",
        },
        mass_kg: v.mass_kg(),
        position: v.position.to_array(),
        heading_deg: v.heading,
        pitch_deg: v.pitch,
        bank_deg: v.bank,
        speed_ms: motion.speed,
        steer_deg: motion.steer_deg,
        accel: motion.a_trans.to_array(),
        controls: [
            controls.throttle,
            controls.brake,
            controls.clutch,
            controls.steering,
        ],
        road_grade: rigid.and_then(|rb| rb.road_grade()),
        skidding: rigid.map(|rb| rb.skidding()),
        wheels,
        joints_deg,
    }
}

/// Set a vehicle's variable as `command` says. The only write the developer tools make to
/// a vehicle: the variable's slot gets the value, as `--setvar` and `--setstr` set one.
pub fn apply_to_vehicle(v: &mut omsi_sim::VehicleInstance, command: &Command) -> Outcome {
    let Command::SetVariable { name, value } = command else {
        return Outcome::Unsupported;
    };
    let done = match value {
        VarValue::Float(number) => v.set_var(name, *number),
        VarValue::Text(text) => match v.ty.program.str_var(name) {
            Some(i) => {
                v.state.str_vars[i as usize] = text.clone();
                true
            }
            None => false,
        },
    };
    if done {
        Outcome::Applied
    } else {
        Outcome::UnknownName
    }
}

/// Set a scenery object's variable as `command` says.
pub fn apply_to_scenery(o: &mut omsi_sim::scenery::SceneryInstance, command: &Command) -> Outcome {
    let Command::SetVariable { name, value } = command else {
        return Outcome::Unsupported;
    };
    let done = match value {
        VarValue::Float(number) => o.set_var(name, *number),
        VarValue::Text(text) => match o.program.str_var(name) {
            Some(i) => {
                o.state.str_vars[i as usize] = text.clone();
                true
            }
            None => false,
        },
    };
    if done {
        Outcome::Applied
    } else {
        Outcome::UnknownName
    }
}

/// Those of the vehicle types `loaded` that come from one of the files `paths`, each once
/// (a type is met as often as it has holders).
pub fn types_of_files<'a>(
    paths: &[std::path::PathBuf],
    loaded: impl IntoIterator<Item = &'a Arc<omsi_sim::VehicleType>>,
) -> Vec<Arc<omsi_sim::VehicleType>> {
    let mut types: Vec<Arc<omsi_sim::VehicleType>> = Vec::new();
    for ty in loaded {
        if paths.contains(&ty.def.path) && !types.iter().any(|t| Arc::ptr_eq(t, ty)) {
            types.push(ty.clone());
        }
    }
    types
}

/// Compile the scripts of the vehicle types `types` again from their files (the builtin
/// variables from the game folder `root`) and put the results in the running programs'
/// place. Whole or not at all: every type's new program is compiled and checked first, and
/// one that does not fit leaves all of them as they were. How many types changed.
pub fn reload_scripts(
    types: &[Arc<omsi_sim::VehicleType>],
    root: &std::path::Path,
) -> Result<usize, String> {
    let mut programs = Vec::with_capacity(types.len());
    for ty in types {
        programs.push(ty.recompiled_scripts(root).map_err(|e| e.to_string())?);
    }
    for (ty, program) in types.iter().zip(programs) {
        ty.program.replace(Arc::new(program));
    }
    Ok(types.len())
}

/// A scenery object type's program as the script reload exchanges it: every program the
/// type's slot held before (an object made while a tile was being loaded may still run an
/// older one) and the one compiled again from the same files.
pub type ProgramSwap = (Vec<Arc<omsi_script::Program>>, Arc<omsi_script::Program>);

/// Compile the scripts of the scenery object types `types` (each its program's slot and its
/// `.sco`'s script files) again from their files, the builtin variables from the game
/// folder `root`. Nothing is changed yet: every type's new program is compiled and checked
/// ([`omsi_sim::program_fits`]) first, and one that does not fit refuses them all. Per
/// type, the program in use and its successor, for [`give_new_program`] and then
/// [`omsi_sim::ProgramSlot::replace`].
pub fn recompile_scenery(
    types: &[(&omsi_sim::ProgramSlot, &omsi_scenery::sco::ScriptSet)],
    root: &std::path::Path,
) -> Result<Vec<ProgramSwap>, String> {
    let mut swaps = Vec::with_capacity(types.len());
    for (slot, scripts) in types {
        let old = omsi_sim::ProgramSlot::clone(slot);
        let new = omsi_sim::program_fits(
            &old,
            omsi_sim::scenery::compile_scenery_quietly(root, scripts),
        )
        .map_err(|e| e.to_string())?;
        swaps.push((slot.generations(), Arc::new(new)));
    }
    Ok(swaps)
}

/// Give the scenery object `o` the new program when it runs one of the programs `swaps`
/// takes the place of. It keeps its variables' values (the variables are the same ones),
/// and no `{init}` runs again. Whether it was one of them.
pub fn give_new_program(o: &mut omsi_sim::scenery::SceneryInstance, swaps: &[ProgramSwap]) -> bool {
    match swaps
        .iter()
        .find(|(old, _)| old.iter().any(|p| Arc::ptr_eq(p, &o.program)))
    {
        Some((_, new)) => {
            o.program = new.clone();
            true
        }
        None => false,
    }
}

/// Whether two `.sco` paths name one file (the content's names come in either case).
pub(super) fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    // (byte by byte, without a copy: `\` and `/` are one separator, letters in either case)
    let fold = |c: u8| {
        if c == b'\\' {
            b'/'
        } else {
            c.to_ascii_lowercase()
        }
    };
    let (a, b) = (
        a.as_os_str().as_encoded_bytes(),
        b.as_os_str().as_encoded_bytes(),
    );
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| fold(*x) == fold(*y))
}

impl App {
    /// Apply `command` to the object `target`. The game calls it at one point only, the
    /// start of a frame, before the input and the scripts of that frame.
    pub(in crate::devtools) fn dev_apply(&mut self, target: Target, command: &Command) -> Outcome {
        match target {
            Target::Player => match self.player.as_mut() {
                Some(p) => apply_to_vehicle(&mut p.vehicle, command),
                None => Outcome::Gone,
            },
            Target::Placed(uid) => match self.placed.iter_mut().find(|p| p.uid == uid) {
                Some(p) => apply_to_vehicle(&mut p.vehicle, command),
                None => Outcome::Gone,
            },
            Target::Traffic(id) => {
                let car = self
                    .session
                    .traffic
                    .as_mut()
                    .and_then(|t| t.cars.iter_mut().find(|c| c.id == id));
                match car {
                    Some(car) => apply_to_vehicle(&mut car.vehicle, command),
                    None => Outcome::Gone,
                }
            }
            Target::Scenery(key) => {
                let Some(w) = self.world.as_ref() else {
                    return Outcome::Gone;
                };
                let mut scripted = w.scripted.lock();
                match scripted.iter_mut().find(|o| scenery_key(o.pos) == key) {
                    Some(o) => apply_to_scenery(&mut o.inst, command),
                    None => Outcome::Gone,
                }
            }
        }
    }

    /// `target`'s motion after the last frame, when it is a vehicle that is there.
    pub(in crate::devtools) fn dev_read_physics(&self, target: Target) -> Option<PhysicsReading> {
        self.dev_vehicle(target).map(read_physics)
    }

    /// The vehicle `target` is, to switch its trace of triggers and take it.
    fn dev_vehicle_mut(&mut self, target: Target) -> Option<&mut omsi_sim::VehicleInstance> {
        match target {
            Target::Player => self.player.as_mut().map(|p| &mut p.vehicle),
            Target::Placed(uid) => self
                .placed
                .iter_mut()
                .find(|p| p.uid == uid)
                .map(|p| &mut p.vehicle),
            Target::Traffic(id) => self
                .session
                .traffic
                .as_mut()
                .and_then(|t| t.cars.iter_mut().find(|c| c.id == id))
                .map(|c| &mut c.vehicle),
            Target::Scenery(_) => None,
        }
    }

    /// Keep a trace of the triggers of the vehicle `wanted` and of no other: the one of
    /// `traced` ends when it is another. Which vehicle has the trace now (none when
    /// `wanted` is not there).
    pub(in crate::devtools) fn dev_trace(
        &mut self,
        traced: Option<Target>,
        wanted: Option<Target>,
    ) -> Option<Target> {
        if traced != wanted {
            if let Some(v) = traced.and_then(|t| self.dev_vehicle_mut(t)) {
                v.trace_triggers(false);
            } else if let (Some(Target::Placed(uid)), Some(p)) = (traced, self.player.as_mut()) {
                // (the placed vehicle that was traced is the player's now)
                if p.uid == uid {
                    p.vehicle.trace_triggers(false);
                }
            }
        }
        let v = self.dev_vehicle_mut(wanted?)?;
        // (also when it was on: the player's vehicle may be another one by now)
        v.trace_triggers(true);
        wanted
    }

    /// The triggers asked of the vehicle `target` since they were last taken.
    pub(in crate::devtools) fn dev_take_triggers(&mut self, target: Target) -> Vec<(String, bool)> {
        self.dev_vehicle_mut(target)
            .map(|v| v.take_trigger_trace())
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t.name, t.ran))
            .collect()
    }

    /// Where `target` stands: its place and, for a vehicle, its heading.
    fn dev_place(&self, target: Target) -> Option<(DVec3, Option<f64>)> {
        if let Target::Scenery(key) = target {
            let w = self.world.as_ref()?;
            let scripted = w.scripted.lock();
            let o = scripted.iter().find(|o| scenery_key(o.pos) == key)?;
            return Some((o.pos, None));
        }
        let v = self.dev_vehicle(target)?;
        Some((v.position, Some(v.heading)))
    }

    /// The world around `target` after the last frame, when it is there. Reads only.
    pub(in crate::devtools) fn dev_read_world(&self, target: Target) -> Option<WorldReading> {
        let (pos, heading) = self.dev_place(target)?;
        let size = omsi_map::tile_size();
        let traffic = self.session.traffic.as_ref();
        let lane = traffic.and_then(|t| {
            let (lane, along_m, away_m) = t
                .net
                .nearest_lane(pos, omsi_sim::traffic::LaneKind::Street)
                .filter(|(_, _, d)| *d <= LANE_REACH_M)?;
            let l = t.net.lanes.get(lane)?;
            Some(LaneReading {
                lane,
                along_m,
                length_m: l.dist.last().copied().unwrap_or(0.0),
                away_m,
                width_m: l.width,
                limit_kmh: l.speed_limit_kmh,
                limit_from_map: l.limit_from_map,
                next: l.next.len(),
                light: l.traffic_light.map(|(c, li)| (c, li, t.light_state(c, li))),
            })
        });
        // the nearest other vehicle in the object's line of travel
        let ahead = heading.and_then(|heading| {
            let from = [pos.x, pos.y];
            let mut others: Vec<(Target, &omsi_sim::VehicleInstance)> = Vec::new();
            if let Some(p) = self.player.as_ref() {
                others.push((Target::Player, &p.vehicle));
            }
            others.extend(
                self.placed
                    .iter()
                    .map(|p| (Target::Placed(p.uid), &p.vehicle)),
            );
            if let Some(t) = traffic {
                others.extend(t.cars.iter().map(|c| (Target::Traffic(c.id), &c.vehicle)));
            }
            others
                .into_iter()
                .filter(|(other, _)| *other != target)
                .filter_map(|(_, v)| {
                    let to = [v.position.x, v.position.y];
                    ahead_m(from, heading, to, AHEAD_REACH_M, AHEAD_HALF_WIDTH_M)
                        .map(|far| (vehicle_name(v), far))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
        });
        let player = target == Target::Player;
        let duty = self.session.duty.as_ref().filter(|_| player).map(|d| {
            let stop = d
                .trips
                .get(d.trip_index)
                .and_then(|trip| trip.stops.get(d.next_stop));
            DutyReading {
                line: d.line.clone(),
                tour: d.tour.clone(),
                trip: d.trip_index + 1,
                trips: d.trips.len(),
                next_stop: stop.map(|s| s.name.clone()),
                next_stop_m: stop
                    .and_then(|s| s.position)
                    .map(|at| (at - pos).truncate().length() as f32),
                at_stop: d.at_stop,
            }
        });
        Some(WorldReading {
            position: pos.to_array(),
            tile: ((pos.x / size).floor() as i32, (pos.y / size).floor() as i32),
            lane,
            ai_vehicles: traffic.map_or(0, |t| t.cars.len()),
            ahead,
            passengers: self
                .session
                .humans
                .as_ref()
                .filter(|_| player)
                .map(|h| h.riding()),
            duty,
        })
    }

    /// The vehicle `target` is, when it is one and still there.
    pub(super) fn dev_vehicle(&self, target: Target) -> Option<&omsi_sim::VehicleInstance> {
        match target {
            Target::Player => self.player.as_ref().map(|p| &p.vehicle),
            Target::Placed(uid) => self
                .placed
                .iter()
                .find(|p| p.uid == uid)
                .map(|p| &p.vehicle),
            Target::Traffic(id) => self
                .session
                .traffic
                .as_ref()
                .and_then(|t| t.cars.iter().find(|c| c.id == id))
                .map(|c| &c.vehicle),
            Target::Scenery(_) => None,
        }
    }

    /// Every vehicle type loaded from one of the files `paths`: those of the vehicles there
    /// are (with their coupled parts) and those the traffic and the timetable keep to draw
    /// their vehicles from, with or without one on the road. The player's copy of a bus,
    /// the traffic's and the timetable's are separate types of one file.
    fn dev_types_of(&self, paths: &[std::path::PathBuf]) -> Vec<Arc<omsi_sim::VehicleType>> {
        let mut loaded: Vec<&Arc<omsi_sim::VehicleType>> = Vec::new();
        fn vehicle(v: &omsi_sim::VehicleInstance) -> Vec<&Arc<omsi_sim::VehicleType>> {
            let mut all = vec![&v.ty];
            all.extend(v.trailers.iter().map(|part| &part.ty));
            all
        }
        if let Some(p) = self.player.as_ref() {
            loaded.extend(vehicle(&p.vehicle));
        }
        for p in &self.placed {
            loaded.extend(vehicle(&p.vehicle));
        }
        if let Some(t) = self.session.traffic.as_ref() {
            for car in &t.cars {
                loaded.extend(vehicle(&car.vehicle));
            }
            loaded.extend(t.types.iter().map(|ty| &ty.0));
            loaded.extend(t.trailer_types.values().flatten());
        }
        // (the timetable keeps its own: a bus it sends out later is of these)
        if let Some(sched) = self.session.schedule.as_ref() {
            loaded.extend(sched.depots.values().flatten().map(|(ty, _, _)| ty));
            loaded.extend(sched.trains.values().flatten().flatten().map(|(ty, _)| ty));
            loaded.extend(sched.pools.values().flatten());
            loaded.extend(sched.fleet_reading.values());
        }
        types_of_files(paths, loaded)
    }

    /// Compile the scripts of the vehicle `target` again from their files and put them in
    /// the running programs' place, for every loaded type of the same vehicle file and of
    /// its coupled parts' files, whole or not at all ([`reload_scripts`]). The vehicles keep
    /// their variables' values; no `{init}` runs again. Called at the start of a frame
    /// only. How many types changed.
    ///
    /// A scenery object's: see [`App::dev_reload_scenery`]. What was reloaded, for the log.
    pub(in crate::devtools) fn dev_reload_scripts(
        &mut self,
        target: Target,
    ) -> Result<String, String> {
        if let Target::Scenery(key) = target {
            return self.dev_reload_scenery(key);
        }
        let Some(v) = self.dev_vehicle(target) else {
            return Err("the object is gone".to_string());
        };
        let mut paths = vec![v.ty.def.path.clone()];
        paths.extend(v.trailers.iter().map(|p| p.ty.def.path.clone()));
        let types = self.dev_types_of(&paths);
        reload_scripts(&types, &self.args.root).map(|n| format!("{n} vehicle type(s)"))
    }

    /// Compile the scripts of the scenery object `key` again from their files and put them
    /// in the running programs' place, for every loaded object of the same `.sco` file (the
    /// scripted objects and the traffic lights' lamps alike) and for the type, so that an
    /// object placed later runs them too. Whole or not at all ([`recompile_scenery`]). The
    /// objects keep their variables' values; no `{init}` runs again. Called at the start of
    /// a frame only. What was reloaded, for the log.
    pub(in crate::devtools) fn dev_reload_scenery(&mut self, key: u64) -> Result<String, String> {
        let Some(w) = self.world.as_ref() else {
            return Err("the object is gone".to_string());
        };
        // (one lock at a time: the types first, then the objects)
        let chosen = {
            let scripted = w.scripted.lock();
            let Some(o) = scripted.iter().find(|o| scenery_key(o.pos) == key) else {
                return Err("the object is gone".to_string());
            };
            o.ty.clone()
        };
        if chosen.program.is_none() {
            return Err("the object has no scripts of its own".to_string());
        }
        let path = chosen.sco.path.clone();
        // every loaded type of the file: the one the object is of, and those the map's
        // tiles keep to place objects from
        let mut types: Vec<Arc<crate::world::scene::ObjectType>> = vec![chosen];
        let known: Vec<Arc<crate::world::scene::ObjectType>> =
            w.object_types.lock().values().flatten().cloned().collect();
        let held: Vec<Arc<crate::world::scene::ObjectType>> =
            w.scripted.lock().iter().map(|o| o.ty.clone()).collect();
        for ty in known.into_iter().chain(held) {
            if ty.program.is_some()
                && same_file(&ty.sco.path, &path)
                && !types.iter().any(|t| Arc::ptr_eq(t, &ty))
            {
                types.push(ty);
            }
        }
        let slots: Vec<(&omsi_sim::ProgramSlot, &omsi_scenery::sco::ScriptSet)> = types
            .iter()
            .filter_map(|ty| ty.program.as_ref().map(|slot| (slot, &ty.sco.scripts)))
            .collect();
        let swaps = recompile_scenery(&slots, &self.args.root)?;
        // the types first: an object a tile makes from now on (on a loading thread) takes
        // the new program; one made before, still on its way in, runs an older one, which
        // `give_new_program` knows as long as it is placed, and the next reload when not
        for ((slot, _), (_, new)) in slots.iter().zip(&swaps) {
            slot.replace(new.clone());
        }
        let mut objects = 0usize;
        for o in w.scripted.lock().iter_mut() {
            objects += usize::from(give_new_program(&mut o.inst, &swaps));
        }
        // (a lamp's script is shared by the copies of the lamp list: once each)
        let lamps: Vec<Arc<parking_lot::Mutex<omsi_sim::scenery::SceneryInstance>>> = w
            .light_objects
            .lock()
            .iter()
            .filter_map(|l| l.script.clone())
            .collect();
        let mut seen: std::collections::HashSet<
            *const parking_lot::Mutex<omsi_sim::scenery::SceneryInstance>,
        > = std::collections::HashSet::new();
        for lamp in lamps {
            if seen.insert(Arc::as_ptr(&lamp)) {
                objects += usize::from(give_new_program(&mut lamp.lock(), &swaps));
            }
        }
        Ok(format!(
            "{} scenery object type(s) of {}, {objects} object(s)",
            slots.len(),
            file_name(&path)
        ))
    }

    /// The objects the inspector can choose from now, ordered for its list.
    pub(in crate::devtools) fn dev_targets(&self) -> Vec<TargetInfo> {
        let eye = self.camera.as_ref().map_or(DVec3::ZERO, |c| c.position);
        let far = |p: DVec3| (p - eye).length() as f32;
        let mut all = Vec::new();
        if let Some(p) = self.player.as_ref() {
            all.push(TargetInfo {
                target: Target::Player,
                kind: "Player's vehicle",
                name: vehicle_name(&p.vehicle),
                distance_m: far(p.vehicle.position),
            });
        }
        for p in &self.placed {
            all.push(TargetInfo {
                target: Target::Placed(p.uid),
                kind: "Placed vehicle",
                name: vehicle_name(&p.vehicle),
                distance_m: far(p.vehicle.position),
            });
        }
        if let Some(t) = self.session.traffic.as_ref() {
            for car in &t.cars {
                all.push(TargetInfo {
                    target: Target::Traffic(car.id),
                    kind: "AI vehicle",
                    name: vehicle_name(&car.vehicle),
                    distance_m: far(car.vehicle.position),
                });
            }
        }
        if let Some(w) = self.world.as_ref() {
            for o in w.scripted.lock().iter() {
                if (o.pos - eye).length() > SCENERY_REACH_M {
                    continue;
                }
                all.push(TargetInfo {
                    target: Target::Scenery(scenery_key(o.pos)),
                    kind: "Object",
                    name: file_name(&o.ty.sco.path),
                    distance_m: far(o.pos),
                });
            }
        }
        order_targets(all, MOST_OF_A_KIND)
    }

    /// Read `target`'s variables into `sample` at the run's time `now`. False when the
    /// object is not there (any more).
    pub(in crate::devtools) fn dev_read(
        &self,
        target: Target,
        sample: &mut Sample,
        now: f64,
    ) -> bool {
        match target {
            Target::Player => match self.player.as_ref() {
                Some(p) => read_vehicle(&p.vehicle, sample, now),
                // (on foot, or before the vehicle is there: nothing to show, and no other
                // object to fall back to)
                None => sample.clear(),
            },
            Target::Placed(uid) => match self.placed.iter().find(|p| p.uid == uid) {
                Some(p) => read_vehicle(&p.vehicle, sample, now),
                None => return false,
            },
            Target::Traffic(id) => {
                let car = self
                    .session
                    .traffic
                    .as_ref()
                    .and_then(|t| t.cars.iter().find(|c| c.id == id));
                match car {
                    Some(car) => read_vehicle(&car.vehicle, sample, now),
                    None => return false,
                }
            }
            Target::Scenery(key) => {
                let Some(w) = self.world.as_ref() else {
                    return false;
                };
                let scripted = w.scripted.lock();
                let Some(o) = scripted.iter().find(|o| scenery_key(o.pos) == key) else {
                    return false;
                };
                let program = &o.inst.program;
                let reading = Reading {
                    // (the type's slot, as a vehicle's: the same after a script reload, whose
                    // variables are the same ones)
                    program: o
                        .ty
                        .program
                        .as_ref()
                        .map_or(std::sync::Arc::as_ptr(program) as usize, |slot| {
                            slot as *const omsi_sim::ProgramSlot as usize
                        }),
                    names: &program.var_names,
                    values: &o.inst.state.vars,
                    str_names: &program.str_var_names,
                    str_values: &o.inst.state.str_vars,
                };
                sample.take(&reading, now, |i| format!("#{i}"));
            }
        }
        true
    }
}
