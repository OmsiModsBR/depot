//! The drawings over the world: what the simulation left after the frame, copied into a
//! sketch around the camera and laid onto the picture by the camera's own matrix. They are
//! made only while one is on, and read only.

use super::super::domain::drawings::{
    sketch_lanes, sketch_masses, sketch_paths, sketch_shapes, sketch_wheels, spline_middle, AiPath,
    BodyMass, Drawing, Drawings, LaneShape, Picture, Shape, ShapeKind, Sketch, WheelForce,
    PATH_AHEAD_M,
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

/// The AI paths drawing without AI traffic.
const NO_AI: &str = "No AI vehicle is near the camera";

/// How far from the camera the AI vehicles' ways are drawn, m, and how many at most (the
/// nearest).
const PATHS_REACH_M: f64 = 150.0;
const PATHS_MOST: usize = 60;

/// The Collision shapes drawing without a map.
const NO_MAP: &str = "No map is loaded";
/// The Collision shapes drawing with nothing to draw.
const NO_SHAPE: &str = "No collision shape is near the camera";

/// How far from the camera the collision boxes are drawn, m, and how many at most (the
/// nearest).
const SHAPES_REACH_M: f64 = 40.0;
const SHAPES_MOST: usize = 800;

/// A box of the collisions as the drawing shows it.
/// Whether the collisions still test `b`: not one of the posts in `knocked` (the map ids
/// of the posts the player's vehicle knocked over, which it no longer collides with).
pub fn still_collides(b: &omsi_sim::collision::Obb, knocked: &[i64]) -> bool {
    !(b.id >= 0 && knocked.contains(&b.id))
}

pub fn shape_of(b: &omsi_sim::collision::Obb, kind: ShapeKind) -> Shape {
    Shape {
        corners: b.corners(),
        z0: b.z0,
        z1: b.z1,
        kind,
    }
}

/// The way along `lanes` from `s` metres along lane `lane`, then along each of `then` in
/// turn, `ahead` metres long at most: their points, the first where the way starts. Metres
/// are counted as the traffic counts them, along each lane only: going over from a lane's
/// end to the next one's start costs none, however far apart they lie.
pub fn way_along(
    lanes: &[omsi_sim::traffic::Lane],
    lane: usize,
    s: f32,
    then: &[usize],
    ahead: f64,
) -> Vec<DVec3> {
    walk(lanes, lane, s, then, ahead).0
}

/// The point `m` metres on along the way of [`way_along`], and the way's direction there:
/// where a vehicle waits that many metres ahead. None when its lanes end before.
pub fn wait_point(
    lanes: &[omsi_sim::traffic::Lane],
    lane: usize,
    s: f32,
    then: &[usize],
    m: f64,
) -> Option<(DVec3, DVec3)> {
    let (way, reached) = walk(lanes, lane, s, then, m);
    let at = *way.last()?;
    let dir = way
        .windows(2)
        .rev()
        .map(|w| w[1] - w[0])
        .find(|d| d.length() > 1e-9)?;
    reached.then(|| (at, dir.normalize()))
}

/// The walk of [`way_along`], and whether it went all of `ahead` (false when the lanes
/// ended first).
fn walk(
    lanes: &[omsi_sim::traffic::Lane],
    lane: usize,
    s: f32,
    then: &[usize],
    ahead: f64,
) -> (Vec<DVec3>, bool) {
    let mut out = Vec::new();
    let Some(first) = lanes.get(lane) else {
        return (out, false);
    };
    let mut left = ahead;
    // (the start: the point `s` along the first lane)
    let s = s.max(0.0);
    // (`dist` grows along the lane: the first point past `s`, by halves)
    let k = first.dist.partition_point(|d| *d <= s);
    match k {
        0 => out.extend(first.points.first().copied()),
        k if k >= first.points.len() => out.extend(first.points.last().copied()),
        k => {
            let (d0, d1) = (first.dist[k - 1], first.dist[k]);
            let t = ((s - d0) / (d1 - d0).max(1e-6)) as f64;
            out.push(first.points[k - 1].lerp(first.points[k], t));
        }
    }
    if out.is_empty() {
        return (out, false);
    }
    let rest = first.points.get(k..).unwrap_or(&[]);
    let lanes_then = then
        .iter()
        .filter_map(|i| lanes.get(*i))
        .map(|l| &l.points[..]);
    // (the first lane goes on from where the vehicle is; each lane after it starts at
    // its own first point, reached without a metre)
    for (n, points) in std::iter::once(rest).chain(lanes_then).enumerate() {
        for (i, p) in points.iter().enumerate() {
            if n > 0 && i == 0 {
                out.push(*p);
                continue;
            }
            let last = *out.last().expect("the start is in");
            let step = (*p - last).length();
            if step >= left {
                out.push(last.lerp(*p, left / step.max(1e-9)));
                return (out, true);
            }
            left -= step;
            out.push(*p);
        }
    }
    (out, false)
}

/// The stretch of `points` that comes within `reach` of `c` in plan, by their places: from
/// the point before the first one within reach to the point after the last one (empty
/// when no point is); and how near its nearest point comes (infinite without points). One
/// walk along the points gives both.
pub fn near_stretch(points: &[DVec3], c: glam::DVec2, reach: f64) -> (std::ops::Range<usize>, f64) {
    let mut nearest = f64::INFINITY;
    let mut within: Option<(usize, usize)> = None;
    for (i, p) in points.iter().enumerate() {
        let d = (p.truncate() - c).length();
        nearest = nearest.min(d);
        if d <= reach {
            within = Some((within.map_or(i, |(first, _)| first), i));
        }
    }
    let stretch = match within {
        Some((first, last)) => first.saturating_sub(1)..(last + 2).min(points.len()),
        None => 0..0,
    };
    (stretch, nearest)
}

/// A point of a body's frame (x right, y forward, z up, from its model origin) in the
/// world, the body standing at `origin` turned by `rotation`.
fn body_point(origin: DVec3, rotation: &Mat4, p: Vec3) -> DVec3 {
    origin + rotation.transform_vector3(p).as_dvec3()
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
        // (where the tyre stands: the hub, which the spring pushed up into the body, a
        // radius down; a wheel in the air hangs no further than its droop)
        let z = w.compression().max(-omsi_sim::physics::DROOP) - w.radius();
        let contact = body_point(origin, &rotation, w.attach() + Vec3::Z * z);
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
    let mut wheels = Vec::new();
    body_wheels(rb, origin, rotation, &mut wheels);
    let axis = |v: Vec3| rotation.transform_vector3(v).normalize_or_zero().as_dvec3();
    BodyMass {
        cog: body_point(origin, &rotation, rb.cog()),
        empty: body_point(origin, &rotation, rb.empty_cog()),
        axes: [axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z)],
        mass_kg: rb.mass(),
        ground_z: wheels.iter().map(|w| w.contact.z).reduce(f64::min),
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

/// The lanes an AI vehicle chose for after its own, or its route's.
fn then_lanes(st: &omsi_sim::traffic::AiState) -> Vec<usize> {
    let mut then: Vec<usize> = st.planned_next.into_iter().collect();
    then.extend(st.ahead.iter().copied());
    if then.is_empty() {
        then.extend(st.route.iter().skip(st.route_index + 1).copied());
    }
    then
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
                Drawing::Paths => self.dev_sketch_paths(target, camera.position, &mut sketch),
                Drawing::Collision => self.dev_sketch_shapes(camera.position, &mut sketch),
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
                net.nearest_lane_near(v.position, omsi_sim::traffic::LaneKind::Street)
                    .filter(|(_, _, d)| *d <= ON_LANE_M)
                    .map(|(lane, _, _)| lane)
            }),
        };
        let mut near: Vec<(f64, usize, std::ops::Range<usize>)> = net
            .lanes_near(c, LANES_REACH_M)
            .into_iter()
            .filter_map(|i| {
                let (stretch, d) = near_stretch(&net.lanes.get(i)?.points, c, LANES_REACH_M);
                (d <= LANES_REACH_M).then_some((d, i, stretch))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut lanes = Vec::with_capacity(near.len());
        let mut middles = Vec::new();
        let mut splines = std::collections::HashSet::new();
        for (_, i, stretch) in near {
            let l = &net.lanes[i];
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
                kind: l.kind,
                chosen: chosen == Some(i),
            });
        }
        // (the chosen vehicle's lane over the others)
        lanes.sort_by_key(|l| l.chosen);
        sketch_lanes(sketch, &lanes, &middles);
        Ok(())
    }

    /// The AI paths drawing: the ways of the AI vehicles nearest the camera.
    fn dev_sketch_paths(
        &self,
        target: Target,
        camera: DVec3,
        sketch: &mut Sketch,
    ) -> Result<(), &'static str> {
        let t = self.session.traffic.as_ref().ok_or(NO_AI)?;
        let mut near: Vec<(f64, usize)> = t
            .cars
            .iter()
            .enumerate()
            .map(|(i, c)| ((c.vehicle.position - camera).length(), i))
            .filter(|(d, _)| *d <= PATHS_REACH_M)
            .collect();
        if near.is_empty() {
            return Err(NO_AI);
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(PATHS_MOST);
        let lanes = &t.net.lanes;
        let mut paths: Vec<AiPath> = near
            .into_iter()
            .map(|(_, i)| {
                let c = &t.cars[i];
                let st = &c.state;
                // the way it drives: the lane it moves over to while it changes lanes, else
                // its own; then the lanes it chose for after it, or its route's
                let way = match st.change.as_ref() {
                    Some(change) => {
                        way_along(lanes, change.to, change.s_to, &st.change_plan, PATH_AHEAD_M)
                    }
                    None => way_along(lanes, st.lane, st.s, &then_lanes(st), PATH_AHEAD_M),
                };
                // where it waits: the line it gives way at, or the light it stopped for, so
                // many metres on along its lanes as the traffic counts them
                let wait = c
                    .wait_at
                    .filter(|_| c.yielding || c.held)
                    .or(c.light_at.filter(|_| c.light_hold))
                    .and_then(|m| {
                        let then = then_lanes(st);
                        wait_point(lanes, st.lane, st.s, &then, f64::from(m))
                    });
                let lead = c
                    .lead_car
                    .and_then(|id| t.cars.iter().find(|o| o.id == id))
                    .map(|o| o.vehicle.position);
                AiPath {
                    way,
                    wait,
                    lead,
                    at: c.vehicle.position,
                    chosen: target == Target::Traffic(c.id),
                }
            })
            .collect();
        // (the chosen vehicle's over the others)
        paths.sort_by_key(|p| p.chosen);
        sketch_paths(sketch, &paths);
        Ok(())
    }

    /// The Collision shapes drawing: the boxes of the scenery's collisions, of the AI
    /// vehicles and of the player's vehicle within reach of the camera, nearest first.
    fn dev_sketch_shapes(&self, camera: DVec3, sketch: &mut Sketch) -> Result<(), &'static str> {
        let world = self.world.as_ref().ok_or(NO_MAP)?;
        let reach = omsi_sim::collision::Obb::point(camera, SHAPES_REACH_M);
        let mut shapes: Vec<(f64, Shape)> = Vec::new();
        let mut add = |b: &omsi_sim::collision::Obb, kind: ShapeKind| {
            let d = (b.center - camera.truncate()).length() - b.radius();
            if d <= SHAPES_REACH_M {
                shapes.push((d.max(0.0), shape_of(b, kind)));
            }
        };
        // posts the player's vehicle knocked over: it no longer collides with them, and the
        // scene has laid them down
        let knocked: &[i64] = self.player.as_ref().map_or(&[], |p| &p.vehicle.knocked[..]);
        // (queried under the lock, which is let go before anything is drawn)
        let near = world.collision.lock().obstacles_near(&reach);
        for b in near {
            if !still_collides(&b, knocked) {
                continue;
            }
            let kind = if b.pole.is_some() {
                ShapeKind::Pole
            } else {
                ShapeKind::Solid
            };
            add(&b, kind);
        }
        if let Some(t) = self.session.traffic.as_ref() {
            for b in t.boxes(camera, SHAPES_REACH_M + 20.0) {
                add(&b, ShapeKind::Vehicle);
            }
        }
        // the player's vehicle: its body's box, and its coupled parts' that have a body
        if let Some(p) = self.player.as_ref() {
            let v = &p.vehicle;
            if let (Some(rb), Some(bb)) = (v.rigid(), v.ty.def.bounding_box) {
                add(&rb.body_box(bb), ShapeKind::Own);
            }
            for part in &v.trailers {
                if let (Some(rb), Some(bb)) = (part.rigid(), part.ty.def.bounding_box) {
                    add(&rb.body_box(bb), ShapeKind::Own);
                }
            }
        }
        if shapes.is_empty() {
            return Err(NO_SHAPE);
        }
        // (the nearest first, so that the line cap leaves out the farthest)
        if shapes.len() > SHAPES_MOST {
            shapes.select_nth_unstable_by(SHAPES_MOST, |a, b| a.0.total_cmp(&b.0));
            shapes.truncate(SHAPES_MOST);
        }
        shapes.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        sketch_shapes(sketch, shapes.iter().map(|(_, s)| s));
        Ok(())
    }
}
