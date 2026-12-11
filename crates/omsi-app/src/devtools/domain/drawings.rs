//! The 3D page: drawings over the world, in the picture. Each is switched on by itself
//! ([`Drawings`]); once a frame the game copies what the simulation left of the objects
//! they show into a [`Sketch`] (world space, around the camera), which the camera's matrix
//! lays onto the picture ([`Sketch::project`]). Nothing here reads or writes the
//! simulation: the game hands over copies.

use glam::{DVec2, DVec3, Mat4, Vec2, Vec3, Vec4};
use omsi_sim::traffic::LaneKind;

/// A drawing the 3D page switches on or off. Its variants are in the order of
/// [`Drawing::ALL`], so that its number is its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Drawing {
    /// The load on each tyre of the chosen vehicle, as an arrow up from where it stands.
    Forces,
    /// The chosen vehicle's centre of gravity, with what it carries and without.
    Mass,
    /// The traffic's lanes around the camera and the middle lines of the splines they run
    /// along.
    Lanes,
    /// The way each AI vehicle near the camera is about to drive.
    Paths,
    /// The boxes the collisions test around the camera.
    Collision,
}

impl Drawing {
    pub const ALL: [Drawing; 5] = [
        Drawing::Forces,
        Drawing::Mass,
        Drawing::Lanes,
        Drawing::Paths,
        Drawing::Collision,
    ];

    /// Its place in [`Drawing::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The switch's text.
    pub fn label(self) -> &'static str {
        match self {
            Drawing::Forces => "Wheel forces",
            Drawing::Mass => "Centre of gravity",
            Drawing::Lanes => "Lanes and splines",
            Drawing::Paths => "AI paths",
            Drawing::Collision => "Collision shapes",
        }
    }

    /// The line under the switch: what is drawn.
    pub fn note(self) -> &'static str {
        match self {
            Drawing::Forces => {
                "The load on each tyre, an arrow up from where it stands: green grips, amber slips, red is locked"
            }
            Drawing::Mass => {
                "Where the body's mass is centred, with its mass; the hollow dot: the empty body's"
            }
            Drawing::Lanes => {
                "Lanes near the camera, arrows the way they run: streets grey, pavements green, rails brown; splines white; the chosen vehicle's lane yellow"
            }
            Drawing::Paths => {
                "The way each AI vehicle near the camera drives next; a red bar where it waits, a line to the vehicle it follows; the chosen one brighter"
            }
            Drawing::Collision => {
                "The boxes the collisions test near the camera: objects white, posts that break off amber, AI vehicles blue, the player's vehicle green"
            }
        }
    }
}

/// Which drawings are on. None at the start of a run; they stay as they are set for the
/// run, the panel open or closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawings {
    on: [bool; Drawing::ALL.len()],
}

impl Drawings {
    pub fn is_on(self, d: Drawing) -> bool {
        self.on[d.index()]
    }

    /// Switch `d` on when it is off, and off when it is on.
    pub fn flip(&mut self, d: Drawing) {
        let i = d.index();
        self.on[i] = !self.on[i];
    }

    /// Whether any drawing is on: with none, nothing is copied and nothing is drawn.
    pub fn any(self) -> bool {
        self.on.iter().any(|on| *on)
    }
}

/// What a mark of a drawing stands for, which gives its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// A tyre that grips.
    Grip,
    /// A tyre that spins or skids.
    Slip,
    /// A tyre a brake stopped.
    Locked,
    /// A wheel off the ground.
    Air,
    /// The way a wheel rolls (its steering).
    Rolling,
    /// A body's centre of gravity with what it carries.
    Mass,
    /// The empty body's centre of gravity.
    MassEmpty,
    /// A lane of the streets.
    Street,
    /// A lane of the pavements.
    Pavement,
    /// A lane of the rails.
    Rail,
    /// A flight path.
    Flight,
    /// The middle line of a spline.
    Spline,
    /// The lane the chosen vehicle is on.
    ChosenLane,
    /// The way an AI vehicle is about to drive.
    Path,
    /// The way the chosen AI vehicle is about to drive.
    ChosenPath,
    /// Where an AI vehicle waits (a red light, a vehicle with the right of way).
    Wait,
    /// From an AI vehicle to the one it follows.
    Lead,
    /// A box of the scenery's collisions (an object's box or a part of its mesh).
    Solid,
    /// A post that breaks off at its foot when a vehicle runs into it.
    Pole,
    /// An AI vehicle's box.
    Vehicle,
    /// The player's vehicle's box.
    Own,
}

