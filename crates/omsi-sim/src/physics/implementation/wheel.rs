//! A wheel of the body ([`RigidWheel`]) and its own turning - gripping, slipping or locked,
//! as OMSI keeps it.

use super::tyre::Contact;
use crate::physics::domain::params::{DROOP, GRAVITY, SLIP_MARGIN, STANDING, WHEEL_RADIUS_MIN};
use crate::physics::domain::{RigidWheel, SuspensionLaw};
use glam::{DVec3, Quat, Vec3};

pub(super) fn sign(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

impl RigidWheel {
    /// One substep of the wheel's turning:
    /// a gripping wheel turns with the ground and starts to slip when what it has to pass
    /// on (`f_long`, before the friction circle cut it) is more than the road takes; a
    /// slipping one turns by its drive, its brake and the sliding friction, locks when the
    /// brake stops it, and grips again when its speed crosses the ground's.
    pub(super) fn advance_spin(&mut self, c: &Contact, f_long_wanted: f32, h: f32) {
        let r = self.radius.max(WHEEL_RADIUS_MIN);
        let ground = c.v_long / r;
        let mu_n = c.mu * c.grip;
        if !self.slipping {
            let wanted = if c.v_long.abs() > STANDING {
                c.drive - c.brake * c.v_long.signum()
            } else {
                f_long_wanted
            };
            if wanted.abs() > mu_n * SLIP_MARGIN && mu_n > 0.0 {
                self.slipping = true;
                self.locked = false;
                self.spin = ground;
            } else {
                self.spin = ground;
            }
        }
        if self.slipping {
            let slide_before = self.spin * r - c.v_long;
            if self.locked {
                // it turns again when the road's pull and the drive beat the brake
                if (sign(-c.v_long) * mu_n - c.drive).abs() > c.brake {
                    self.locked = false;
                } else {
                    self.spin = 0.0;
                }
            }
            if !self.locked {
                let before = self.spin;
                self.spin += h
                    * self.inertia_inv
                    * (c.drive - sign(self.spin) * c.brake - sign(slide_before) * mu_n);
                if before != 0.0 && sign(before) != sign(self.spin) && c.brake > 0.0 {
                    self.spin = 0.0;
                    self.locked = true;
                }
            }
            let slide_after = self.spin * r - c.v_long;
            // gripping again: the wheel's speed crossed the ground's (or both stand)
            // (a slide that only now begins - zero before - has crossed nothing)
            if sign(slide_after) * sign(slide_before) < 0.0
                || (c.v_long.abs() < STANDING
                    && self.spin.abs() * r < STANDING
                    && c.drive.abs() <= c.brake.max(mu_n))
            {
                self.slipping = false;
                self.locked = false;
                self.spin = ground;
            }
        }
        self.turned(h);
    }

    /// The wheel's revolutions and its turn about its axle after a substep of `h` s at its spin.
    pub(super) fn turned(&mut self, h: f32) {
        self.rpm = self.spin * 60.0 / std::f32::consts::TAU;
        self.rotation_deg = (self.rotation_deg + self.spin.to_degrees() * h).rem_euclid(360.0);
    }

    /// Compression the static load gives with the current spring factor: under `D-10`, where
    /// the side's law carries its share of the body (an air side at its design travel at the
    /// nominal pressure).
    pub fn rest_compression(&self) -> f32 {
        let sf = self.spring_factor.max(0.05);
        let (t0, k) = (self.design_travel, self.spring.max(1.0));
        let p0 = self.strut_rest_load();
        match self.law {
            SuspensionLaw::Linear | SuspensionLaw::Leaf => self.rest_load / (self.spring * sf),
            // sf P0 + k (s - t0) = P0
            SuspensionLaw::Air => t0 + (1.0 - sf) * p0 / k,
            // steel s + sf air + (k - steel) (s - t0) = P0
            SuspensionLaw::Mixed { steel_share } => {
                let (steel, air) = self.mixed_split(steel_share);
                (p0 - sf * air + (k - steel) * t0) / k
            }
        }
    }

    /// `D-10`: the strut's load at rest (N), the side's share of the empty vehicle less its own
    /// weight.
    pub(crate) fn strut_rest_load(&self) -> f32 {
        (self.rest_load - self.unsprung * GRAVITY).max(0.0)
    }

    /// `D-10`: a mixed side's steel stiffness (N/m), which carries `steel_share` of the strut's
    /// load at the design travel (at most `achse_feder`), and the load (N) its air spring carries
    /// there at the nominal pressure.
    pub(crate) fn mixed_split(&self, steel_share: f32) -> (f32, f32) {
        let p0 = self.strut_rest_load();
        let wanted = if self.design_travel > 0.0 {
            steel_share * p0 / self.design_travel
        } else {
            self.spring
        };
        (wanted.min(self.spring), (1.0 - steel_share) * p0)
    }
}

/// Where a wheel's tyre is in the world this substep: its plane (forward and right, turned by
/// the wheel's steering angle, and forward on the level), and its hub with the spring
/// unloaded (`hub0`) and where the strut holds it now (`hub`, at most the droop below).
pub(super) struct TyreFrame {
    pub(super) fwd: Vec3,
    pub(super) right: Vec3,
    pub(super) fwd_h: Vec3,
    pub(super) hub0: DVec3,
    pub(super) hub: DVec3,
}

impl TyreFrame {
    /// Wheel `w`'s tyre on a body turned by `rot` whose centre of gravity (`cog`, body frame)
    /// stands at `position`.
    pub(super) fn of(w: &RigidWheel, rot: Quat, position: DVec3, cog: Vec3) -> TyreFrame {
        let up = rot.mul_vec3(Vec3::Z);
        let ang = w.steer;
        let fwd = rot.mul_vec3(Vec3::new(ang.sin(), ang.cos(), 0.0));
        let right = rot.mul_vec3(Vec3::new(ang.cos(), -ang.sin(), 0.0));
        let hub0 = position + rot.mul_vec3(w.attach - cog).as_dvec3();
        let hub = hub0 + (up * w.compression.max(-DROOP)).as_dvec3();
        TyreFrame {
            fwd,
            right,
            fwd_h: Vec3::new(fwd.x, fwd.y, 0.0).normalize_or(Vec3::Y),
            hub0,
            hub,
        }
    }
}
