//! The offscreen run (`--offscreen`): a scripted session rendered to pictures, with the
//! state trace, the ground-gap check and the map checks it can write.
//!
//! `implementation/` holds the procedures: `run.rs` is the run itself, `state_trace.rs`
//! the per-frame trace, `ground_gap.rs` the ground-gap check and `map_checks.rs` the
//! map checks asked for with `OMSI_` variables.

pub(crate) mod domain;
pub(crate) mod implementation;

pub(crate) use implementation::run::run_offscreen;