/// A line in the world, relative to the sketch's origin (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line3 {
    pub a: Vec3,
    pub b: Vec3,
    pub ink: Ink,
    /// Pixels (the interface's units).
    pub width: f32,
}

/// A dot in the world, relative to the sketch's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark3 {
    pub at: Vec3,
    pub ink: Ink,
    /// Its radius, in pixels.
    pub radius: f32,
}

/// A short text at a point of the world, relative to the sketch's origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Label3 {
    pub at: Vec3,
    pub text: String,
    pub ink: Ink,
}

/// The most lines a sketch takes: what lies beyond is left out (the drawings are made
/// nearest first).
pub const LINES_MOST: usize = 12_000;
/// The most labels a sketch takes.
pub const LABELS_MOST: usize = 64;
/// The most dots a sketch takes.
pub const MARKS_MOST: usize = 2_000;

/// The drawings of a frame in the world, around `origin` (the camera), in f32 metres from
/// it: small numbers, as the renderer keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sketch {
    pub origin: DVec3,
    pub lines: Vec<Line3>,
    pub marks: Vec<Mark3>,
    pub labels: Vec<Label3>,
}

impl Sketch {
    pub fn new(origin: DVec3) -> Sketch {
        Sketch {
            origin,
            ..Default::default()
        }
    }

    fn rel(&self, p: DVec3) -> Vec3 {
        (p - self.origin).as_vec3()
    }

    /// Whether the sketch takes no more lines.
    pub fn is_full(&self) -> bool {
        self.lines.len() >= LINES_MOST
    }

    pub fn line(&mut self, a: DVec3, b: DVec3, ink: Ink, width: f32) {
        if self.is_full() {
            return;
        }
        let (a, b) = (self.rel(a), self.rel(b));
        self.lines.push(Line3 { a, b, ink, width });
    }

    /// The lines between the points `pts` in turn.
    pub fn polyline(&mut self, pts: &[DVec3], ink: Ink, width: f32) {
        self.polyline_raised(pts, DVec3::ZERO, ink, width);
    }

    /// The lines between the points `pts` in turn, each point moved by `by` (no copy of
    /// the points is made).
    pub fn polyline_raised(&mut self, pts: &[DVec3], by: DVec3, ink: Ink, width: f32) {
        for w in pts.windows(2) {
            self.line(w[0] + by, w[1] + by, ink, width);
        }
    }

    /// An arrow from `from` to `to`, its head two strokes back from the tip.
    pub fn arrow(&mut self, from: DVec3, to: DVec3, ink: Ink, width: f32) {
        let d = to - from;
        let length = d.length();
        if length < 1e-3 {
            return;
        }
        let dir = d / length;
        // (the head across the shaft, level where it can be: an arrow straight up spreads
        // its head along x)
        let side = dir.cross(DVec3::Z);
        let side = if side.length_squared() < 1e-6 {
            DVec3::X
        } else {
            side.normalize()
        };
        let head = (length * 0.25).min(0.35);
        self.line(from, to, ink, width);
        for s in [-1.0, 1.0] {
            self.line(to, to - dir * head + side * (head * 0.6 * s), ink, width);
        }
    }

    pub fn mark(&mut self, at: DVec3, ink: Ink, radius: f32) {
        if self.marks.len() >= MARKS_MOST {
            return;
        }
        let at = self.rel(at);
        self.marks.push(Mark3 { at, ink, radius });
    }

