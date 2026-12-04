//! Where OMSI Classic and Project Depot Physics differ: one method per rule, each taking the
//! engine's own (`classic`, `depot`). Everything not here is common to both
//! (`docs/physics/common-model.md`); what each engine's rules do is in
//! `docs/physics/classic-model.md` and `docs/physics/depot-model.md`.

use super::tyre::Contact;
use super::{classic, depot};
use crate::physics::domain::{
    Engine, EngineState, Joint, Payload, RigidBody, RigidWheel, SteerAxle, TyreTrace,
};
use glam::Vec3;
use omsi_vehicle::Vehicle;

impl Engine {
    /// Whether `body` steers its own axles: a section with steerable axles under Project Depot
    /// Physics, leading or behind a joint (`D-5` to `D-7`). OMSI Classic points every axle at
    /// the centre of the turn (`C-6`), and a section behind a joint without them keeps `C-9`.
    pub(in crate::physics) fn steers_axles(self, body: &RigidBody) -> bool {
        match self {
            Engine::Classic => false,
            Engine::Depot => !body.steer_axles.is_empty(),
        }
    }

    /// The section's steerable axles (`D-5`); OMSI Classic has none and leaves the parameters
    /// out.
    pub(in crate::physics) fn steer_axles(self, def: &Vehicle) -> Vec<SteerAxle> {
        match self {
            Engine::Classic => Vec::new(),
            Engine::Depot => depot::steering::steer_axles(def),
        }
    }

    /// The static load on each wheel of each axle (N): the weight shared about the model's
    /// origin (`K-1`) or about `[cog]` (`D-1`).
    pub(in crate::physics) fn wheel_rest_loads(self, def: &Vehicle) -> Vec<f32> {
        match self {
            Engine::Classic => classic::load_share::wheel_rest_loads(def),
            Engine::Depot => depot::load_share::wheel_rest_loads(def),
        }
    }

    /// The static load on each wheel of each axle (N) as the kinematic model stands on it
    /// (`KA-4`, `DA-6`).
    pub(in crate::physics) fn kinematic_wheel_rest_loads(self, def: &Vehicle) -> Vec<f32> {
        match self {
            Engine::Classic => classic::load_share::kinematic_wheel_rest_loads(def),
            Engine::Depot => depot::load_share::kinematic_wheel_rest_loads(def),
        }
    }

    /// What a strut's force `n` adds to the body's torque beyond its own lever about `cog`
    /// (`K-1`, `D-1`).
    pub(in crate::physics) fn strut_reference_torque(self, cog: Vec3, n: f32) -> Vec3 {
        match self {
            Engine::Classic => classic::load_share::strut_reference_torque(cog, n),
            Engine::Depot => depot::load_share::strut_reference_torque(cog, n),
        }
    }

    /// The body's centre of gravity and inertia with what it carries, from the empty body's
    /// (`[cog]`, mass in kg, `[momentofintertia]`) (`D-2`; Classic keeps the empty body's).
    pub(in crate::physics) fn loaded_body(
        self,
        empty: (Vec3, f32, Vec3),
        load: Payload,
    ) -> (Vec3, Vec3) {
        match self {
            Engine::Classic => classic::load_share::loaded_body(empty, load),
            Engine::Depot => depot::load_share::loaded_body(empty, load),
        }
    }

    /// The body's pitch and roll frequency (1/s) with `mass` (kg) aboard, from the empty
    /// body's `empty_freq` and `empty_mass` (`K-5`, `D-4`).
    pub(in crate::physics) fn loaded_body_freq(
        self,
        empty_freq: f32,
        empty_mass: f32,
        mass: f32,
    ) -> f32 {
        match self {
            Engine::Classic => classic::load_share::loaded_body_freq(empty_freq),
            Engine::Depot => depot::load_share::loaded_body_freq(empty_freq, empty_mass, mass),
        }
    }

    /// Whether the joint `j` stands where its sections' tyres let go (`K-3`; Depot has no such
    /// place).
    pub(in crate::physics) fn joint_lets_tyres_go(self, j: &Joint, bodies: &[RigidBody]) -> bool {
        match self {
            Engine::Classic => classic::joint::at_alpha_limit(j, bodies),
            Engine::Depot => false,
        }
    }

    /// How the damper of the articulation `j`, bent by `alpha` (rad), resists its bending
    /// (N m s/rad): either way, and on top of that against bending further. None in OMSI
    /// Classic; Project Depot Physics has the joint damper of a real articulated bus (`D-9`).
    pub(in crate::physics) fn joint_damping(
        self,
        j: &Joint,
        bodies: &[RigidBody],
        alpha: f32,
    ) -> (f32, f32) {
        match self {
            Engine::Classic => (0.0, 0.0),
            // a puller's joint has no damper (`D-9`): only a pusher's, whose hinge is ahead
            // of the ball (`[coupling_pitch_offset]`)
            Engine::Depot if j.pitch_offset <= 0.0 => (0.0, 0.0),
            Engine::Depot => {
                let (l, f) = (&bodies[j.lead], &bodies[j.follow]);
                let steady = depot::joint::steady_alpha(
                    l.kappa,
                    j.anchor_lead.y - l.rot_pnt_long,
                    j.anchor_follow.y - f.rot_pnt_long,
                );
                depot::joint::damping(alpha, steady, l.forward_speed())
            }
        }
    }

