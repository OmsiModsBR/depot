//! `D-10`: the axles' own mass between the road and the body. Each side of each axle is a mass
//! that moves along the body's up axis by the strut's travel, stands on a tyre spring and
//! carries the strut; the body moves up and down, pitches and rolls without the axles' mass
//! (`docs/physics/depot-model.md`).

use crate::physics::domain::params::{
    BUMP, DROOP, GRAVITY, INERTIA_FLOOR_SHARE, TYRE_K_SINGLE, TYRE_K_TWIN, TYRE_ZETA,
    UNSPRUNG_DRIVEN, UNSPRUNG_FREE_SINGLE, UNSPRUNG_FREE_TWIN, UNSPRUNG_MAX, UNSPRUNG_MIN,
    UNSPRUNG_SCALE, UNSPRUNG_STEERED,
};
use crate::physics::domain::{RigidBody, RigidWheel};
use crate::physics::implementation::depot::tyre::tyres_per_side;
use glam::Vec3;
use omsi_vehicle::Vehicle;

/// The kind of axle its unsprung mass is estimated for, with the mass (kg) of a typical one and
/// the rated load (kg) it is typical for.
fn typical(steered: bool, driven: bool, twin: bool) -> (f32, f32) {
    if driven {
        UNSPRUNG_DRIVEN
    } else if steered {
        UNSPRUNG_STEERED
    } else if twin {
        UNSPRUNG_FREE_TWIN
    } else {
        UNSPRUNG_FREE_SINGLE
    }
}

/// The unsprung mass (kg) of a whole axle: its kind's typical mass, scaled by its rated load
/// over its kind's typical one within `UNSPRUNG_SCALE`. The rated load is a side's
/// `achse_maxforce` over `g`: the strut of each side may carry the whole axle's rated weight, as
/// the physics calculator writes it. The caller keeps it within `UNSPRUNG_MIN` to `UNSPRUNG_MAX`.
pub fn axle_mass(steered: bool, driven: bool, twin: bool, max_force_side: f32) -> f32 {
    let (mass, rated) = typical(steered, driven, twin);
    let load = max_force_side.max(0.0) / GRAVITY;
    let scale = if load > 0.0 {
        (load / rated).clamp(UNSPRUNG_SCALE.0, UNSPRUNG_SCALE.1)
    } else {
        1.0
    };
    mass * scale
}

/// Gives every side of `body`'s axles its mass, tyre spring and damping (`D-10`), from the axles
/// of `def`, and takes the axles out of the body's mass and inertia along its up axis and in
/// pitch and roll.
pub(in crate::physics) fn fit_axles(body: &mut RigidBody, def: &Vehicle) {
    let mut axle_mass_sum = 0.0;
    let mut axle_inertia = Vec3::ZERO;
    let cog = body.cog;
    let n = body.wheels.len();
    for i in 0..n {
        let a = body.wheel_axle[i];
        let Some(x) = def.axles.get(a) else { continue };
        let steered = body.wheels[i].steered || body.steer_axles.iter().any(|(s, _)| s.axle == a);
        let w = &body.wheels[i];
        let twin = tyres_per_side(x.max_width, x.min_width) > 1.0;
        let mut m_axle = axle_mass(steered, w.driven, twin, w.max_force);
        if !(UNSPRUNG_MIN..=UNSPRUNG_MAX).contains(&m_axle) {
            if i % 2 == 0 {
                log::info!(
                    "{}: axle {a}: an unsprung mass of {m_axle:.0} kg is out of range, {:.0} kg is used",
                    def.path.display(),
                    m_axle.clamp(UNSPRUNG_MIN, UNSPRUNG_MAX)
                );
            }
            m_axle = m_axle.clamp(UNSPRUNG_MIN, UNSPRUNG_MAX);
        }
        let m = 0.5 * m_axle;
        let k_t = if twin { TYRE_K_TWIN } else { TYRE_K_SINGLE };
        let w = &mut body.wheels[i];
        w.unsprung = m;
        w.tyre_k = k_t;
        w.tyre_c = 2.0 * TYRE_ZETA * (k_t * m).sqrt();
        w.tyre_deflection0 = w.rest_load.max(0.0) / k_t;
        let d = Vec3::new(w.attach.x, w.attach.y, w.attach.z) - cog;
        axle_mass_sum += m;
        // pitch about x (its arm along y and z), roll about y (along x and z)
        axle_inertia += Vec3::new(
            m * (d.y * d.y + d.z * d.z),
            m * (d.x * d.x + d.z * d.z),
            0.0,
        );
    }
    body.axle_mass = axle_mass_sum.min(0.9 * body.mass);
    body.axle_inertia = axle_inertia;
    let file = body.inertia;
    if axle_inertia.x > file.x * (1.0 - INERTIA_FLOOR_SHARE)
        || axle_inertia.y > file.y * (1.0 - INERTIA_FLOOR_SHARE)
    {
        log::info!(
            "{}: [momentofintertia] leaves the body less than {INERTIA_FLOOR_SHARE} of its pitch or roll inertia once the axles' share is out: that much is kept",
            def.path.display()
        );
    }
}

/// What a side of an axle does over a substep `h`: its tyre and strut forces and its travel,
/// from `t` (the ground's height over the side's unloaded place; `None`: nothing under it) and
/// the body's speed `v_up` along its up axis at the side. Returns the force the strut (and,
/// at either end of its travel, the stop) pushes the body with, along its up axis, and the
/// tyre's load.
pub(in crate::physics) fn side_step(
    w: &mut RigidWheel,
    t: Option<f32>,
    v_up: f32,
    g_up: f32,
    h: f32,
) -> (f32, f32) {
    let m = w.unsprung.max(1.0);
    let a_p = (v_up - w.point_v_up) / h;
    w.point_v_up = v_up;
    let (s, rate) = (w.compression, w.compression_rate);
    let k = w.spring * w.spring_factor.max(0.0);
    // the plain strut, with the side's own weight taken off it: at rest it stands where the
    // spring of `C-3` stands
    let law = k * s - m * GRAVITY;
    // the tyre: pressed by how far the ground lies over the hub's place less its free radius
    let deflection = t.map(|t| t - s + w.tyre_deflection0).filter(|d| *d > 0.0);
    let (tyre_el, c_t) = deflection.map_or((0.0, 0.0), |d| (w.tyre_k * d, w.tyre_c));
    let ground_rate = -v_up;
    // both dampers taken in the side's new speed
    let rate_free = (rate + h * ((tyre_el + c_t * ground_rate - law) / m - g_up - a_p))
        / (1.0 + h * (w.damper + c_t) / m);
    let tyre = (tyre_el + c_t * (ground_rate - rate_free)).clamp(0.0, w.max_force.max(0.0));
    let strut = (law + w.damper * rate_free).clamp(0.0, w.max_force.max(0.0));
    let mut rate_new = rate + h * ((tyre - strut) / m - g_up - a_p);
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
    w.compression = s_new;
    w.compression_rate = rate_new;
    (strut + stop, tyre)
}