    pub fn label(&mut self, at: DVec3, text: String, ink: Ink) {
        if self.labels.len() >= LABELS_MOST {
            return;
        }
        let at = self.rel(at);
        self.labels.push(Label3 { at, text, ink });
    }

    /// The twelve edges of an upright box: its four corners in plan and the heights of its
    /// floor and top.
    pub fn upright_box(&mut self, corners: [DVec2; 4], z0: f64, z1: f64, ink: Ink, width: f32) {
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            for z in [z0, z1] {
                self.line(a.extend(z), b.extend(z), ink, width);
            }
            self.line(a.extend(z0), a.extend(z1), ink, width);
        }
    }

    /// The sketch on the picture of a camera whose view and projection are `view_proj`,
    /// relative to the sketch's origin (`Camera::view_proj(aspect, origin)`): in normalized
    /// device coordinates (x right, y up, -1..1 across the picture). What lies behind the
    /// camera is cut off; what lies wholly beside the picture is left out. The sketch is
    /// used up: its texts move into the picture (a sketch is made anew each frame).
    pub fn project(self, view_proj: Mat4) -> Picture {
        let clip = |p: Vec3| view_proj * p.extend(1.0);
        let mut lines = Vec::with_capacity(self.lines.len());
        for l in &self.lines {
            let Some((a, b)) = clip_segment(clip(l.a), clip(l.b)) else {
                continue;
            };
            lines.push(Line2 {
                a: ndc(a),
                b: ndc(b),
                ink: l.ink,
                width: l.width,
            });
        }
        let point = |p: Vec3| {
            let c = clip(p);
            (c.is_finite() && c.w > NEAR_W && c.x.abs() <= c.w * 1.05 && c.y.abs() <= c.w * 1.05)
                .then(|| ndc(c))
        };
        Picture {
            lines,
            marks: self
                .marks
                .iter()
                .filter_map(|m| {
                    point(m.at).map(|at| Mark2 {
                        at,
                        ink: m.ink,
                        radius: m.radius,
                    })
                })
                .collect(),
            labels: self
                .labels
                .into_iter()
                .filter_map(|l| {
                    point(l.at).map(|at| Label2 {
                        at,
                        text: l.text,
                        ink: l.ink,
                    })
                })
                .collect(),
        }
    }
}

/// How far in front of the camera a point must be to be drawn (m along the view).
const NEAR_W: f32 = 0.05;

fn ndc(c: Vec4) -> Vec2 {
    Vec2::new(c.x / c.w, c.y / c.w)
}

/// How far beside the picture a line is still drawn, in picture widths from its middle
/// (1 is its edge): a little past it, so that a line's end is never seen.
const SIDE_MARGIN: f32 = 1.1;

/// The part of the segment between the clip-space points `a` and `b` that shows: in front
/// of the camera and within the picture (with a small margin), or none when no part of it
/// does. A point with a value that is not a number or infinite (a vehicle whose physics
/// blew up) gives none.
pub fn clip_segment(a: Vec4, b: Vec4) -> Option<(Vec4, Vec4)> {
    if !(a.is_finite() && b.is_finite()) {
        return None;
    }
    // (cut against the near plane and the four sides, each `f(p) >= 0` inside and `f`
    // linear in clip space, so the cut is the line's own point there)
    let planes: [fn(Vec4) -> f32; 5] = [
        |p| p.w - NEAR_W,
        |p| SIDE_MARGIN * p.w - p.x,
        |p| SIDE_MARGIN * p.w + p.x,
        |p| SIDE_MARGIN * p.w - p.y,
        |p| SIDE_MARGIN * p.w + p.y,
    ];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for f in planes {
        let (fa, fb) = (f(a), f(b));
        if fa < 0.0 && fb < 0.0 {
            return None;
        }
        if fa < 0.0 {
            t0 = t0.max(fa / (fa - fb));
        } else if fb < 0.0 {
            t1 = t1.min(fa / (fa - fb));
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((a + (b - a) * t0, a + (b - a) * t1))
}

/// A line on the picture, in normalized device coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line2 {
    pub a: Vec2,
    pub b: Vec2,
    pub ink: Ink,
    pub width: f32,
}

/// A dot on the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark2 {
    pub at: Vec2,
    pub ink: Ink,
    pub radius: f32,
}

