//! The weather choice's launcher side (`omsi_launcher_lib::weather`): a weather typed by hand
//! (`custom:`), the physical model's choice and the airports of the METAR list.

use omsi_launcher_lib::weather::*;

#[test]
fn custom_weather_reads_back_what_it_wrote() {
    let w = CustomWeather {
        visibility_m: 1200.0,
        wind_dir: 270.0,
        wind_speed: 6.5,
        temp_c: -3.0,
        humidity: 88.0,
        cloud: 4,
        precip: 2,
        snow_cover: true,
        ..CustomWeather::default()
    };
    let text = w.encode();
    assert!(text.starts_with("custom:"));
    assert_eq!(custom_weather(Some(&text)), Some(w));
}

#[test]
fn custom_weather_is_kept_within_its_bounds() {
    let mut w = CustomWeather {
        visibility_m: 10.0,
        wind_dir: 400.0,
        cloud: 99,
        precip: 7,
        ..CustomWeather::default()
    };
    w.normalize();
    assert_eq!(w.visibility_m, 50.0);
    assert_eq!(w.wind_dir, 40.0);
    assert_eq!(w.cloud, CUSTOM_CLOUDS.len() - 1);
    assert_eq!(w.precip, CUSTOM_PRECIP.len() as i32 - 1);
}

#[test]
fn only_a_custom_choice_is_a_custom_weather() {
    assert_eq!(custom_weather(None), None);
    assert_eq!(custom_weather(Some("natural")), None);
    assert_eq!(custom_weather(Some("Weather/fog.owt")), None);
    assert_eq!(
        custom_weather(Some("CUSTOM:t=20")).map(|w| w.temp_c),
        Some(20.0)
    );
}

#[test]
fn natural_is_the_model_and_so_is_no_choice() {
    assert!(is_natural(None));
    assert!(is_natural(Some(" Natural ")));
    assert!(!is_natural(Some("custom:t=20")));
    assert!(!is_natural(Some("metar:EDDB")));
}

#[test]
fn the_metar_list_always_offers_berlin_brandenburg() {
    let dir = std::env::temp_dir().join(format!("depot-weather-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Weather")).unwrap();
    std::fs::write(
        dir.join("Weather/ICAO.txt"),
        "lowg - Graz\nEDDH - Hamburg\nnot a line\nED1 - too short\nEDDH - again\n",
    )
    .unwrap();
    let list = metar_airports(&dir);
    let codes: Vec<&str> = list.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(codes, ["EDDB", "EDDH", "LOWG"]);
    assert_eq!(list[2].1, "lowg - Graz");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_form_lists_every_setting_with_a_name_and_a_value() {
    let w = CustomWeather::default();
    for i in 0..CUSTOM_FIELDS {
        assert!(!CustomWeather::field_label(i).is_empty(), "setting {i}");
        if !CustomWeather::field_is_switch(i) {
            assert!(!w.field_value(i).is_empty(), "setting {i}");
        }
    }
    assert_eq!(CustomWeather::field_label(CUSTOM_FIELDS), "");
}

#[test]
fn stepping_the_form_moves_each_setting_and_keeps_it_in_bounds() {
    let mut w = CustomWeather::default();
    // the cloud base means something only with clouds
    assert!(!w.field_enabled(7));
    w.field_step(6, 1);
    assert_eq!(w.cloud, 1);
    assert!(w.field_enabled(7));
    // 50 m by 50, then 250 m by 250 past a kilometre
    w.field_step(7, 1);
    assert_eq!(w.cloud_base_m, 100.0);
    w.cloud_base_m = 1000.0;
    w.field_step(7, 1);
    assert_eq!(w.cloud_base_m, 1250.0);
    w.cloud_base_m = 4900.0;
    w.field_step(7, 1);
    w.field_step(7, 1);
    assert_eq!(w.cloud_base_m, 5000.0);
    // visibility runs from 50 m to 50 km
    for _ in 0..60 {
        w.field_step(0, -1);
    }
    assert_eq!(w.visibility_m, 50.0);
    for _ in 0..80 {
        w.field_step(0, 1);
    }
    assert_eq!(w.visibility_m, 50_000.0);
    // the wind turns round
    w.field_step(2, -1);
    assert_eq!(w.wind_dir, 355.0);
    // switches flip
    w.field_step(11, 1);
    assert!(w.snow_cover && w.field_on(11));
    w.field_step(11, 1);
    assert!(!w.snow_cover);
    // the precipitation kind stops at the ends of its list
    for _ in 0..5 {
        w.field_step(8, 1);
    }
    assert_eq!(w.precip, 2);
}
