//! What the launcher and the game call for the real world.

pub use super::super::domain::localtime::{local_now, LocalNow};
pub use super::super::domain::place::{resolve, Candidates, Origin, Place};
pub use super::super::domain::reading::{parse_current, ParseError, Reading};
pub use super::super::domain::sky::{intensity_of_mm_h, weather_of, Ladder};
pub use super::super::domain::throttle::{Outcome, Throttle};
#[cfg(not(target_os = "android"))]
pub use super::super::implementation::client::{fetch_current, Fetched};
#[cfg(not(target_os = "android"))]
pub use super::super::implementation::search::{search_places, Hit};
pub use super::super::implementation::search::{search_url, USER_AGENT};
pub use super::super::implementation::store::{
    forget_key, key_present, load_key, save_key, RealWorldFile,
};
