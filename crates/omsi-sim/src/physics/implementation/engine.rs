//! Where OMSI Classic and Project Depot Physics differ: one method per rule, each taking the
//! engine's own (`classic`, `depot`). Everything not here is common to both
//! (`docs/physics/common-model.md`); what each engine's rules do is in
//! `docs/physics/classic-model.md` and `docs/physics/depot-model.md`.

use super::tyre::Contact;
use super::{classic, depot};
use crate::physics::domain::params::WHEEL_RADIUS_MIN;
use crate::physics::domain::{
    Engine, EngineState, Joint, Payload, RigidBody, RigidWheel, SteerAxle, TyreContact, TyreState,
    TyreTrace,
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

    /// Whether each side of an axle is a mass of its own on a tyre spring under the strut
    /// (`D-10`); OMSI Classic's strut stands on the ground (`C-3`).
    pub(in crate::physics) fn unsprung_axles(self) -> bool {
        match self {
            Engine::Classic => false,
            Engine::Depot => true,
        }
    }

    /// Whether OMSI's per-frame damping takes the body's roll rate this substep (`C-8`): always
    /// under OMSI Classic; under Project Depot Physics not while a whole side is off the ground
    /// (`D-12`).
    pub(in crate::physics) fn damps_roll(self, body: &RigidBody) -> bool {
        match self {
            Engine::Classic => true,
            Engine::Depot => depot::rollover::roll_damped(body),
        }
    }

    /// Gives the axles of `body` their mass and tyre springs (`D-10`); Classic has none.
    pub(in crate::physics) fn fit_axles(self, body: &mut RigidBody, def: &Vehicle) {
        match self {
            Engine::Classic => {}
            Engine::Depot => depot::suspension::fit_axles(body, def),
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
    /// Classic; Project Depot Physics has the joint damper of a real pusher (`D-9`).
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
                let (either, further) = depot::joint::damping(alpha, steady, l.forward_speed());
                (either * j.damping_scale, further * j.damping_scale)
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

impl EngineState {
    /// How much of the tyre forces from slip act on a body going `forward_speed` m/s: none
    /// under OMSI Classic (`C-7`), the handover weight of `D-8` under Project Depot Physics.
    pub(in crate::physics) fn slip_weight(&self, forward_speed: f32) -> f32 {
        match self {
            EngineState::Classic { .. } => 0.0,
            EngineState::Depot { .. } => depot::tyre::handover_weight(forward_speed),
        }
    }

    /// The tyre of `contact` over a substep of `h` s on a body that takes `weight` of the tyre
    /// forces from slip (`D-8`), its speed across `v_y` (m/s, to its right): its slip angle
    /// lagged over its relaxation length, its wheel `wheel` turned by the drive, the brake and
    /// the tyre's force along, and its forces along and across from one budget. Returns the
    /// force along (N, forward); the one across waits for [`Self::tyre_across`]. None where
    /// those forces do not act (OMSI Classic, and under the handover band): the wheel turns as
    /// `C-4` has it (`advance_spin`).
    pub(super) fn tyre_step(
        &mut self,
        wheel: &mut RigidWheel,
        contact: &Contact,
        v_y: f32,
        weight: f32,
        h: f32,
    ) -> Option<f32> {
        let EngineState::Depot { tyres, .. } = self else {
            return None;
        };
        if weight <= 0.0 {
            return None;
        }
        let i = contact.wheel?;
        debug_assert!(i < tyres.len(), "wheel {i} has no tyre of D-8");
        let t = tyres.get_mut(i)?;
        let (v_x, r) = (contact.v_long, wheel.radius.max(WHEEL_RADIUS_MIN));
        let alpha_kin = depot::tyre::kinematic_slip_angle(v_x, v_y);
        // (a turning wheel keeps up with the road as it speeds up or slows: its torques turn
        // only its slip, so that the drive and the brakes pass on as `C-4` has them, the
        // wheels' own inertia aside; one that gripped under `C-4`, under the band or in the
        // air, starts rolling with the road)
        let (slip_angle, rolled) = match t.contact {
            TyreContact::Rolling { trace, road } => (
                depot::tyre::relax(trace.slip_angle, alpha_kin, v_x, h),
                if wheel.locked { 0.0 } else { (v_x - road) / r },
            ),
            TyreContact::Fresh if wheel.slipping => (alpha_kin, 0.0),
            TyreContact::Fresh => (alpha_kin, v_x / r - wheel.spin),
        };
        let input = |omega: f32| depot::tyre::TyreInput {
            load: contact.grip,
            mu: contact.mu,
            tyres: t.tyres,
            steered: t.steered,
            v_x,
            kappa: depot::tyre::longitudinal_slip(omega, r, v_x),
        };
        let spin = depot::tyre::spin_step(
            depot::tyre::SpinInput {
                omega: wheel.spin + rolled,
                radius: r,
                inertia_inv: wheel.inertia_inv,
                drive: contact.drive,
                brake: contact.brake,
                h,
            },
            |omega| depot::tyre::tyre_force(&input(omega), slip_angle).x,
        );
        let tyre_in = input(spin.omega());
        let f = depot::tyre::tyre_force(&tyre_in, slip_angle);
        t.contact = TyreContact::Rolling {
            trace: TyreTrace {
                load: tyre_in.load,
                mu: tyre_in.mu,
                tyres: tyre_in.tyres,
                steered: tyre_in.steered,
                v_x,
                kappa: tyre_in.kappa,
                slip_angle,
                x: f.x,
                y: f.y,
                sliding: f.sliding,
            },
            road: v_x,
        };
        wheel.spin = spin.omega();
        // (locked: the brake holds it; slipping: its tyre passes its grip, spinning or
        // skidding, as the scripts and `C-4` read it)
        wheel.locked = spin == depot::tyre::Spin::Locked && contact.brake > 0.0;
        wheel.slipping = wheel.locked || f.sliding;
        wheel.turned(h);
        Some(f.x)
    }

    /// The force across (N, to the tyre's right) of wheel `wheel`'s tyre and whether it slides,
    /// as [`Self::tyre_step`] gave it this substep (`D-8`); none under OMSI Classic.
    pub(in crate::physics) fn tyre_across(&self, wheel: usize) -> (f32, bool) {
        match self {
            EngineState::Depot { tyres, .. } => {
                debug_assert!(wheel < tyres.len(), "wheel {wheel} has no tyre of D-8");
                tyres
                    .get(wheel)
                    .and_then(TyreState::trace)
                    .map_or((0.0, false), |t| (t.y, t.sliding))
            }
            EngineState::Classic { .. } => (0.0, false),
        }
    }

    /// What the law of `D-8` took and gave for wheel `wheel`'s tyre in its last substep over
    /// the band (None under OMSI Classic, or while the tyre starts again).
    pub(in crate::physics) fn tyre_trace(&self, wheel: usize) -> Option<TyreTrace> {
        match self {
            EngineState::Depot { tyres, .. } => tyres.get(wheel).and_then(TyreState::trace),
            EngineState::Classic { .. } => None,
        }
    }

    /// A body that leans past the safety net (`C-8`): under Project Depot Physics it has tipped
    /// over and lies on its side (`D-12`), and the answer is true; under OMSI Classic it is set
    /// back on its wheels by the caller.
    pub(in crate::physics) fn tip_over(&mut self) -> bool {
        match self {
            EngineState::Depot { rollover, .. } => {
                rollover.tipped = true;
                true
            }
            EngineState::Classic { .. } => false,
        }
    }

    /// Starts the tyres of `wheels` again (those off the ground, or a body under the handover
    /// band, `D-8`).
    pub(in crate::physics) fn tyres_restart(&mut self, wheels: impl Iterator<Item = usize>) {
        if let EngineState::Depot { tyres, .. } = self {
            for i in wheels {
                if let Some(t) = tyres.get_mut(i) {
                    t.restart();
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
