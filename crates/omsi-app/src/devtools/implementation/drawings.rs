//! The drawings over the world: what the simulation left after the frame, copied into a
//! sketch around the camera and laid onto the picture by the camera's own matrix. They are
//! made only while one is on, and read only.

use super::super::domain::drawings::{
    sketch_lanes, sketch_masses, sketch_wheels, spline_middle, BodyMass, Drawing, Drawings,
    LaneShape, Picture, Sketch, Way, WheelForce,
};
use super::super::domain::inspect::Target;
use super::super::interface::output::App;
use glam::{DVec3, Mat4, Vec3};

/// A drawing cut short: the sketch holds no more lines.
const CUT: &str = "Not all drawn: too many lines; switch another drawing off";
/// Why a drawing that is on shows nothing: the picture is not one window's.
const NOT_THIS_VIEW: &str = "Not drawn with three screens or a headset";

/// The Forces drawing of a vehicle: none when it does not run on a rigid body.
const NO_RIGID_BODY: &str = "Only a vehicle on its rigid body (the player's) has tyre forces";

/// The Centre of gravity drawing of a vehicle: none when it does not run on a rigid body.
const NO_MASS: &str =
    "Only a vehicle on its rigid body (the player's) is drawn with its centre of gravity";

/// The Lanes drawing without a traffic network.
const NO_NETWORK: &str = "No traffic network is loaded";

/// How far from the camera the lanes are drawn, m.
const LANES_REACH_M: f64 = 120.0;
/// How far from a vehicle a street lane still counts as the one it is on, m (as on the
/// World page).
const ON_LANE_M: f64 = 60.0;

/// The stretch of `points` that comes within `reach` of `c` in plan, by their places: from
/// the point before the first one within reach to the point after the last one (empty
/// when no point is).
pub fn near_stretch(points: &[DVec3], c: glam::DVec2, reach: f64) -> std::ops::Range<usize> {
    let within = |p: &DVec3| (p.truncate() - c).length() <= reach;
    match (
        points.iter().position(within),
        points.iter().rposition(within),
    ) {
        (Some(first), Some(last)) => first.saturating_sub(1)..(last + 2).min(points.len()),
        _ => 0..0,
    }
}

/// A point of a body's frame (x right, y forward, z up, from its model origin) in the
/// world, the body standing at `origin` turned by `rotation`.
fn body_point(origin: DVec3, rotation: &Mat4, p: Vec3) -> DVec3 {
    origin + rotation.transform_vector3(p).as_dvec3()
}

/// Where a wheel's tyre stands, in the world: the hub, which the spring pushed up into the
/// body, a radius down; a wheel in the air hangs no further than its droop.
fn wheel_contact(w: &omsi_sim::physics::RigidWheel, origin: DVec3, rotation: &Mat4) -> DVec3 {
    let z = w.compression().max(-omsi_sim::physics::DROOP) - w.radius();
    body_point(origin, rotation, w.attach() + Vec3::Z * z)
}

/// The wheels of a body for the Forces drawing.
fn body_wheels(
    rb: &omsi_sim::physics::RigidBody,
    origin: DVec3,
    rotation: Mat4,
    out: &mut Vec<WheelForce>,
) {
    let up = rotation
        .transform_vector3(Vec3::Z)
        .normalize_or_zero()
        .as_dvec3();
    for w in rb.wheels() {
        let contact = wheel_contact(w, origin, &rotation);
        let (s, c) = w.steer().sin_cos();
        let rolling = rotation
            .transform_vector3(Vec3::new(s, c, 0.0))
            .normalize_or_zero()
            .as_dvec3();
        out.push(WheelForce {
            contact,
            up,
            rolling,
            load_n: w.load(),
            on_ground: w.on_ground(),
            slipping: w.slipping(),
            locked: w.locked(),
        });
    }
}

/// The wheels of a vehicle and of its coupled parts that run on a body of their own, as
/// the physics left them; none when the vehicle has no rigid body.
pub fn wheel_forces(v: &omsi_sim::VehicleInstance) -> Option<Vec<WheelForce>> {
    let rb = v.rigid()?;
    let mut out = Vec::new();
    body_wheels(rb, v.position, v.body_rotation(), &mut out);
    for part in &v.trailers {
        if let Some(rb) = part.rigid() {
            body_wheels(rb, part.position, part.body_rotation(), &mut out);
        }
    }
    Some(out)
}

/// A body for the Centre of gravity drawing.
fn body_mass(rb: &omsi_sim::physics::RigidBody, origin: DVec3, rotation: Mat4) -> BodyMass {
    let axis = |v: Vec3| rotation.transform_vector3(v).normalize_or_zero().as_dvec3();
    BodyMass {
        cog: body_point(origin, &rotation, rb.cog()),
        empty: body_point(origin, &rotation, rb.empty_cog()),
        axes: [axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z)],
        mass_kg: rb.mass(),
        ground_z: rb
            .wheels()
            .iter()
            .map(|w| wheel_contact(w, origin, &rotation).z)
            .reduce(f64::min),
    }
}

/// The bodies of a vehicle and of its coupled parts that run on a body of their own; none
/// when the vehicle has no rigid body.
pub fn body_masses(v: &omsi_sim::VehicleInstance) -> Option<Vec<BodyMass>> {
    let rb = v.rigid()?;
    let mut out = vec![body_mass(rb, v.position, v.body_rotation())];
    for part in &v.trailers {
        if let Some(rb) = part.rigid() {
            out.push(body_mass(rb, part.position, part.body_rotation()));
        }
    }
    Some(out)
}

