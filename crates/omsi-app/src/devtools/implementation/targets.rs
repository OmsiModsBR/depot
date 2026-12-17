//! The objects of the running game the inspector can look at, and the reading of one:
//! the player's vehicle, the vehicles placed, the AI traffic's and the scenery objects with
//! scripts. The readings change nothing; the one write is a command's (`apply_to`), which
//! the game makes at the start of a frame.

use super::super::domain::constfiles::{ConstFileShown, ConstPage};
use super::super::domain::edit::Outcome;
use super::super::domain::inspect::{
    order_targets, scenery_key, Reading, Sample, Target, TargetInfo,
};
use super::super::domain::markers::MarkerInput;
use super::super::domain::physics::{
    BodyModel, PartReading, PhysicsReading, TyreReading, WheelReading,
};
use super::super::domain::setvars::{setvar_reading, SetvarReading};
use super::super::domain::text::Kind;
use super::super::domain::world::{
    ahead_m, DutyReading, LaneReading, LightReading, LightShowing, WorldReading,
};
use super::super::interface::output::{App, PlayerDuty, ScriptedObject, Traffic};
use glam::DVec3;
use omsi_devtools_proto::{Command, VarValue};
use std::sync::Arc;

/// The most objects of one kind the list offers (the nearest ones).
const MOST_OF_A_KIND: usize = 60;
/// How far from the camera a scenery object is still listed, in metres.
const SCENERY_REACH_M: f64 = 400.0;

/// How far from an object a street lane still counts as its nearest, in metres: what the
/// network's grid finds around a place without a search of the whole map.
const LANE_REACH_M: f64 = omsi_sim::traffic::GRID_CELL;
/// How far ahead, and how far to either side of its line of travel, a vehicle looks for
/// the one in front of it on the World page, in metres.
const AHEAD_REACH_M: f64 = 150.0;
const AHEAD_HALF_WIDTH_M: f64 = 2.0;

/// A vehicle's name for the list: its folder and its file.
pub(super) fn vehicle_name(v: &omsi_sim::VehicleInstance) -> String {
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
        // (the type's slot, not the program: the inspector keeps its names and marks over
        // a reload. That holds only because a reload is refused unless the new program
        // names the same variables in the same order, `VehicleType::fitting`; if that
        // check is ever loosened, this identity has to change with the program.)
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
    read_writers(&v.vm, program, sample);
    sample.take_system(system_values(&v.host));
}

/// Where the scripts last wrote each variable of `sample`, from the trace of the machine
/// `vm` running `program` (none kept: nothing is known). Reads only.
fn read_writers(vm: &omsi_script::Vm, program: &omsi_script::Program, sample: &mut Sample) {
    let trace = vm.traced();
    sample.take_writers(
        |i| trace.and_then(|t| t.writer(i as u32)),
        |i| trace.and_then(|t| t.str_writer(i as u32)),
        |at| {
            program
                .place(at)
                .map(|(file, line, _)| written_at(file, line))
                .unwrap_or_default()
        },
    );
}

/// A place in a script as the panel writes it: the file's name and the line.
pub fn written_at(file: &std::path::Path, line: usize) -> String {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("{name}:{line}")
}

