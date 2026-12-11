//! The real world a session can follow (OpenWeather): the weather at a place now, and the
//! date and time there. Optional and off unless the player has typed their own OpenWeather
//! key; without it, or without the network, nothing of the game changes.
//!
//! `domain` holds what can be computed without the network (an answer read, a weather made of
//! it, the local time of a place, when to ask, which place counts); `implementation` the
//! network and the files on this PC (the key, the places, the place search); `interface` what
//! the launcher and the game call (`input`) and what it reads from the rest of the workspace
//! (`output`).

mod domain;
mod implementation;
mod interface;

pub use interface::input::*;

/// What `testing` reaches of the module's insides.
#[cfg(feature = "test-support")]
pub(crate) use implementation::search::parse_search;
