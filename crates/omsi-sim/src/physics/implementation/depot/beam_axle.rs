//! `D-11`: a rigid (beam) axle. Its two sides keep their own travel (`D-10`); the beam hands each
//! spring's force to them by its lever, holds the body's roll against the axle's with its
//! anti-roll bar, takes its tyres' side forces up to the body at its roll centre and lets its
//! dampers work harder in rebound than in bump (`docs/physics/depot-model.md`).

use crate::physics::domain::params::{
    AIR_BAR, AIR_SPRING_INSET, ANTIROLL_MAX, REBOUND_SHARE, REBOUND_SHARE_DEFAULT,
    ROLL_CENTRE_BELOW_COG, ROLL_CENTRE_OVER_HUB, SPRING_TRACK_MIN, STEEL_BAR, STEEL_SPRING_TRACK,
};
use crate::physics::domain::{BeamAxle, BeamSide, RigidBody, RigidWheel, SuspensionLaw};
use crate::physics::implementation::depot::tyre::tyres_per_side;
use glam::Vec3;
use omsi_vehicle::Vehicle;

/// What an axle is for its defaults (`D-11`): steel or air sprung, and the driver's steered axle,
/// a steerable one (`D-5`), a driven one or another.
struct Role {
    air: bool,
    twin: bool,
    front: bool,
    steerable: bool,
    driven: bool,
}

impl Role {
    /// The spring track (m) of an axle whose tyres stand `tyre_track` apart: steel springs at
    /// their typical track; air bellows inboard of the tyres by a tyre's width or, behind twin
    /// tyres, by their pair's.
    fn spring_track(&self, tyre_track: f32) -> f32 {
        match (self.air, self.front) {
            (true, _) => {
                tyre_track
                    - if self.twin {
                        AIR_SPRING_INSET.1
                    } else {
                        AIR_SPRING_INSET.0
                    }
            }
            (false, true) => STEEL_SPRING_TRACK.0,
            (false, false) => STEEL_SPRING_TRACK.1,
        }
    }

    /// The roll centre (m over the road) of an axle whose hub stands `hub` high.
    fn roll_centre(&self, hub: f32) -> f32 {
        if self.front {
            hub
        } else {
            hub + ROLL_CENTRE_OVER_HUB
        }
    }

    /// The anti-roll bar as a share of the axle's springs' own roll stiffness.
    fn bar_share(&self) -> f32 {
        let (front, driven, other) = if self.air { AIR_BAR } else { STEEL_BAR };
        if self.steerable {
            0.0
        } else if self.front {
            front
        } else if self.driven {
            driven
        } else {
            other
        }
    }
}

/// Builds a beam axle for every axle of `body` (`D-11`): each value the axle's file gives,
/// kept within its range (reported in one line), the others its type's and role's defaults.
pub(in crate::physics) fn fit_beams(body: &mut RigidBody, def: &Vehicle) {
    let mut kept = Vec::new();
    let mut beams = Vec::new();
    for (a, x) in def.axles.iter().enumerate() {
        let roll = &x.roll;
        let sides: Vec<usize> = (0..body.wheels.len())
            .filter(|&i| body.wheel_axle[i] == a)
            .collect();
        let &[i, j] = sides.as_slice() else { continue };
        let (left, right) = if body.wheels[i].attach.x <= body.wheels[j].attach.x {
            (i, j)
        } else {
            (j, i)
        };
        let tyre_track = (body.wheels[right].attach.x - body.wheels[left].attach.x).abs();
        let w = &body.wheels[left];
        let role = Role {
            air: matches!(w.law, SuspensionLaw::Air | SuspensionLaw::Mixed { .. }),
            twin: tyres_per_side(x.max_width, x.min_width) > 1.0,
            front: w.steered,
            // (a steerable axle declared on the driver's axle is dropped when the body leads)
            steerable: !w.steered && body.steer_axles.iter().any(|(s, _)| s.axle == a),
            driven: w.driven,
        };
        let (spring, hub) = (w.spring, w.radius);
        let mut keep = |name: &str, v: f32, lo: f32, hi: f32| {
            let k = v.clamp(lo, hi.max(lo));
            if k != v {
                kept.push(format!("axle {a}: {name} {v} -> {k}"));
            }
            k
        };
        let roll_top = body.cog.z - ROLL_CENTRE_BELOW_COG;
        let spring_track = match roll.spring_track {
            Some(v) => keep("achse_spring_track", v, SPRING_TRACK_MIN, tyre_track),
            None => role
                .spring_track(tyre_track)
                .clamp(SPRING_TRACK_MIN.min(tyre_track), tyre_track),
        };
        let roll_centre = match roll.roll_centre {
            Some(v) => keep("achse_roll_centre", v, 0.0, roll_top),
            None => role.roll_centre(hub).clamp(0.0, roll_top.max(0.0)),
        };
        // (the file gives kN m/rad; the default is a share of the springs' own `2 k (t_s/2)²`)
        let antiroll = match roll.antiroll {
            Some(v) => keep("achse_antiroll", v * 1000.0, 0.0, ANTIROLL_MAX),
            None => {
                let springs = 2.0 * spring * (0.5 * spring_track).powi(2);
                (role.bar_share() * springs).clamp(0.0, ANTIROLL_MAX)
            }
        };
        let rebound_share = Some(match roll.rebound_share {
            Some(v) => keep("achse_rebound_share", v, REBOUND_SHARE.0, REBOUND_SHARE.1),
            None => REBOUND_SHARE_DEFAULT,
        });
        for side in [left, right] {
            // (the springs' lever is the beam's: the body takes their force where the tyres
            // stand, as much as it would take at the spring track, `RigidWheel::lever` is OMSI's)
            body.wheels[side].lever = 0.0;
        }
        beams.push(BeamAxle {
            sides: (left, right),
            tyre_track,
            spring_track,
            roll_centre,
            antiroll,
            rebound_share,
            lateral: 0.0,
        });
    }
    if !kept.is_empty() {
        log::info!(
            "{}: beam axle entries out of range are kept within it: {}",
            def.path.display(),
            kept.join(", ")
        );
    }
    body.beams = beams;
}

