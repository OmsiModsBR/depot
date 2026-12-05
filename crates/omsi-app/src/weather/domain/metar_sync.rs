//! Whether the METAR sync runs in a session that is starting.
//!
//! The `metar_sync` setting is kept between sessions, so a session started with a weather
//! of its own (a weather file, a custom weather, the cycle, the map's natural weather) would
//! have it replaced by the real weather as soon as the first report came in. The weather
//! the session starts with wins instead: the launcher's choice for a new session, the saved
//! weather for a saved situation. Only a start with the real weather (`metar:<ICAO>`) keeps
//! the sync running.

/// The weather choice that is the real weather of an airport (`metar:<ICAO>`, the
/// launcher's "Current weather").
pub fn is_real_weather(choice: Option<&str>) -> bool {
    choice.is_some_and(|w| w.trim_start().starts_with("metar:"))
}

/// Whether the METAR sync runs in a session starting with weather `choice` while the
/// `metar_sync` setting is `setting`.
pub fn sync_at_start(setting: bool, choice: Option<&str>) -> bool {
    setting && is_real_weather(choice)
}
