//! The objects of the running game the inspector can look at, and the reading of one:
//! the player's vehicle, the vehicles placed, the AI traffic's and the scenery objects with
//! scripts. All of it reads; nothing here changes an object.

use super::super::domain::inspect::{
    order_targets, scenery_key, Reading, Sample, Target, TargetInfo,
};
use super::super::interface::output::App;
use glam::DVec3;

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

impl App {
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
