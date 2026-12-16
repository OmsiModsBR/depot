//! The real world's weather changes (OpenWeather): a reading every few minutes is reached
//! without a jump, one cloud type at a time, and rain turns to snow only through dry.

use omsi_content::weather::Weather;
use openomsi_game::testing::real_world::*;

fn w(clouds: &str, kind: f32, strength: f32, temp: f32) -> Weather {
    Weather {
        clouds: (clouds.into(), 1500.0),
        precip: vec![kind, strength, 0.0, 0.0, 0.0],
        temp: (temp, 5.0),
        fog: (50_000.0, 1.0),
        ..Default::default()
    }
}

#[test]
fn clear_to_overcast_goes_through_every_cloud_type() {
    let s = steps(&w("-1", 0.0, 0.0, 20.0), &w("Overcast 1", 1.0, 150.0, 16.0));
    let clouds: Vec<&str> = s.iter().map(|w| w.clouds.0.as_str()).collect();
    assert_eq!(
        clouds,
        ["Cumulus 1", "Cumulus 2", "Cumulus 3", "Overcast 1"]
    );
    // the numbers spread over the steps: the temperature falls a quarter each time
    assert!((s[0].temp.0 - 19.0).abs() < 0.01, "{}", s[0].temp.0);
    assert_eq!(s.last().unwrap().temp.0, 16.0);
    // the rain grows as rain: no step is half a kind
    assert!(s.iter().all(|w| w.precip[0] == 1.0));
}

#[test]
fn overcast_to_clear_comes_down_the_same_way() {
    let s = steps(&w("Overcast 1", 0.0, 0.0, 10.0), &w("-1", 0.0, 0.0, 10.0));
    let clouds: Vec<&str> = s.iter().map(|w| w.clouds.0.as_str()).collect();
    assert_eq!(clouds, ["Cumulus 3", "Cumulus 2", "Cumulus 1", "-1"]);
}

#[test]
fn the_same_cloud_type_is_one_step() {
    let s = steps(
        &w("Cumulus 2", 0.0, 0.0, 10.0),
        &w("Cumulus 2", 0.0, 0.0, 12.0),
    );
    assert_eq!(s.len(), 1);
}

#[test]
fn a_storm_is_reached_in_one_step() {
    assert_eq!(rung_of("Cumulonimbus"), None);
    let s = steps(
        &w("-1", 0.0, 0.0, 25.0),
        &w("Cumulonimbus", 1.0, 150.0, 22.0),
    );
    assert_eq!(s.len(), 1);
    assert_eq!(rung_of(""), Some(0));
    assert_eq!(rung_of(" overcast 1 "), Some(4));
}

#[test]
fn rain_turns_to_snow_only_through_dry() {
    let s = steps(
        &w("Overcast 1", 1.0, 150.0, 3.0),
        &w("Overcast 1", 2.0, 150.0, -1.0),
    );
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].precip[0], s[0].precip[1]), (1.0, 0.0));
    assert_eq!((s[1].precip[0], s[1].precip[1]), (2.0, 150.0));
    // and the snow then starts as snow
    let from = from_for_blend(&s[0], &s[1]);
    assert_eq!((from.precip[0], from.precip[1]), (2.0, 0.0));
}

#[test]
fn rain_that_stops_fades_out_as_rain() {
    let s = steps(
        &w("Overcast 1", 1.0, 150.0, 15.0),
        &w("Overcast 1", 0.0, 0.0, 15.0),
    );
    assert_eq!((s[0].precip[0], s[0].precip[1]), (1.0, 0.0));
}

#[test]
fn the_sun_is_at_the_real_place_with_its_offset() {
    let p = sun_place(-23.55, -46.63, -3 * 3600);
    assert_eq!(
        (p.latitude, p.longitude, p.timezone),
        (-23.55, -46.63, -3.0)
    );
    assert!(p.dst.is_empty());
    assert_eq!(sun_place(53.55, 9.99, 3600).timezone, 1.0);
}

#[test]
fn a_new_offset_keeps_the_maps_own_sun() {
    let map = omsi_sim::daylight::SunPlace {
        latitude: 52.5,
        longitude: 13.4,
        timezone: 1.0,
        dst: vec![(20260329, 20261025, 2.0, 3.0, 1.0)],
    };
    // the real time starts: the map's sun is kept
    let kept = map_sun_to_keep(&map, None, None);
    assert_eq!(kept.as_ref(), Some(&map));
    // the place's sun with the saved offset is in use when OpenWeather gives another one
    let placed = sun_place(-23.55, -46.63, -3 * 3600);
    assert_eq!(
        map_sun_to_keep(&placed, Some(&placed), kept),
        Some(map.clone())
    );
    // a world loaded later sets a map's sun again: that one is kept
    let other = sun_place(48.1, 11.6, 3600);
    assert_eq!(
        map_sun_to_keep(&other, Some(&placed), Some(map)),
        Some(other)
    );
}