impl App {
    /// The drawings that are on of this frame, on the picture, and per drawing why it shows
    /// nothing when it does. The chosen object (`target`) is the one the vehicle's drawings
    /// are of. Reads only.
    pub(in crate::devtools) fn dev_drawings(
        &self,
        drawings: Drawings,
        target: Target,
    ) -> (Option<Picture>, Vec<Option<&'static str>>) {
        let mut none = vec![None; Drawing::ALL.len()];
        let on: Vec<Drawing> = Drawing::ALL
            .into_iter()
            .filter(|d| drawings.is_on(*d))
            .collect();
        // (the tools are drawn on the centre screen of three; its camera is not the
        // window's, nor a headset's eyes)
        let view = self
            .camera
            .as_ref()
            .zip(self.dev_units())
            .filter(|_| !self.settings.triple_screen() && !self.settings.vr_requested());
        let Some((camera, (size, _))) = view else {
            for d in on {
                none[d.index()] = Some(NOT_THIS_VIEW);
            }
            return (None, none);
        };
        let mut sketch = Sketch::new(camera.position);
        for d in on {
            let drawn = match d {
                Drawing::Forces => self.dev_sketch_forces(target, &mut sketch),
                Drawing::Mass => self.dev_sketch_masses(target, &mut sketch),
                Drawing::Lanes => self.dev_sketch_lanes(target, camera.position, &mut sketch),
            };
            if let Err(why) = drawn {
                none[d.index()] = Some(why);
            } else if sketch.is_full() {
                none[d.index()] = Some(CUT);
            }
        }
        let aspect = size.x / size.y.max(1.0);
        let picture = sketch.project(camera.view_proj(aspect, camera.position));
        (Some(picture), none)
    }

    /// The Forces drawing of the chosen vehicle.
    fn dev_sketch_forces(&self, target: Target, sketch: &mut Sketch) -> Result<(), &'static str> {
        let v = self.dev_vehicle(target).ok_or(NO_RIGID_BODY)?;
        let wheels = wheel_forces(v).ok_or(NO_RIGID_BODY)?;
        sketch_wheels(sketch, &wheels);
        Ok(())
    }

    /// The Centre of gravity drawing of the chosen vehicle.
    fn dev_sketch_masses(&self, target: Target, sketch: &mut Sketch) -> Result<(), &'static str> {
        let v = self.dev_vehicle(target).ok_or(NO_MASS)?;
        let bodies = body_masses(v).ok_or(NO_MASS)?;
        sketch_masses(sketch, &bodies);
        Ok(())
    }

    /// The Lanes drawing: the lanes within reach of the camera, nearest first, and the
    /// middle lines of the splines they were laid along.
    fn dev_sketch_lanes(
        &self,
        target: Target,
        camera: DVec3,
        sketch: &mut Sketch,
    ) -> Result<(), &'static str> {
        let t = self.session.traffic.as_ref().ok_or(NO_NETWORK)?;
        let net = &t.net;
        let c = camera.truncate();
        // the chosen vehicle's lane: an AI vehicle's own, another's the nearest street lane
        let chosen = match target {
            Target::Traffic(id) => t
                .cars
                .iter()
                .find(|car| car.id == id)
                .map(|car| car.state.lane),
            Target::Scenery(_) => None,
            _ => self.dev_vehicle(target).and_then(|v| {
                net.nearest_lane(v.position, omsi_sim::traffic::LaneKind::Street)
                    .filter(|(_, _, d)| *d <= ON_LANE_M)
                    .map(|(lane, _, _)| lane)
            }),
        };
        let mut near: Vec<(f64, usize)> = net
            .lanes_near(c, LANES_REACH_M)
            .into_iter()
            .filter_map(|i| {
                let l = net.lanes.get(i)?;
                let d = l
                    .points
                    .iter()
                    .map(|p| (p.truncate() - c).length())
                    .fold(f64::INFINITY, f64::min);
                (d <= LANES_REACH_M).then_some((d, i))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut lanes = Vec::with_capacity(near.len());
        let mut middles = Vec::new();
        let mut splines = std::collections::HashSet::new();
        for (_, i) in near {
            let l = &net.lanes[i];
            let stretch = near_stretch(&l.points, c, LANES_REACH_M);
            let points = &l.points[stretch.clone()];
            // (a spline's lanes all lie along it: its middle line once, from the first)
            if let Some(key) = l.key.filter(|_| l.source == 1) {
                if splines.insert((key.tile, key.id)) {
                    if let Some(headings) = l.headings.get(stretch.clone()) {
                        middles.push(spline_middle(points, headings, l.offset, l.reversed));
                    }
                }
            }
            lanes.push(LaneShape {
                points: points.to_vec(),
                way: match l.kind {
                    omsi_sim::traffic::LaneKind::Street => Way::Street,
                    omsi_sim::traffic::LaneKind::Sidewalk => Way::Pavement,
                    omsi_sim::traffic::LaneKind::Rail => Way::Rail,
                    omsi_sim::traffic::LaneKind::Air => Way::Flight,
                },
                chosen: chosen == Some(i),
            });
        }
        // (the chosen vehicle's lane over the others)
        lanes.sort_by_key(|l| l.chosen);
        sketch_lanes(sketch, &lanes, &middles);
        Ok(())
    }
}