    /// What the engine does to a train at the end of a step that ran: OMSI Classic puts the
    /// sections behind back on their joints (`K-2`); Depot leaves them where the solver
    /// left them.
    pub(in crate::physics) fn after_step(self, bodies: &mut [RigidBody], joints: &[Joint]) {
        match self {
            Engine::Classic => classic::joint::seat_followers(bodies, joints),
            Engine::Depot => {}
        }
    }
}

/// What the tyres of a body are asked to take across in a substep (`C-7`).
pub(in crate::physics) struct AcrossLoad<I> {
    /// The grip of all its tyres together (N).
    pub grip_all: f32,
    /// The bend's pull, less what a joint pushes the body with (N, to its right).
    pub across: f32,
    /// Each tyre's lever (m forward of the centre of gravity) and grip (N).
    pub tyres: I,
    /// The body's yaw rate (rad/s, body z), its forward speed (m/s), the substep (s) and its
    /// yaw inertia (kg m²).
    pub yaw_rate: f32,
    pub forward_speed: f32,
    pub h: f32,
    pub yaw_inertia: f32,
}

impl EngineState {
    /// Whether the tyres still hold the bend: all of them together (`C-7`), or axle by axle
    /// with the force it takes to start or stop the body turning (`D-3`, which keeps the yaw
    /// it measured).
    pub(in crate::physics) fn holds_across<I: Iterator<Item = (f32, f32)>>(
        &mut self,
        load: AcrossLoad<I>,
    ) -> bool {
        match self {
            EngineState::Classic { .. } => classic::grip::holds_across(load.grip_all, load.across),
            EngineState::Depot { yaw, .. } => {
                yaw.accel = depot::grip::yaw_accel(
                    yaw.accel,
                    load.yaw_rate,
                    yaw.last_rate,
                    load.forward_speed,
                    load.h,
                );
                yaw.last_rate = load.yaw_rate;
                depot::grip::holds_across(load.tyres, load.across, load.yaw_inertia * yaw.accel)
            }
        }
    }
}

/// A tyre on the ground as the forces of `D-8` read it: its wheel (the index into the body's
/// wheels) and what it stands on and how it moves (`depot::tyre::TyreInput`, whose tyre count
/// and steering this fills in).
pub(in crate::physics) struct SlipTyre {
    pub wheel: usize,
    pub load: f32,
    pub mu: f32,
    pub v_x: f32,
    pub v_y: f32,
}

impl EngineState {
    /// How much of the tyre forces from slip act on a body going `forward_speed` m/s: none
    /// under OMSI Classic (`C-7`), the handover weight of `D-8` under Project Depot Physics.
    pub(in crate::physics) fn slip_weight(&self, forward_speed: f32) -> f32 {
        match self {
            EngineState::Classic { .. } => 0.0,
            EngineState::Depot { .. } => depot::tyre::handover_weight(forward_speed),
        }
    }

    /// The force across each of `tyres` (N, to the tyre's right; in their order, into `out`)
    /// after a substep of `h` s, its slip angle lagged over its relaxation length, and whether
    /// any tyre slides (`D-8`), with the longitudinal slip its wheel has this substep (one force
    /// budget, see [`Self::force_along`]). OMSI Classic has no such forces (`C-7`).
    pub(in crate::physics) fn forces_across(
        &mut self,
        tyres: impl Iterator<Item = SlipTyre>,
        h: f32,
        out: &mut Vec<f32>,
    ) -> bool {
        out.clear();
        let EngineState::Depot { tyres: state, .. } = self else {
            return false;
        };
        let mut sliding = false;
        for t in tyres {
            let Some(s) = state.get_mut(t.wheel) else {
                out.push(0.0);
                continue;
            };
            let alpha_kin = depot::tyre::kinematic_slip_angle(t.v_x, t.v_y);
            s.slip_angle = if s.fresh {
                alpha_kin
            } else {
                depot::tyre::relax(s.slip_angle, alpha_kin, t.v_x, h)
            };
            s.fresh = false;
            let input = depot::tyre::TyreInput {
                load: t.load,
                mu: t.mu,
                tyres: s.tyres,
                steered: s.steered,
                v_x: t.v_x,
                kappa: s.kappa,
            };
            let f = depot::tyre::tyre_force(&input, s.slip_angle);
            s.last = Some(TyreTrace {
                load: input.load,
                mu: input.mu,
                tyres: input.tyres,
                steered: input.steered,
                v_x: input.v_x,
                kappa: input.kappa,
                slip_angle: s.slip_angle,
                x: f.x,
                y: f.y,
            });
            sliding |= f.sliding;
            out.push(f.y);
        }
        sliding
    }

