//! The objects of the running game the inspector can look at, and the reading of one:
//! the player's vehicle, the vehicles placed, the AI traffic's and the scenery objects with
//! scripts. The readings change nothing; the one write is a command's (`apply_to`), which
//! the game makes at the start of a frame.

use super::super::domain::edit::Outcome;
use super::super::domain::inspect::{
    order_targets, scenery_key, Reading, Sample, Target, TargetInfo,
};
use super::super::interface::output::{App, Traffic};
use glam::DVec3;
use omsi_devtools_proto::{Command, VarValue};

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
        program: std::sync::Arc::as_ptr(program) as usize,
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

impl App {
    /// Apply `command` to the object `target`. The game calls it at one point only, the
    /// start of a frame, before the input and the scripts of that frame.
    pub(in crate::devtools) fn dev_apply(&mut self, target: Target, command: &Command) -> Outcome {
        match target {
            Target::Player => match self.player.as_mut() {
                Some(p) => apply_to(&mut p.vehicle, command),
                None => Outcome::Gone,
            },
            Target::Placed(uid) => match self.placed.iter_mut().find(|p| p.uid == uid) {
                Some(p) => apply_to(&mut p.vehicle, command),
                None => Outcome::Gone,
            },
            Target::Traffic(id) => {
                let car = self
                    .session
                    .traffic
                    .as_mut()
                    .and_then(|t| car_index(t, id).map(|i| &mut t.cars[i]));
                match car {
                    Some(car) => apply_to(&mut car.vehicle, command),
                    None => Outcome::Gone,
                }
            }
            Target::Scenery(key) => {
                let Some(w) = self.world.as_ref() else {
                    return Outcome::Gone;
                };
                let mut scripted = w.scripted.lock();
                match scripted.iter_mut().find(|o| scenery_key(o.pos) == key) {
                    Some(o) => apply_to(&mut o.inst, command),
                    None => Outcome::Gone,
                }
            }
        }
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
                    .and_then(|t| car_index(t, id).map(|i| &t.cars[i]));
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
