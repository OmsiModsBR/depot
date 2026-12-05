use openomsi_game::testing::metar_sync::*;

#[test]
fn a_new_session_with_a_weather_of_its_own_does_not_sync_with_metar() {
    for choice in [
        Some("Weather/Rain.owt"),
        Some("custom:vis=20000;c=Cumulus 2"),
        Some("cycle"),
        Some(""),
        None,
    ] {
        assert!(!sync_at_start(true, choice), "{choice:?}");
    }
}

#[test]
fn a_session_starting_with_the_real_weather_keeps_the_sync_setting() {
    assert!(sync_at_start(true, Some("metar:SBSP")));
    assert!(sync_at_start(true, Some("metar:")));
    assert!(!sync_at_start(false, Some("metar:SBSP")));
}

#[test]
fn only_a_metar_choice_is_the_real_weather() {
    assert!(is_real_weather(Some("metar:EDDT")));
    assert!(!is_real_weather(Some("Weather/metar.owt")));
    assert!(!is_real_weather(None));
}
