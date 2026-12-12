//! The Physics page: a vehicle's motion as the physics left it after a frame
//! ([`PhysicsReading`]), and the lines the panel writes of it ([`physics_lines`]). A
//! reading is a copy: the page never reads the vehicle while it is drawn, and nothing here
//! writes to one.

use super::lines::{yes_no, InfoLine};
use omsi_sim::physics::Engine;

/// What a wheel's tyre does on the ground. Only a vehicle on its rigid body knows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TyreReading {
    /// The force the ground carries of the wheel, N.
    pub load_n: f32,
    pub on_ground: bool,
    /// The wheel spins or skids.
    pub slipping: bool,
    /// A brake stopped the wheel.
    pub locked: bool,
    /// The friction coefficient of the ground under the tyre.
    pub mu: f32,
    /// The `[surface]` kind of the road face the wheel last stood on.
    pub surface: u8,
}

/// What moves a vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodyModel {
    /// The rigid body on its tyres.
    Rigid,
    /// The simple model that follows its path.
    #[default]
    Kinematic,
}

impl BodyModel {
    /// As the page writes it.
    pub fn label(self) -> &'static str {
        match self {
            BodyModel::Rigid => "Rigid body",
            BodyModel::Kinematic => "Kinematic model",
        }
    }
}

/// The physics mode `mode` as the settings name it.
pub fn mode_label(mode: Engine) -> &'static str {
    match mode {
        Engine::Classic => "OMSI Classic",
        Engine::Depot => "Project Depot Physics",
    }
}

/// A whole turn folded into 0..360 degrees, as a compass reads.
pub fn compass_deg(a: f64) -> f64 {
    a.rem_euclid(360.0)
}

/// A wheel in a reading.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelReading {
    pub driven: bool,
    pub rpm: f32,
    /// The spring's travel, m (positive: the wheel pushed up into the body).
    pub suspension_m: f32,
    pub tyre: Option<TyreReading>,
}

/// A coupled part behind the front one (the rear section of an articulated bus, each
/// section of a bi-articulated one, a trailer): what the physics left of it after a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartReading {
    /// What moves the part: its own rigid body, or the front section's pull.
    pub model: BodyModel,
    /// Its own body's mass (a part with none has no mass of its own to show).
    pub mass_kg: Option<f32>,
    pub position: [f64; 3],
    /// Degrees, clockwise from north.
    pub heading_deg: f64,
    pub pitch_deg: f32,
    pub bank_deg: f32,
    /// The grade of the road under its body, percent (a part with a body of its own).
    pub road_grade: Option<f32>,
    pub skidding: Option<bool>,
    /// The number of its first axle among the whole vehicle's (0 for the front part).
    pub first_axle: usize,
    /// Per axle: the left and the right wheel (only a part with a body of its own has any
    /// to read).
    pub wheels: Vec<[WheelReading; 2]>,
}

/// A vehicle's motion after a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhysicsReading {
    /// What moves the vehicle.
    pub model: BodyModel,
    /// The physics mode it runs in.
    pub mode: Engine,
    pub mass_kg: f32,
    /// The model origin in the world, m.
    pub position: [f64; 3],
    /// Degrees, clockwise from north, as the vehicle holds it (any number of turns; the
    /// page writes it within 0..360).
    pub heading_deg: f64,
    pub pitch_deg: f32,
    pub bank_deg: f32,
    /// Forward speed, m/s.
    pub speed_ms: f32,
    /// The front wheels' steering angle, degrees, positive to the right.
    pub steer_deg: f32,
    /// The body's acceleration without gravity (x right, y forward, z up), m/s².
    pub accel: [f32; 3],
    /// The driver's inputs: throttle, brake, clutch (0..1) and steering (-1..1).
    pub controls: [f32; 4],
    /// The grade of the road under the body, percent (a rigid body on two axles or more).
    pub road_grade: Option<f32>,
    /// The tyres slide across the road, or one spins or is locked (a rigid body).
    pub skidding: Option<bool>,
    /// Per axle: the left and the right wheel.
    pub wheels: Vec<[WheelReading; 2]>,
    /// Per coupled part, front to back: the heading of the part before it less its own,
    /// degrees (the angle of the joint between them).
    pub joints_deg: Vec<f32>,
    /// Per coupled part, front to back, the same parts as `joints_deg`: the part itself.
    pub parts: Vec<PartReading>,
}

