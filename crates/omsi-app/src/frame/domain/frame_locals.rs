//! What one phase of the redraw hands to the later ones (see `implementation/redraw.rs`).

use std::time::Instant;

/// The values the redraw's phases share within a frame.
pub(crate) struct FrameLocals {
    /// When this frame began (the pacing of the mirrors and the frame cap reads it).
    pub(crate) now: Instant,
    /// The time since the last frame (seconds), as measured.
    pub(crate) raw_dt: f32,
    /// The simulation's step: `raw_dt`, at most 0.1 s.
    pub(crate) dt: f32,
}
