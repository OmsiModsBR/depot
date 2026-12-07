//! The weather's rules: which weather comes next in the cycle, the physical model, a
//! storm's cells and whether the METAR sync runs in a session that is starting.

pub(crate) mod lightning;
pub(crate) mod metar_sync;
pub(crate) mod storm;
pub(crate) mod thunder;
pub(crate) mod weather_cycle;
pub(crate) mod weather_model;