/// The system variables as the scripts of an object with the host `host` read them.
fn system_values(host: &omsi_sim::VehicleHost) -> impl Iterator<Item = (&'static str, f32)> + '_ {
    omsi_script::SysVar::ALL
        .iter()
        .map(|&v| (v.name(), host.system_value(v)))
}

/// The constfiles `program` was compiled with, as the Constants page shows them.
pub fn constfiles_of(program: &omsi_script::Program) -> Vec<ConstFileShown> {
    program
        .constfiles
        .iter()
        .map(|f| ConstFileShown {
            file: file_name(&f.path),
            read: f.read,
            consts: program.consts_of(f).to_vec(),
            curves: program
                .curves
                .get(f.curves.start as usize..f.curves.end as usize)
                .unwrap_or_default()
                .iter()
                .map(|c| (c.name.clone(), c.points.clone()))
                .collect(),
        })
        .collect()
}

/// Make `page` the Constants page of `program`, `target`'s, unless it is already.
fn read_constfiles(page: &mut ConstPage, target: Target, program: &Arc<omsi_script::Program>) {
    page.take(target, program, || constfiles_of(program));
}

/// The Setvar page of the vehicle `v`: the variables its paint schemes set, what its own
/// sets each to and what each holds now.
pub fn read_setvars(v: &omsi_sim::VehicleInstance) -> SetvarReading {
    // (the scheme the vehicle was made with; a vehicle made before it was known has the
    // `Colorscheme` its scheme wrote, -1 for the model's own textures)
    let own = match v.host.paint_scheme {
        Some(own) => own,
        None => v
            .var("Colorscheme")
            .filter(|c| *c >= 0.0)
            .map(|c| c as usize),
    };
    setvar_reading(
        v.ty.paint_schemes
            .iter()
            .map(|s| (s.name.as_str(), s.set_vars.as_slice())),
        own,
        |name| v.var(name),
    )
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
                WheelReading {
                    driven: w.driven,
                    rpm: w.rpm,
                    suspension_m: w.suspension,
                    tyre: rigid.and_then(|rb| rb.wheel(a, side)).map(tyre_reading),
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
            BodyModel::Rigid
        } else {
            BodyModel::Kinematic
        },
        mode: v.engine(),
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
        parts: v.trailers.iter().map(read_part).collect(),
    }
}

/// What a wheel of a rigid body does on the ground.
fn tyre_reading(rw: &omsi_sim::physics::RigidWheel) -> TyreReading {
    TyreReading {
        load_n: rw.load(),
        on_ground: rw.on_ground(),
        slipping: rw.slipping(),
        locked: rw.locked(),
        mu: rw.mu(),
        surface: rw.surface_kind(),
    }
}

