//! `D-10`: the axles' own mass between the road and the body. Each side of each axle is a mass
//! that moves along the body's up axis by the strut's travel, stands on a tyre spring and
//! carries the strut; the body moves up and down, pitches and rolls without the axles' mass
//! (`docs/physics/depot-model.md`).

use crate::physics::domain::params::{
    BUMP, DESIGN_TRAVEL_REF, DROOP, GRAVITY, INERTIA_FLOOR_SHARE, LEAF_BETA, LEAF_FRICTION_SHARE,
    MIXED_STEEL_SHARE, TYRE_K_SINGLE, TYRE_K_TWIN, TYRE_ZETA, UNSPRUNG_BODY_MAX_SHARE,
    UNSPRUNG_DRIVEN, UNSPRUNG_FREE_SINGLE, UNSPRUNG_FREE_TWIN, UNSPRUNG_MAX, UNSPRUNG_MIN,
    UNSPRUNG_SCALE, UNSPRUNG_STEERED,
};
use crate::physics::domain::{RigidBody, RigidWheel, SuspensionLaw};
use crate::physics::implementation::depot::beam_axle::{fit_beams, own_side};
use crate::physics::implementation::depot::tyre::tyres_per_side;
use glam::Vec3;
use omsi_vehicle::{SuspensionType, Vehicle};

/// A typical axle of a kind: its unsprung mass (kg) and the rated load (kg) it is typical for.
struct Typical {
    mass: f32,
    rated: f32,
}

/// The typical axle of the kind an axle is: driven, else steered, else free with twin tyres or
/// with single ones.
fn typical(steered: bool, driven: bool, twin: bool) -> Typical {
    let (mass, rated) = if driven {
        UNSPRUNG_DRIVEN
    } else if steered {
        UNSPRUNG_STEERED
    } else if twin {
        UNSPRUNG_FREE_TWIN
    } else {
        UNSPRUNG_FREE_SINGLE
    };
    Typical { mass, rated }
}

/// The unsprung mass (kg) of a whole axle: its kind's typical mass, scaled by its rated load
/// over its kind's typical one within `UNSPRUNG_SCALE`. The rated load is a side's
/// `achse_maxforce` over `g`: the strut of each side may carry the whole axle's rated weight, as
/// the physics calculator writes it. The caller keeps it within `UNSPRUNG_MIN` to `UNSPRUNG_MAX`.
fn axle_mass(steered: bool, driven: bool, twin: bool, max_force_side: f32) -> f32 {
    let Typical { mass, rated } = typical(steered, driven, twin);
    let load = max_force_side.max(0.0) / GRAVITY;
    let scale = if load > 0.0 {
        (load / rated).clamp(UNSPRUNG_SCALE.0, UNSPRUNG_SCALE.1)
    } else {
        1.0
    };
    mass * scale
}

/// The axles' share of `body`'s pitch (x) and roll (y) inertia about its centre of gravity
/// (kg m²): each side's mass at its arm.
pub(in crate::physics) fn axle_inertia(body: &RigidBody) -> Vec3 {
    body.wheels.iter().fold(Vec3::ZERO, |sum, w| {
        let d = w.attach - body.cog;
        // pitch about x (its arm along y and z), roll about y (along x and z)
        sum + w.unsprung * Vec3::new(d.y * d.y + d.z * d.z, d.x * d.x + d.z * d.z, 0.0)
    })
}