    /// The force along the tyre of `contact` (N, forward), its wheel `wheel` turning by the drive,
    /// the brake and that force over a substep of `h` s, on a body that takes `weight` of the
    /// tyre forces from slip (`D-8`): the longitudinal slip the wheel's spin gives, through the
    /// tyre's one force budget with its slip angle. None where those forces do not act (OMSI
    /// Classic, and under the handover band), and the wheel turns as today (`advance_spin`).
    pub(super) fn force_along(
        &mut self,
        wheel: &mut RigidWheel,
        contact: &Contact,
        weight: f32,
        h: f32,
    ) -> Option<f32> {
        let EngineState::Depot { tyres: state, .. } = self else {
            return None;
        };
        if weight <= 0.0 {
            return None;
        }
        let i = contact.wheel?;
        let s = state.get_mut(i)?;
        let (v_x, r) = (contact.v_long, wheel.radius.max(0.05));
        let alpha = if s.fresh { 0.0 } else { s.slip_angle };
        let input = |omega: f32| depot::tyre::TyreInput {
            load: contact.grip,
            mu: contact.mu,
            tyres: s.tyres,
            steered: s.steered,
            v_x,
            kappa: depot::tyre::longitudinal_slip(omega, r, v_x),
        };
        let force = |omega: f32| depot::tyre::tyre_force(&input(omega), alpha).x;
        // (a turning wheel keeps up with the road as it speeds up or slows: its torques turn
        // only its slip, so that the drive and the brakes pass on as they do today, the wheels'
        // own inertia aside, as in OMSI 2's gripping wheel)
        // (and a wheel that gripped under today's rules, below the band or landing, starts
        // rolling with the road)
        let rolled = match s.road {
            Some(road) if wheel.spin != 0.0 => (v_x - road) / r,
            Some(_) => 0.0,
            None if wheel.slipping => 0.0,
            None => v_x / r - wheel.spin,
        };
        s.road = Some(v_x);
        let omega = depot::tyre::spin_step(
            depot::tyre::SpinInput {
                omega: wheel.spin + rolled,
                radius: r,
                inertia_inv: wheel.inertia_inv,
                drive: contact.drive,
                brake: contact.brake,
                h,
            },
            force,
        );
        let tyre = depot::tyre::tyre_force(&input(omega), alpha);
        s.kappa = depot::tyre::longitudinal_slip(omega, r, v_x);
        wheel.spin = omega;
        // (locked: the brake stopped it; slipping: its tyre passes its grip, spinning or
        // skidding, as the scripts and today's rules read it)
        wheel.locked = omega == 0.0 && contact.brake > 0.0;
        wheel.slipping = wheel.locked || tyre.sliding;
        wheel.turned(h);
        Some(tyre.x)
    }

    /// Marks the tyres of `wheels` (those off the ground, or a body under the handover band)
    /// to start their slip angle again from the kinematic one (`D-8`).
    pub(in crate::physics) fn tyres_restart(&mut self, wheels: impl Iterator<Item = usize>) {
        if let EngineState::Depot { tyres, .. } = self {
            for i in wheels {
                if let Some(t) = tyres.get_mut(i) {
                    t.fresh = true;
                    t.kappa = 0.0;
                    t.road = None;
                    t.last = None;
                }
            }
        }
    }
}

impl Joint {
    /// The curvature (1/m, positive to the right) the joint, bent by `alpha`, makes the
    /// follower turn on about its `[rot_pnt_long]` line: the way the lead carries the joint as
    /// well (`K-4`), or sin alpha over the follower's arm (Depot), the arm from the follower's
    /// own turning line (with steerable axles, the one `D-5` gives it). The follower's axles
    /// show it (`axle_steer`); its tyres do not steer unless it has steerable axles (`D-6`).
    pub(in crate::physics) fn follower_kappa(&self, alpha: f32, bodies: &[RigidBody]) -> f32 {
        let (l, f) = (&bodies[self.lead], &bodies[self.follow]);
        let follow_arm = self.anchor_follow.y - f.rot_pnt_long;
        match (&f.rules, &l.rules) {
            (EngineState::Classic { .. }, EngineState::Classic { file_rot_pnt_long }) => {
                classic::joint::follower_kappa(
                    alpha,
                    self.anchor_lead.y - *file_rot_pnt_long,
                    l.kappa,
                    follow_arm,
                )
            }
            // (a train runs one engine: the front section's file decides for all of them)
            _ => depot::joint::follower_kappa(alpha, follow_arm),
        }
    }
}