/// A coupled part's motion as the physics left it after the last frame, copied. Reads
/// only. The wheels are those of the part's own body: a part that only follows its joint
/// has no wheel state of its own to read.
fn read_part(part: &omsi_sim::vehicle::TrailerPart) -> PartReading {
    let rigid = part.rigid();
    let wheels = rigid
        .map(|rb| {
            // (an odd wheel: its axle is read too, the missing side as no wheel)
            (0..rb.wheels().len().div_ceil(2))
                .map(|a| {
                    [0, 1].map(|side| {
                        let rw = rb.wheel(a, side);
                        WheelReading {
                            driven: rw.is_some_and(|w| w.driven()),
                            rpm: rw.map_or(0.0, |w| w.rpm()),
                            // (as the part's `Axle_Suspension_*` shows it)
                            suspension_m: rw.map_or(0.0, |w| -w.compression().max(0.0)),
                            tyre: rw.map(tyre_reading),
                        }
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let (pitch_deg, bank_deg) = part.pitch_bank_deg();
    PartReading {
        model: if rigid.is_some() {
            BodyModel::Rigid
        } else {
            BodyModel::Kinematic
        },
        mass_kg: rigid.map(|rb| rb.mass()),
        position: part.position.to_array(),
        heading_deg: part.heading,
        pitch_deg,
        bank_deg,
        road_grade: rigid.and_then(|rb| rb.road_grade()),
        skidding: rigid.map(|rb| rb.skidding()),
        first_axle: part.first_axle(),
        wheels,
    }
}

/// An object whose script variables a command can set: a vehicle or a scenery object.
pub trait Scripted {
    /// Set the numeric variable `name`. False when the scripts have none of that name.
    fn set_number(&mut self, name: &str, value: f32) -> bool;
    /// The string variable `name`'s slot. `Err(UnknownName)` when the scripts have none of
    /// that name, `Err(Gone)` when the object's state has no such slot (a program and a
    /// state that do not belong together: nothing is written, and nothing fails).
    fn text_slot(&mut self, name: &str) -> Result<&mut String, Outcome>;
}

impl Scripted for omsi_sim::VehicleInstance {
    fn set_number(&mut self, name: &str, value: f32) -> bool {
        self.set_var(name, value)
    }

    fn text_slot(&mut self, name: &str) -> Result<&mut String, Outcome> {
        let i = self.ty.program.str_var(name).ok_or(Outcome::UnknownName)?;
        self.state.str_vars.get_mut(i as usize).ok_or(Outcome::Gone)
    }
}

impl Scripted for omsi_sim::scenery::SceneryInstance {
    fn set_number(&mut self, name: &str, value: f32) -> bool {
        self.set_var(name, value)
    }

    fn text_slot(&mut self, name: &str) -> Result<&mut String, Outcome> {
        let i = self.program.str_var(name).ok_or(Outcome::UnknownName)?;
        self.state.str_vars.get_mut(i as usize).ok_or(Outcome::Gone)
    }
}

/// Set a variable of the vehicle or scenery object `object` as `command` says. The only
/// write the developer tools make to an object: the variable's slot gets the value, as
/// `--setvar` and `--setstr` set one.
pub fn apply_to(object: &mut impl Scripted, command: &Command) -> Outcome {
    let Command::SetVariable { name, value } = command else {
        return Outcome::Unsupported;
    };
    match value {
        VarValue::Float(number) if object.set_number(name, *number) => Outcome::Applied,
        VarValue::Float(_) => Outcome::UnknownName,
        VarValue::Text(text) => match object.text_slot(name) {
            Ok(slot) => {
                slot.clone_from(text);
                Outcome::Applied
            }
            Err(why) => why,
        },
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

/// Where a vehicle the inspector can choose is kept in the game.
#[derive(Clone, Copy)]
enum Seat {
    /// The player's vehicle.
    Player,
    /// A vehicle placed in the map, by its place in the list.
    Placed(usize),
    /// An AI car, by its place in the traffic's list.
    Traffic(usize),
}

/// The AI car `id` of `traffic`: by the traffic's own index of the last tick where it
/// still holds, and by a search where a car came or went since.
fn car_index(traffic: &Traffic, id: u64) -> Option<usize> {
    traffic
        .index_of
        .get(&id)
        .copied()
        .filter(|&i| traffic.cars.get(i).is_some_and(|c| c.id == id))
        .or_else(|| traffic.cars.iter().position(|c| c.id == id))
}

/// Compile the scripts of the scenery object types `types` (each its program's slot and its
/// `.sco`'s script files) again from their files, the builtin variables from the game
/// folder `root`. Nothing is changed yet: every type's new program is compiled and checked
/// ([`omsi_sim::program_fits`]) first, and one that does not fit refuses them all. Per
/// type, its new program, for [`omsi_sim::ProgramSlot::replace`].
pub fn recompile_scenery(
    types: &[(&omsi_sim::ProgramSlot, &omsi_scenery::sco::ScriptSet)],
    root: &std::path::Path,
) -> Result<Vec<Arc<omsi_script::Program>>, String> {
    let mut programs = Vec::with_capacity(types.len());
    for (slot, scripts) in types {
        let new = omsi_sim::program_fits(
            slot,
            omsi_sim::scenery::compile_scenery_quietly(root, scripts),
        )
        .map_err(|e| e.to_string())?;
        programs.push(Arc::new(new));
    }
    Ok(programs)
}

/// Give the scenery object `o`, an object of the type whose program `slot` holds, the
/// program in use: after a reload, the new one. It keeps its variables' values (the
/// variables are the same ones), and no `{init}` runs again.
pub fn give_new_program(o: &mut omsi_sim::scenery::SceneryInstance, slot: &omsi_sim::ProgramSlot) {
    o.program = slot.current();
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
        if let Target::Scenery(key) = target {
            return self
                .dev_scenery(key, |o| apply_to(&mut o.inst, command))
                .unwrap_or(Outcome::Gone);
        }
        match self.dev_vehicle_mut(target) {
            Some(v) => apply_to(v, command),
            None => Outcome::Gone,
        }
    }

    /// `target`'s motion after the last frame, when it is a vehicle that is there.
    pub(in crate::devtools) fn dev_read_physics(&self, target: Target) -> Option<PhysicsReading> {
        self.dev_vehicle(target).map(read_physics)
    }

    /// Where the vehicle `target` is kept, when it is a vehicle and still there. The one
    /// search behind [`App::dev_vehicle`] and [`App::dev_vehicle_mut`].
    fn dev_seat(&self, target: Target) -> Option<Seat> {
        match target {
            Target::Player => self.player.as_ref().map(|_| Seat::Player),
            Target::Placed(uid) => self
                .placed
                .iter()
                .position(|p| p.uid == uid)
                .map(Seat::Placed),
            Target::Traffic(id) => self
                .session
                .traffic
                .as_ref()
                .and_then(|t| car_index(t, id))
                .map(Seat::Traffic),
            Target::Scenery(_) => None,
        }
    }

    /// The vehicle `target` is, when it is one and still there.
    pub(in crate::devtools) fn dev_vehicle(
        &self,
        target: Target,
    ) -> Option<&omsi_sim::VehicleInstance> {
        Some(match self.dev_seat(target)? {
            Seat::Player => &self.player.as_ref()?.vehicle,
            Seat::Placed(i) => &self.placed.get(i)?.vehicle,
            Seat::Traffic(i) => &self.session.traffic.as_ref()?.cars.get(i)?.vehicle,
        })
    }

    /// [`App::dev_vehicle`], to write to it: a command's value, or its trace of triggers.
    fn dev_vehicle_mut(&mut self, target: Target) -> Option<&mut omsi_sim::VehicleInstance> {
        Some(match self.dev_seat(target)? {
            Seat::Player => &mut self.player.as_mut()?.vehicle,
            Seat::Placed(i) => &mut self.placed.get_mut(i)?.vehicle,
            Seat::Traffic(i) => &mut self.session.traffic.as_mut()?.cars.get_mut(i)?.vehicle,
        })
    }

    /// The script machine of the scripted scenery object `key`, handed to `f` (none when
    /// the object is not loaded).
    fn dev_scenery_vm<R>(&self, key: u64, f: impl FnOnce(&mut omsi_script::Vm) -> R) -> Option<R> {
        self.dev_scenery(key, |o| f(&mut o.inst.vm))
    }

    /// Keep a trace of the scripts of the object `wanted` and of no other: the one of
    /// `traced` ends when it is another. A vehicle's trace holds its triggers, the macros
    /// and who wrote its variables; a scenery object's, who wrote its variables. Which
    /// object has the trace now (none when `wanted` is not there).
    pub(in crate::devtools) fn dev_trace(
        &mut self,
        traced: Option<Target>,
        wanted: Option<Target>,
        events: bool,
    ) -> Option<Target> {
        if traced != wanted {
            if let Some(Target::Scenery(key)) = traced {
                self.dev_scenery_vm(key, |vm| vm.trace(false));
            } else if let Some(v) = traced.and_then(|t| self.dev_vehicle_mut(t)) {
                v.trace_triggers(false);
            } else if let (Some(Target::Placed(uid)), Some(p)) = (traced, self.player.as_mut()) {
                // (the placed vehicle that was traced is the player's now)
                if p.uid == uid {
                    p.vehicle.trace_triggers(false);
                }
            }
        }
        if let Some(Target::Scenery(key)) = wanted {
            // (a scenery object is traced only for who wrote its variables: its macros are
            // not noted)
            let on = |vm: &mut omsi_script::Vm| {
                vm.trace(true);
                if let Some(t) = vm.traced_mut() {
                    if t.notes_macros() {
                        t.note_macros(false);
                    }
                }
            };
            return self.dev_scenery_vm(key, on).and(wanted);
        }
        let v = self.dev_vehicle_mut(wanted?)?;
        // (also when it was on: the player's vehicle may be another one by now, and the
        // triggers and macros are noted only while they are wanted)
        v.trace_scripts(true, events);
        wanted
    }

    /// Forget who wrote the variables of the traced object `target` (its program was
    /// exchanged: the places noted are of the one before).
    pub(in crate::devtools) fn dev_forget_writers(&mut self, target: Target) {
        let forget = |vm: &mut omsi_script::Vm| {
            if let Some(t) = vm.traced_mut() {
                t.forget_writers();
            }
        };
        match target {
            Target::Scenery(key) => {
                self.dev_scenery_vm(key, forget);
            }
            _ => {
                if let Some(v) = self.dev_vehicle_mut(target) {
                    forget(&mut v.vm);
                }
            }
        }
    }

    /// Move the triggers asked of the vehicle `target` since they were last taken, each with
    /// the macros its block ran, to the end of `into`.
    pub(in crate::devtools) fn dev_take_triggers(
        &mut self,
        target: Target,
        into: &mut Vec<omsi_sim::TriggerAsked>,
    ) {
        if let Some(v) = self.dev_vehicle_mut(target) {
            v.take_trigger_trace(into);
        }
    }

    /// What `f` makes of the scripted scenery object `key`, when it is still there: the one
    /// search for an object the inspector chose (its list is held while `f` runs).
    pub(super) fn dev_scenery<R>(
        &self,
        key: u64,
        f: impl FnOnce(&mut ScriptedObject) -> R,
    ) -> Option<R> {
        let mut scripted = self.world.as_ref()?.scripted.lock();
        scripted
            .iter_mut()
            .find(|o| scenery_key(o.pos) == key)
            .map(f)
    }

    /// The macros the `{frame}` blocks of the vehicle `target` ran since they were last
    /// taken, and how many times the blocks ran (none: no trace is kept, or the vehicle is
    /// gone).
    pub(in crate::devtools) fn dev_take_frame_macros(
        &mut self,
        target: Target,
    ) -> Option<(Vec<Arc<str>>, u32)> {
        // (when the trace was full some runs were not kept: the list may lack a macro that
        // ran, so it is taken as of no frame and says nothing of what started or stopped)
        self.dev_vehicle_mut(target)
            .and_then(|v| v.take_frame_macros())
            .map(|m| (m.names, if m.lost > 0 { 0 } else { m.frames }))
    }

    /// Where `target` stands: its place and, for a vehicle, its heading.
    fn dev_place(&self, target: Target) -> Option<(DVec3, Option<f64>)> {
        if let Target::Scenery(key) = target {
            return self.dev_scenery(key, |o| (o.pos, None));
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
                .nearest_lane_near(pos, omsi_sim::traffic::LaneKind::Street)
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
                light: l.traffic_light.map(|(controller, light)| LightReading {
                    controller,
                    light,
                    showing: t
                        .light_state(controller, light)
                        .map(|(state, left_s)| LightShowing { state, left_s }),
                }),
            })
        });
        // the nearest other vehicle in the object's line of travel (only that one is named)
        let ahead = heading.and_then(|heading| {
            let from = [pos.x, pos.y];
            let player = self.player.iter().map(|p| (Target::Player, &p.vehicle));
            let placed = self
                .placed
                .iter()
                .map(|p| (Target::Placed(p.uid), &p.vehicle));
            let cars = traffic
                .into_iter()
                .flat_map(|t| t.cars.iter().map(|c| (Target::Traffic(c.id), &c.vehicle)));
            player
                .chain(placed)
                .chain(cars)
                .filter(|(other, _)| *other != target)
                .filter_map(|(_, v)| {
                    let to = [v.position.x, v.position.y];
                    ahead_m(from, heading, to, AHEAD_REACH_M, AHEAD_HALF_WIDTH_M)
                        .map(|far| (v, far))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(v, far)| (vehicle_name(v), far))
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

    /// What the markers' watch reads of `target` after the frame: its speed, its forward
    /// acceleration and whether it skids (not the whole physics reading), whether a
    /// passenger door is open (as the passengers see the doors), and for the player's
    /// vehicle whether it stands at the stop of its duty. None for an object that is no
    /// vehicle. Reads only.
    pub(in crate::devtools) fn dev_marker_input(&self, target: Target) -> Option<MarkerInput<'_>> {
        let v = self.dev_vehicle(target)?;
        let motion = v.motion();
        let at_stop = self
            .session
            .duty
            .as_ref()
            .filter(|_| target == Target::Player)
            .map(|d| {
                let stop = d
                    .trips
                    .get(d.trip_index)
                    .and_then(|trip| trip.stops.get(d.next_stop))
                    .map(|s| s.name.as_str());
                (d.at_stop, stop)
            });
        Some(MarkerInput {
            speed_ms: motion.speed,
            // (the body's acceleration: x right, y forward, z up)
            forward_accel: motion.a_trans.y,
            skidding: v.rigid().map(|rb| rb.skidding()),
            doors_open: Some(PlayerDuty::doors_open(v)),
            at_stop,
        })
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
        let Some(chosen) = self.dev_scenery(key, |o| o.ty.clone()) else {
            return Err("the object is gone".to_string());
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
        let programs = recompile_scenery(&slots, &self.args.root)?;
        // the types first: an object a tile makes from now on (on a loading thread) takes
        // the new program; then every placed object of these types, by its type, whichever
        // program it ran (one a tile made before the reload and placed after it is reached
        // by the next reload)
        for ((slot, _), new) in slots.iter().zip(programs) {
            slot.replace(new);
        }
        let slot_of = |ty: &Arc<crate::world::scene::ObjectType>| {
            types
                .iter()
                .find(|t| Arc::ptr_eq(t, ty))
                .and_then(|t| t.program.as_ref())
        };
        let mut objects = 0usize;
        for o in w.scripted.lock().iter_mut() {
            if let Some(slot) = slot_of(&o.ty) {
                give_new_program(&mut o.inst, slot);
                objects += 1;
            }
        }
        // (a lamp's script is shared by the copies of the lamp list: once each)
        let lamps: Vec<(
            Arc<parking_lot::Mutex<omsi_sim::scenery::SceneryInstance>>,
            Arc<crate::world::scene::ObjectType>,
        )> = w
            .light_objects
            .lock()
            .iter()
            .filter_map(|l| Some((l.script.clone()?, l.script_type.clone()?)))
            .collect();
        let mut seen: std::collections::HashSet<
            *const parking_lot::Mutex<omsi_sim::scenery::SceneryInstance>,
        > = std::collections::HashSet::new();
        for (lamp, ty) in lamps {
            if let Some(slot) = slot_of(&ty) {
                if seen.insert(Arc::as_ptr(&lamp)) {
                    give_new_program(&mut lamp.lock(), slot);
                    objects += 1;
                }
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
                kind: Kind::Player,
                name: vehicle_name(&p.vehicle),
                distance_m: far(p.vehicle.position),
            });
        }
        for p in &self.placed {
            all.push(TargetInfo {
                target: Target::Placed(p.uid),
                kind: Kind::Placed,
                name: vehicle_name(&p.vehicle),
                distance_m: far(p.vehicle.position),
            });
        }
        if let Some(t) = self.session.traffic.as_ref() {
            for car in &t.cars {
                all.push(TargetInfo {
                    target: Target::Traffic(car.id),
                    kind: Kind::Traffic,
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
                    kind: Kind::Object,
                    name: file_name(&o.ty.sco.path),
                    distance_m: far(o.pos),
                });
            }
        }
        order_targets(all, MOST_OF_A_KIND)
    }

    /// The Setvar page of `target` (none when it is no vehicle, or not there).
    pub(in crate::devtools) fn dev_read_setvars(&self, target: Target) -> Option<SetvarReading> {
        match target {
            Target::Scenery(_) => None,
            _ => self.dev_vehicle(target).map(read_setvars),
        }
    }

    /// Make `page` the Constants page of `target`'s scripts (no lines when it is not
    /// there). Only a change of the object or of its program makes the lines again.
    pub(in crate::devtools) fn dev_read_constfiles(&self, target: Target, page: &mut ConstPage) {
        let read = match target {
            Target::Scenery(key) => self
                .dev_scenery(key, |o| read_constfiles(page, target, &o.inst.program))
                .is_some(),
            _ => match self.dev_vehicle(target) {
                Some(v) => {
                    read_constfiles(page, target, &v.ty.program.current());
                    true
                }
                None => false,
            },
        };
        if !read {
            page.clear();
        }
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
            Target::Player | Target::Placed(_) | Target::Traffic(_) => {
                match self.dev_vehicle(target) {
                    Some(v) => read_vehicle(v, sample, now),
                    // (on foot, or before the vehicle is there: nothing to show, and no
                    // other object to fall back to)
                    None if target == Target::Player => sample.clear(),
                    None => return false,
                }
            }
            Target::Scenery(key) => {
                let read = self.dev_scenery(key, |o| {
                    let program = &o.inst.program;
                    let reading = Reading {
                        // (the type's slot, as a vehicle's: the same after a script reload,
                        // whose variables are the same ones)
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
                    read_writers(&o.inst.vm, program, sample);
                    sample.take_system(system_values(&o.inst.host));
                });
                if read.is_none() {
                    return false;
                }
            }
        }
        true
    }
}