/// Gives every side of `body`'s axles its mass, tyre spring and damping (`D-10`), from the axles
/// of `def`, and takes the axles out of the body's mass and inertia along its up axis and in
/// pitch and roll.
pub(in crate::physics) fn fit_axles(body: &mut RigidBody, def: &Vehicle) {
    let mut logged = None;
    for (w, &a) in body.wheels.iter_mut().zip(&body.wheel_axle) {
        let Some(x) = def.axles.get(a) else { continue };
        let steered = w.steered || body.steer_axles.iter().any(|(s, _)| s.axle == a);
        let twin = tyres_per_side(x.max_width, x.min_width) > 1.0;
        let m_axle = axle_mass(steered, w.driven, twin, w.max_force);
        let kept = m_axle.clamp(UNSPRUNG_MIN, UNSPRUNG_MAX);
        if kept != m_axle && logged != Some(a) {
            logged = Some(a);
            log::info!(
                "{}: axle {a}: an unsprung mass of {m_axle:.0} kg is out of range, {kept:.0} kg is used",
                def.path.display()
            );
        }
        let m = 0.5 * kept;
        let k_t = if twin { TYRE_K_TWIN } else { TYRE_K_SINGLE };
        w.unsprung = m;
        w.tyre_k = k_t;
        w.tyre_c = 2.0 * TYRE_ZETA * (k_t * m).sqrt();
    }
    // a body lighter than its axles (a file whose [mass] is far too small) keeps a tenth of its
    // mass sprung: the sides are scaled down together
    let sum: f32 = body.wheels.iter().map(|w| w.unsprung).sum();
    let most = UNSPRUNG_BODY_MAX_SHARE * body.mass;
    if sum > most {
        for w in body.wheels.iter_mut() {
            w.unsprung *= most / sum;
            w.tyre_c = 2.0 * TYRE_ZETA * (w.tyre_k * w.unsprung).sqrt();
        }
    }
    body.axle_mass = sum.min(most);
    body.axle_inertia = axle_inertia(body);
    fit_laws(body, def);
    fit_beams(body, def);
    let file = body.inertia;
    if body.axle_inertia.x > file.x * (1.0 - INERTIA_FLOOR_SHARE)
        || body.axle_inertia.y > file.y * (1.0 - INERTIA_FLOOR_SHARE)
    {
        log::info!(
            "{}: [momentofintertia] leaves the body less than {INERTIA_FLOOR_SHARE} of its pitch or roll inertia once the axles' share is out: that much is kept",
            def.path.display()
        );
    }
}

/// Gives every side its strut law from its axle's `achse_suspension` and `achse_steel_share` and
/// the vehicle's `[depot_design_travel]` (`D-10`). `achse_suspension` is required: an axle without
/// it runs as `air` (reported once per vehicle, `D-11`); coil springs keep the linear law.
fn fit_laws(body: &mut RigidBody, def: &Vehicle) {
    let t0 = def.design_travel.unwrap_or(DESIGN_TRAVEL_REF);
    let mut logged = None;
    let untyped: Vec<usize> = (0..def.axles.len())
        .filter(|&a| def.axles[a].suspension.is_none() && body.wheel_axle.contains(&a))
        .collect();
    if !untyped.is_empty() {
        log::info!(
            "{}: axles {untyped:?} have no achse_suspension: they run as air",
            def.path.display()
        );
    }
    for (w, &a) in body.wheels.iter_mut().zip(&body.wheel_axle) {
        let Some(x) = def.axles.get(a) else { continue };
        w.law = match x.suspension {
            Some(SuspensionType::Coil) => SuspensionLaw::Linear,
            Some(SuspensionType::Leaf | SuspensionType::LeafCoil) => SuspensionLaw::Leaf,
            None | Some(SuspensionType::Air) => SuspensionLaw::Air,
            Some(SuspensionType::Mixed) => SuspensionLaw::Mixed {
                steel_share: x.steel_share.unwrap_or(MIXED_STEEL_SHARE),
            },
        };
        w.design_travel = match w.law {
            SuspensionLaw::Air | SuspensionLaw::Mixed { .. } => t0,
            SuspensionLaw::Linear | SuspensionLaw::Leaf => 0.0,
        };
        if let SuspensionLaw::Mixed { steel_share } = w.law {
            let p0 = w.strut_rest_load();
            if w.mixed_split(steel_share).0 < steel_share * p0 / t0.max(1e-6) && logged != Some(a) {
                logged = Some(a);
                log::info!(
                    "{}: axle {a}: the steel spring of a mixed axle would need more than achse_feder to carry its share at the design travel: the whole rate is steel",
                    def.path.display()
                );
            }
        }
    }
}

/// The force (N) a side's strut law pushes with at travel `s` (`D-10`), without its damper.
fn strut_law(w: &RigidWheel, s: f32, m: f32) -> f32 {
    let sf = w.spring_factor.max(0.0);
    let (k, t0) = (w.spring, w.design_travel);
    match w.law {
        // the plain strut, with the side's own weight taken off it: at rest it stands where the
        // spring of `C-3` stands
        SuspensionLaw::Linear => k * sf * s - m * GRAVITY,
        SuspensionLaw::Leaf => k * sf * s - m * GRAVITY + w.leaf_friction,
        // the pressure carries the load, the stiffness acts about the design travel
        SuspensionLaw::Air => sf * w.strut_rest_load() + k * (s - t0),
        // the script's factor acts on the air part only
        SuspensionLaw::Mixed { steel_share } => {
            let (steel, air) = w.mixed_split(steel_share);
            steel * s + sf * air + (k - steel) * (s - t0)
        }
    }
}

