//! The objects of the running game the inspector can look at, and the reading of one:
//! the player's vehicle, the vehicles placed, the AI traffic's and the scenery objects with
//! scripts. The readings change nothing; the one write is a command's (`apply_to_vehicle`,
//! `apply_to_scenery`), which the game makes at the start of a frame.

use super::super::domain::edit::Outcome;
use super::super::domain::inspect::{
    order_targets, scenery_key, Reading, Sample, Target, TargetInfo,
};
use super::super::interface::output::App;
use glam::DVec3;
use omsi_devtools_proto::{Command, VarValue};
use std::sync::Arc;

/// The most objects of one kind the list offers (the nearest ones).
const MOST_OF_A_KIND: usize = 60;
/// How far from the camera a scenery object is still listed, in metres.
const SCENERY_REACH_M: f64 = 400.0;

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

    /// The vehicle `target` is, when it is one and still there.
    fn dev_vehicle(&self, target: Target) -> Option<&omsi_sim::VehicleInstance> {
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
    /// are (with their coupled parts) and those the traffic and the timetable draw their
    /// vehicles from. The
    /// player's copy of a bus and the traffic's are two types of one file.
    fn dev_types_of(&self, paths: &[std::path::PathBuf]) -> Vec<Arc<omsi_sim::VehicleType>> {
        let mut types: Vec<Arc<omsi_sim::VehicleType>> = Vec::new();
        let mut take = |ty: &Arc<omsi_sim::VehicleType>| {
            if paths.contains(&ty.def.path) && !types.iter().any(|t| Arc::ptr_eq(t, ty)) {
                types.push(ty.clone());
            }
        };
        let mut vehicle = |v: &omsi_sim::VehicleInstance| {
            take(&v.ty);
            for part in &v.trailers {
                take(&part.ty);
            }
        };
        if let Some(p) = self.player.as_ref() {
            vehicle(&p.vehicle);
        }
        for p in &self.placed {
            vehicle(&p.vehicle);
        }
        if let Some(t) = self.session.traffic.as_ref() {
            for car in &t.cars {
                vehicle(&car.vehicle);
            }
            for ty in &t.types {
                take(&ty.0);
            }
            for ty in t.trailer_types.values().flatten() {
                take(ty);
            }
        }
        // (the timetable keeps its own: a bus it sends out later is of these)
        if let Some(sched) = self.session.schedule.as_ref() {
            for (ty, _, _) in sched.depots.values().flatten() {
                take(ty);
            }
            for (ty, _) in sched.trains.values().flatten().flatten() {
                take(ty);
            }
            for ty in sched.pools.values().flatten() {
                take(ty);
            }
            for ty in sched.fleet_reading.values() {
                take(ty);
            }
        }
        types
    }

    /// Compile the scripts of the vehicle `target` again from their files and put them in
    /// the running programs' place, for every loaded type of the same vehicle file and of
    /// its coupled parts' files, whole or not at all ([`reload_scripts`]). The vehicles keep
    /// their variables' values; no `{init}` runs again. Called at the start of a frame
    /// only. How many types changed.
    pub(in crate::devtools) fn dev_reload_scripts(
        &mut self,
        target: Target,
    ) -> Result<usize, String> {
        let Some(v) = self.dev_vehicle(target) else {
            return Err(match target {
                Target::Scenery(_) => "only a vehicle's".to_string(),
                _ => "the object is gone".to_string(),
            });
        };
        let mut paths = vec![v.ty.def.path.clone()];
        paths.extend(v.trailers.iter().map(|p| p.ty.def.path.clone()));
        let types = self.dev_types_of(&paths);
        reload_scripts(&types, &self.args.root)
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
                    program: std::sync::Arc::as_ptr(program) as usize,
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
