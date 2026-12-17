//! Project Depot Physics' rules, where they differ from OMSI Classic's (spec 002): what each of
//! them does is in the model document `docs/physics/depot-model.md`.

pub(super) mod beam_axle;
pub(super) mod grip;
pub(super) mod joint;
pub(super) mod load_share;
pub(super) mod rollover;
pub(crate) mod steering;
pub(super) mod suspension;
pub(crate) mod tyre;
