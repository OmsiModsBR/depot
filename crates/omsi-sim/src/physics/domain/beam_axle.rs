//! A rigid (beam) axle of Project Depot Physics (`D-11`): where its springs grip the body, where
//! its tyres' side forces reach it, its anti-roll bar and how its dampers share bump and rebound.

/// One beam axle of a body (`D-11`): its two sides (`RigidWheel`s of `D-10`, which keep their own
/// travel) and what the axle's file entries give. Built with the body; `lateral` is its state.
#[derive(Debug, Clone, PartialEq)]
pub struct BeamAxle {
    /// The body's wheels that are its left and right side.
    pub(crate) sides: (usize, usize),
    /// The distance (m) between its tyres (`t_t`), from the two sides' attach points.
    pub(crate) tyre_track: f32,
    /// The distance (m) between its two springs and dampers (`t_s`).
    pub(crate) spring_track: f32,
    /// The height (m) over the road where its tyres' side forces reach the body (`h_rc`).
    pub(crate) roll_centre: f32,
    /// Its anti-roll bar (N m/rad) between the body's roll and the axle's (`K_bar`).
    pub(crate) antiroll: f32,
    /// The share of the damping its dampers take in rebound (`r`); without one they damp both
    /// ways alike and never pull.
    pub(crate) rebound_share: Option<f32>,
    /// Its tyres' side force (N, along the body's right) over the last substep: what the beam
    /// turns into a load moved between its tyres.
    pub(crate) lateral: f32,
}

impl BeamAxle {
    /// The spring track over the tyre track (`ρ`).
    pub(crate) fn ratio(&self) -> f32 {
        if self.tyre_track > 0.0 {
            (self.spring_track / self.tyre_track).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// What the other side and the beam give a side's step (`D-11`; for a side of no beam, its own
/// travel and damper alone).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BeamSide {
    /// The travel (m) the side's strut law reads: its spring's, as the beam's lever hands it to
    /// the side.
    pub(crate) travel: f32,
    /// The damping (N s/m) on the side's own rate, and the damping force (N) from the other
    /// side's rate.
    pub(crate) damping: f32,
    pub(crate) damping_other: f32,
    /// The anti-roll bar as a spring (N/m) on the travel difference, and that difference (m).
    pub(crate) bar: f32,
    pub(crate) bar_travel: f32,
    /// The force (N, up) the roll centre's moment puts on the side through the beam.
    pub(crate) jacking: f32,
    /// The damping part may take the strut below zero (an axle with a rebound share).
    pub(crate) pulls: bool,
}
