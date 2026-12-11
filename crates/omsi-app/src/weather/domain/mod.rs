//! The weather's rules: which weather comes next in the cycle, the physical model, a
//! storm's cells, whether the METAR sync runs in a session that is starting and how the
//! real world's weather changes.

pub(crate) mod lightning;
pub(crate) mod metar_sync;
pub(crate) mod real_world;
pub(crate) mod storm;
pub(crate) mod thunder;
pub(crate) mod weather_cycle;
pub(crate) mod weather_model;
