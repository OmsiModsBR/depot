//! What the launcher and the game call for the real world.

pub use super::super::domain::localtime::{local_now, LocalNow};
pub use super::super::domain::place::{resolve, Candidates, Origin, Place};
pub use super::super::domain::forecast::{ahead, parse_forecast, STALE_S};
pub use super::super::domain::reading::{parse_current, ParseError, Reading};
pub use super::super::domain::sky::{intensity_of_mm_h, Ladder};
pub use super::super::domain::throttle::{Outcome, Throttle};
pub use super::super::implementation::client::{current_url, fetch_current, fetch_forecast, forecast_url, Fetched, FetchedForecast};
pub use super::super::implementation::search::{search_places, search_url, Hit, USER_AGENT};
pub use super::super::implementation::store::{
    forget_key, key_present, load_key, map_place, save_key, start_place, KeyFrom, RealWorldFile,
};
pub use super::super::implementation::weather::weather_of;