/// The leaves' friction after the travel moved from `s` to `s_new` (Fancher's envelope): it
/// turns towards `breakaway` against the motion over `LEAF_BETA` of travel.
fn leaf_friction(f: f32, breakaway: f32, s: f32, s_new: f32) -> f32 {
    let ds = s_new - s;
    if ds == 0.0 {
        return f;
    }
    let envelope = breakaway * ds.signum();
    envelope + (f - envelope) * (-ds.abs() / LEAF_BETA).exp()
}

/// What a side's step gives the body: the strut's push along the body's up axis (with, at
/// either end of the travel, the stop's), and the tyre's load (N).
pub(in crate::physics) struct SideForces {
    pub strut: f32,
    pub tyre: f32,
}

/// What a side of an axle does over a substep `h`: its tyre and strut forces and its travel,
/// from `t` (the ground's height over the side's unloaded place; `None`: nothing under it) and
/// the body's speed `v_up` along its up axis at the side.
pub(in crate::physics) fn side_step(
    w: &mut RigidWheel,
    t: Option<f32>,
    v_up: f32,
    g_up: f32,
    h: f32,
) -> SideForces {
    let m = w.unsprung.max(1.0);
    let a_p = (v_up - w.point_v_up) / h;
    w.point_v_up = v_up;
    let (s, rate) = (w.compression, w.compression_rate);
    // (`D-11`: on a beam axle the law reads the spring's travel and the other side's damping and
    // the bar join in; a side of no beam is its own)
    let beam = w.beam.unwrap_or_else(|| own_side(w));
    let law = strut_law(w, beam.travel, m);
    // the tyre: pressed by how far the ground lies over the hub's place less its free radius
    // (its static deflection keeps the file's radius the radius at rest)
    let deflection0 = w.rest_load.max(0.0) / w.tyre_k.max(1.0);
    let deflection = t.map(|t| t - s + deflection0).filter(|d| *d > 0.0);
    let (tyre_el, c_t) = deflection.map_or((0.0, 0.0), |d| (w.tyre_k * d, w.tyre_c));
    let ground_rate = -v_up;
    // both dampers (and the bar) taken in the side's new speed
    let bar_now = beam.bar * beam.bar_travel;
    let rate_free = (rate
        + h * ((tyre_el + c_t * ground_rate - law - beam.damping_other - bar_now + beam.jacking)
            / m
            - g_up
            - a_p))
        / (1.0 + h * (beam.damping + c_t) / m + h * h * beam.bar / m);
    // (the road holds the axle with whatever the tyre spring asks: a load past `achse_maxforce`
    // lifts the axle to its stop, it does not let it sink into the road; only the load handed to
    // the tyre rules is capped, FR-009)
    let tyre = (tyre_el + c_t * (ground_rate - rate_free)).max(0.0);
    let max = w.max_force.max(0.0);
    let damped = beam.damping * rate_free + beam.damping_other;
    let strut = if beam.pulls {
        // (the damping part may pull the side up against the body, the spring's keeps its
        // limits, `D-11`)
        (law.clamp(0.0, max) + damped).min(max)
    } else {
        (law + damped).clamp(0.0, max)
    };
    let strut = strut + beam.bar * (beam.bar_travel + h * rate_free);
    let mut rate_new = rate + h * ((tyre - strut + beam.jacking) / m - g_up - a_p);
    let mut s_new = s + h * rate_new;
    // at either end of its travel the axle stops against the body, which takes its momentum
    let mut stop = 0.0;
    if s_new > BUMP {
        s_new = BUMP;
        if rate_new > 0.0 {
            stop = m * rate_new / h;
            rate_new = 0.0;
        }
    } else if s_new < -DROOP {
        s_new = -DROOP;
        if rate_new < 0.0 {
            stop = m * rate_new / h;
            rate_new = 0.0;
        }
    }
    if w.law == SuspensionLaw::Leaf {
        let breakaway = LEAF_FRICTION_SHARE * w.strut_rest_load();
        w.leaf_friction = leaf_friction(w.leaf_friction, breakaway, s, s_new);
    }
    w.compression = s_new;
    w.compression_rate = rate_new;
    SideForces {
        strut: strut + stop,
        tyre: tyre.min(max),
    }
}