/// The lines the page writes of `r`, each value with its unit.
pub fn physics_lines(r: &PhysicsReading) -> Vec<InfoLine> {
    let mut all = vec![
        InfoLine::head("Body"),
        InfoLine::of("Model", r.model.label()),
        InfoLine::of("Physics mode", mode_label(r.mode)),
        InfoLine::of("Mass", format!("{:.0} kg", r.mass_kg)),
        InfoLine::of(
            "Position",
            format!(
                "{:.2}  {:.2}  {:.2} m",
                r.position[0], r.position[1], r.position[2]
            ),
        ),
        InfoLine::of("Heading", format!("{:.2}°", compass_deg(r.heading_deg))),
        InfoLine::of("Pitch", format!("{:.2}°", r.pitch_deg)),
        InfoLine::of("Bank", format!("{:.2}°", r.bank_deg)),
        InfoLine::of(
            "Speed",
            format!("{:.2} m/s  ({:.1} km/h)", r.speed_ms, r.speed_ms * 3.6),
        ),
        InfoLine::of(
            "Acceleration",
            format!(
                "{:.2}  {:.2}  {:.2} m/s²",
                r.accel[0], r.accel[1], r.accel[2]
            ),
        ),
        InfoLine::of("Steering angle", format!("{:.2}°", r.steer_deg)),
    ];
    if let Some(grade) = r.road_grade {
        all.push(InfoLine::of("Road grade", format!("{grade:.1} %")));
    }
    if let Some(skidding) = r.skidding {
        all.push(InfoLine::of("Skidding", yes_no(skidding)));
    }
    all.push(InfoLine::head("Controls"));
    for (name, v) in ["Throttle", "Brake", "Clutch", "Steering"]
        .iter()
        .zip(r.controls)
    {
        all.push(InfoLine::of(*name, format!("{v:.3}")));
    }
    wheel_lines(&mut all, &r.wheels, 0);
    if !r.joints_deg.is_empty() {
        all.push(InfoLine::head("Coupled parts"));
        for (i, angle) in r.joints_deg.iter().enumerate() {
            all.push(InfoLine::of(
                format!("Joint {} angle", i + 1),
                format!("{angle:.2}°"),
            ));
        }
    }
    for (i, part) in r.parts.iter().enumerate() {
        all.push(InfoLine::head(format!(
            "Part {} (behind joint {})",
            i + 2,
            i + 1
        )));
        all.push(InfoLine::of("Model", part.model.label()));
        if let Some(mass) = part.mass_kg {
            all.push(InfoLine::of("Mass", format!("{mass:.0} kg")));
        }
        all.push(InfoLine::of(
            "Position",
            format!(
                "{:.2}  {:.2}  {:.2} m",
                part.position[0], part.position[1], part.position[2]
            ),
        ));
        all.push(InfoLine::of(
            "Heading",
            format!("{:.2}°", compass_deg(part.heading_deg)),
        ));
        all.push(InfoLine::of("Pitch", format!("{:.2}°", part.pitch_deg)));
        all.push(InfoLine::of("Bank", format!("{:.2}°", part.bank_deg)));
        if let Some(grade) = part.road_grade {
            all.push(InfoLine::of("Road grade", format!("{grade:.1} %")));
        }
        if let Some(skidding) = part.skidding {
            all.push(InfoLine::of("Skidding", yes_no(skidding)));
        }
        wheel_lines(&mut all, &part.wheels, part.first_axle);
    }
    all
}

/// The lines of `wheels`, per axle and side; the axles are numbered from `first` (their
/// place among the whole vehicle's, counted from 0).
fn wheel_lines(all: &mut Vec<InfoLine>, wheels: &[[WheelReading; 2]], first: usize) {
    for (a, axle) in wheels.iter().enumerate() {
        for (side, w) in ["left", "right"].iter().zip(axle) {
            let driven = if w.driven { ", driven" } else { "" };
            all.push(InfoLine::head(format!(
                "Axle {} {side}{driven}",
                first + a + 1
            )));
            all.push(InfoLine::of("Wheel speed", format!("{:.1} rpm", w.rpm)));
            all.push(InfoLine::of(
                "Suspension travel",
                format!("{:.1} mm", w.suspension_m * 1000.0),
            ));
            if let Some(t) = &w.tyre {
                all.push(InfoLine::of("Load", format!("{:.0} N", t.load_n)));
                all.push(InfoLine::of("On the ground", yes_no(t.on_ground)));
                let state = match (t.locked, t.slipping) {
                    (true, _) => "locked",
                    (false, true) => "slipping",
                    (false, false) => "gripping",
                };
                all.push(InfoLine::of("Tyre", state));
                all.push(InfoLine::of("Friction", format!("{:.2}", t.mu)));
                all.push(InfoLine::of("Surface", t.surface.to_string()));
            }
        }
    }
}