/// The damping (N s/m) of a spring's damper moving at `rate` (m/s, positive in bump): its mean
/// `c` both ways, or with a rebound share `r` bump `2c(1 - r)` and rebound `2c r`.
fn damping(c: f32, share: Option<f32>, rate: f32) -> f32 {
    match share {
        None => c,
        Some(r) if rate > 0.0 => 2.0 * c * (1.0 - r),
        Some(r) => 2.0 * c * r,
    }
}

/// What each beam gives its two sides' next step `h` (`BeamSide`), from where they stand now.
///
/// Each spring sits at `±t_s/2`, so its travel is `a·s_near + b·s_far` with `a = (1 + ρ)/2`,
/// `b = (1 − ρ)/2`, `ρ = t_s/t_t`; its force reaches the sides by the same lever. Read at a side,
/// the springs act on the travel `(a² + b²)·s_near + 2ab·s_far`, and the dampers on its rate
/// alike (each damper by its own rate's way). The bar is a spring `K_bar/t_t²` on the travel
/// difference (the axle's roll against the body's), taken in the side's new rate; the roll
/// centre's moment `h_rc·F_y` of the substep before moves `h_rc·F_y/t_t` between the sides.
pub(in crate::physics) fn prepare_sides(body: &mut RigidBody, h: f32) {
    for beam in &body.beams {
        let (l, r) = beam.sides;
        let (wl, wr) = (&body.wheels[l], &body.wheels[r]);
        let rho = beam.ratio();
        let (a, b) = (0.5 * (1.0 + rho), 0.5 * (1.0 - rho));
        let (s_l, s_r) = (wl.compression, wr.compression);
        let (v_l, v_r) = (wl.compression_rate, wr.compression_rate);
        let c_l = damping(wl.damper, beam.rebound_share, a * v_l + b * v_r);
        let c_r = damping(wr.damper, beam.rebound_share, b * v_l + a * v_r);
        let cross = a * b * (c_l + c_r);
        let bar = if beam.tyre_track > 0.0 {
            beam.antiroll / (beam.tyre_track * beam.tyre_track)
        } else {
            0.0
        };
        let jacking = if beam.tyre_track > 0.0 {
            beam.roll_centre * beam.lateral / beam.tyre_track
        } else {
            0.0
        };
        let pulls = beam.rebound_share.is_some();
        let near = |s: f32, s_far: f32, v_far: f32, own: f32, sign: f32| BeamSide {
            travel: (a * a + b * b) * s + 2.0 * a * b * s_far,
            damping: own,
            damping_other: cross * v_far,
            bar,
            bar_travel: s - s_far - h * v_far,
            jacking: sign * jacking,
            pulls,
        };
        let left = near(s_l, s_r, v_r, a * a * c_l + b * b * c_r, -1.0);
        let right = near(s_r, s_l, v_l, b * b * c_l + a * a * c_r, 1.0);
        body.wheels[l].beam = Some(left);
        body.wheels[r].beam = Some(right);
    }
}

/// The side's own travel and damper, for a side of no beam.
pub(in crate::physics) fn own_side(w: &RigidWheel) -> BeamSide {
    BeamSide {
        travel: w.compression,
        damping: w.damper,
        damping_other: 0.0,
        bar: 0.0,
        bar_travel: 0.0,
        jacking: 0.0,
        pulls: false,
    }
}

/// The torque (body frame) of taking the tyres' side forces `forces` (wheel, force along the
/// body's right, N) up to their beams' roll centres instead of the road, `h_rc·F_y` about the
/// body's length; each beam keeps its tyres' force for its sides' next step.
pub(in crate::physics) fn roll_centre_torque(
    beams: &mut [BeamAxle],
    forces: impl Iterator<Item = (usize, f32)>,
) -> Vec3 {
    for beam in beams.iter_mut() {
        beam.lateral = 0.0;
    }
    for (i, f) in forces {
        if let Some(beam) = beams.iter_mut().find(|b| b.sides.0 == i || b.sides.1 == i) {
            beam.lateral += f;
        }
    }
    // (lifting a force F along x by h along z adds h z × F = h F y)
    Vec3::new(
        0.0,
        beams.iter().map(|b| b.roll_centre * b.lateral).sum(),
        0.0,
    )
}

/// The torque (body frame) of taking the bend's pull `pull` (N along the body's right), which
/// rolls a holding body at `[cog]` in place of its tyres' hold, up to the beams' roll centres: each
/// beam's share by its sides' load at rest (`roll_centre_torque` for the tyres' own forces). The
/// beams add it to the side force their sides' next step takes.
pub(in crate::physics) fn bend_pull_torque(
    beams: &mut [BeamAxle],
    wheels: &[RigidWheel],
    pull: f32,
) -> Vec3 {
    let all: f32 = wheels.iter().map(|w| w.rest_load.max(0.0)).sum();
    if all <= 0.0 {
        return Vec3::ZERO;
    }
    let mut y = 0.0;
    for beam in beams.iter_mut() {
        let (l, r) = beam.sides;
        let share = (wheels[l].rest_load.max(0.0) + wheels[r].rest_load.max(0.0)) / all;
        beam.lateral += pull * share;
        y += beam.roll_centre * pull * share;
    }
    Vec3::new(0.0, y, 0.0)
}