/// A text on the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Label2 {
    pub at: Vec2,
    pub text: String,
    pub ink: Ink,
}

/// The drawings of a frame on the picture, owned so that they can cross to the renderer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub lines: Vec<Line2>,
    pub marks: Vec<Mark2>,
    pub labels: Vec<Label2>,
}

/// A wheel of a vehicle on its rigid body as the Forces drawing shows it, copied from the
/// physics after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelForce {
    /// Where the tyre stands (the hub a radius down, along the body's up), world.
    pub contact: DVec3,
    /// The body's up, world.
    pub up: DVec3,
    /// The way the wheel rolls (the body's forward turned by its steering), world.
    pub rolling: DVec3,
    /// The force the ground carries of the wheel, N.
    pub load_n: f32,
    pub on_ground: bool,
    pub slipping: bool,
    pub locked: bool,
}

/// Newtons per metre of an arrow: a bus's wheel carries 20 to 60 kN, an arrow of 0.8 to
/// 2.4 m.
pub const LOAD_N_PER_M: f32 = 25_000.0;

/// How long the arrow of a load of `load_n` is, m (none: no load).
pub fn load_arrow_m(load_n: f32) -> f32 {
    if load_n.is_finite() {
        (load_n / LOAD_N_PER_M).clamp(0.0, 6.0)
    } else {
        0.0
    }
}

/// The colour of a wheel's marks.
pub fn wheel_ink(w: &WheelForce) -> Ink {
    if !w.on_ground {
        Ink::Air
    } else if w.locked {
        Ink::Locked
    } else if w.slipping {
        Ink::Slip
    } else {
        Ink::Grip
    }
}

/// The Forces drawing of `wheels`: per wheel a dot where it stands, the way it rolls, and
/// while it stands on the ground an arrow up as long as its load, with the load written at
/// its tip.
pub fn sketch_wheels(sketch: &mut Sketch, wheels: &[WheelForce]) {
    for w in wheels {
        let ink = wheel_ink(w);
        sketch.mark(w.contact, ink, 3.5);
        sketch.line(w.contact, w.contact + w.rolling * 0.8, Ink::Rolling, 1.5);
        if !w.on_ground {
            continue;
        }
        let length = load_arrow_m(w.load_n) as f64;
        if length <= 0.0 {
            continue;
        }
        let tip = w.contact + w.up * length;
        sketch.arrow(w.contact, tip, ink, 2.5);
        sketch.label(
            tip + w.up * 0.15,
            format!("{:.1} kN", w.load_n / 1000.0),
            ink,
        );
    }
}

/// A body of a vehicle on its rigid body as the Centre of gravity drawing shows it, copied
/// from the physics after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyMass {
    /// The centre of gravity with what the body carries, world.
    pub cog: DVec3,
    /// The empty body's (the file's `[cog]`), world.
    pub empty: DVec3,
    /// The body's right, forward and up, world.
    pub axes: [DVec3; 3],
    /// The body's mass with what it carries, kg.
    pub mass_kg: f32,
    /// The height of the lowest point its tyres stand on (none: it has no wheel).
    pub ground_z: Option<f64>,
}

/// How far the empty body's centre must lie from the loaded one's to be drawn apart, m.
const EMPTY_APART_M: f64 = 0.02;

