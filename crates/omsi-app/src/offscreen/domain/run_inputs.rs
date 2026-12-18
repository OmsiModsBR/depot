//! What the offscreen run fixes before its first frame and its frames only read.

use crate::core::cli::Args;
use crate::world::scene::World;
use glam::DVec3;
use omsi_render::Camera;
use std::path::Path;

/// The run's settings, world and weather as its frames see them: set once before the first
/// frame, read by every step (see `offscreen/implementation/step.rs`).
#[derive(Clone, Copy)]
pub(crate) struct RunInputs<'a> {
    pub(crate) args: &'a Args,
    /// The picture the run writes; the snapshots are named after it.
    pub(crate) out: &'a Path,
    pub(crate) settings: &'a crate::settings::Settings,
    pub(crate) graphics: omsi_cfg::GraphicsMode,
    pub(crate) world: &'a World,
    /// The camera the run was started with (`--cam`, or the map's start).
    pub(crate) camera: &'a Camera,
    /// Where the people and the traffic are put around: the player's bus, or the camera.
    pub(crate) center: DVec3,
    pub(crate) envir: Option<&'a omsi_content::Envir>,
    pub(crate) weather: &'a omsi_content::weather::Weather,
    /// The weather's precipitation, map-wide (kind, rate).
    pub(crate) precip: (i32, f32),
    pub(crate) run_clock: &'a omsi_sim::SimClock,
    /// The picture's width and height.
    pub(crate) size: (u32, u32),
    /// The picture's width over its height.
    pub(crate) view_aspect: f32,
    /// The simulation step, seconds.
    pub(crate) dt: f32,
}