/// The Centre of gravity drawing of `bodies`: per body a dot with its axes through it and
/// its mass written over it, a plumb line down to the ground its tyres stand on, and the
/// empty body's centre as a ring when the load moved it.
pub fn sketch_masses(sketch: &mut Sketch, bodies: &[BodyMass]) {
    for b in bodies {
        for axis in b.axes {
            sketch.line(b.cog - axis * 0.6, b.cog + axis * 0.6, Ink::Mass, 1.5);
        }
        if let Some(z) = b.ground_z.filter(|z| *z < b.cog.z) {
            sketch.line(b.cog, DVec3::new(b.cog.x, b.cog.y, z), Ink::Mass, 1.0);
            sketch.mark(DVec3::new(b.cog.x, b.cog.y, z), Ink::Mass, 2.5);
        }
        if (b.empty - b.cog).length() > EMPTY_APART_M {
            sketch.line(b.cog, b.empty, Ink::MassEmpty, 1.0);
            sketch.mark(b.empty, Ink::MassEmpty, 4.0);
        }
        sketch.mark(b.cog, Ink::Mass, 5.5);
        sketch.label(b.cog + b.axes[2] * 0.75, mass_text(b.mass_kg), Ink::Mass);
    }
}

/// A mass as the drawing writes it: in kilograms, as the Physics page does.
pub fn mass_text(kg: f32) -> String {
    format!("{:.0} kg", kg)
}

/// A lane of the traffic's network as the Lanes drawing shows it, copied from the network.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneShape {
    /// Its points, the way it runs, world.
    pub points: Vec<DVec3>,
    /// What it is for (its colour).
    pub kind: LaneKind,
    /// The chosen vehicle is on it.
    pub chosen: bool,
}

/// How far apart the arrows along a lane are, m.
pub const ARROW_EVERY_M: f64 = 10.0;
/// How long an arrow's strokes are, m.
const ARROW_M: f64 = 0.6;

/// The Lanes drawing of `lanes`, nearest first: each a line the way it runs with an arrow
/// head every [`ARROW_EVERY_M`], and the splines' middle lines `middles` over them.
pub fn sketch_lanes(sketch: &mut Sketch, lanes: &[LaneShape], middles: &[Vec<DVec3>]) {
    for m in middles {
        sketch.polyline(m, Ink::Spline, 1.0);
    }
    for l in lanes {
        let (ink, width) = if l.chosen {
            (Ink::ChosenLane, 3.0)
        } else {
            (
                match l.kind {
                    LaneKind::Street => Ink::Street,
                    LaneKind::Sidewalk => Ink::Pavement,
                    LaneKind::Rail => Ink::Rail,
                    LaneKind::Air => Ink::Flight,
                },
                1.5,
            )
        };
        sketch.polyline(&l.points, ink, width);
        // the arrows: one every so many metres along it, the first a half step in
        let mut next = ARROW_EVERY_M * 0.5;
        let mut along = 0.0;
        for w in l.points.windows(2) {
            let d = w[1] - w[0];
            let length = d.truncate().length();
            if length < 1e-6 {
                continue;
            }
            let dir = d / d.length();
            let side = DVec3::new(dir.y, -dir.x, 0.0).normalize_or_zero();
            while next <= along + length {
                let tip = w[0] + d * ((next - along) / length);
                for s in [-1.0, 1.0] {
                    sketch.line(
                        tip,
                        tip - dir * ARROW_M + side * (ARROW_M * s * 0.6),
                        ink,
                        width,
                    );
                }
                next += ARROW_EVERY_M;
            }
            along += length;
        }
        if sketch.is_full() {
            return;
        }
    }
}

/// The middle line of the spline a lane was laid along: each of its points moved back
/// across by the lane's `offset` (m, to the right of the spline's direction), which a lane
/// that runs against the spline (`reversed`) has to its left. `headings`: the lane's own,
/// degrees clockwise from north, a point each. Only the place in plan is undone: the
/// lane's height above the spline (its path's height, the curve's cant) is not kept in the
/// network, so the line stays at the lane's height.
pub fn spline_middle(
    points: &[DVec3],
    headings: &[f32],
    offset: f32,
    reversed: bool,
) -> Vec<DVec3> {
    let side = if reversed { -1.0 } else { 1.0 };
    points
        .iter()
        .zip(headings)
        .map(|(p, h)| {
            let (s, c) = (*h as f64).to_radians().sin_cos();
            // (the right of a heading: x east, y north)
            let right = DVec3::new(c, -s, 0.0);
            *p - right * (offset as f64 * side)
        })
        .collect()
}

/// An AI vehicle's way as the AI paths drawing shows it, copied from its driver.
#[derive(Clone, Debug, PartialEq)]
pub struct AiPath {
    /// The points it drives along next, from where it is, world.
    pub way: Vec<DVec3>,
    /// How far along its way it waits (m), when it does.
    pub wait_m: Option<f64>,
    /// Where the vehicle it follows stands, world.
    pub lead: Option<DVec3>,
    /// Where it stands, world.
    pub at: DVec3,
    /// It is the chosen object.
    pub chosen: bool,
}

/// How far ahead an AI vehicle's way is drawn, m.
pub const PATH_AHEAD_M: f64 = 90.0;
/// How high over the road the paths are drawn, m: over the lanes of the Lanes drawing.
const PATH_LIFT_M: f64 = 0.3;

/// The point `m` metres along `way`, measured as the traffic measures its lanes (slopes
/// included), with the way's direction there (none when the
/// way is shorter, or has no length).
pub fn along(way: &[DVec3], m: f64) -> Option<(DVec3, DVec3)> {
    let mut walked = 0.0;
    for w in way.windows(2) {
        let d = w[1] - w[0];
        let length = d.length();
        if length < 1e-9 {
            continue;
        }
        if walked + length >= m {
            return Some((w[0] + d * ((m - walked) / length).max(0.0), d / d.length()));
        }
        walked += length;
    }
    None
}

/// The AI paths drawing of `paths`: each its way a line, the chosen one wider and
/// brighter; a red bar across it where it waits; a line from it to the vehicle it follows.
pub fn sketch_paths(sketch: &mut Sketch, paths: &[AiPath]) {
    let up = DVec3::Z * PATH_LIFT_M;
    for p in paths {
        let (ink, width) = if p.chosen {
            (Ink::ChosenPath, 3.0)
        } else {
            (Ink::Path, 2.0)
        };
        sketch.polyline_raised(&p.way, up, ink, width);
        if let Some((at, dir)) = p.wait_m.and_then(|m| along(&p.way, m)) {
            let side = DVec3::new(dir.y, -dir.x, 0.0).normalize_or_zero() * 1.4;
            sketch.line(at + up - side, at + up + side, Ink::Wait, 4.0);
        }
        if let Some(lead) = p.lead {
            sketch.line(p.at + DVec3::Z, lead + DVec3::Z, Ink::Lead, 1.5);
        }
        if sketch.is_full() {
            return;
        }
    }
}

/// What a collision box belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// The scenery: an object's box, a part of its collision mesh.
    Solid,
    /// A post that breaks off (`[crashmode_pole]`).
    Pole,
    /// An AI vehicle.
    Vehicle,
    /// The player's vehicle.
    Own,
}

/// A box the collisions test, as the Collision shapes drawing shows it: upright, its
/// footprint turned, copied from the collision world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Its footprint's corners, in turn, world.
    pub corners: [DVec2; 4],
    /// The heights of its floor and its top, world.
    pub z0: f64,
    pub z1: f64,
    pub kind: ShapeKind,
}

/// The Collision shapes drawing of `shapes`, nearest first: each its twelve edges.
pub fn sketch_shapes<'a>(sketch: &mut Sketch, shapes: impl IntoIterator<Item = &'a Shape>) {
    for s in shapes {
        let (ink, width) = match s.kind {
            ShapeKind::Solid => (Ink::Solid, 1.0),
            ShapeKind::Pole => (Ink::Pole, 1.5),
            ShapeKind::Vehicle => (Ink::Vehicle, 1.5),
            ShapeKind::Own => (Ink::Own, 2.0),
        };
        sketch.upright_box(s.corners, s.z0, s.z1, ink, width);
        if sketch.is_full() {
            return;
        }
    }
}
