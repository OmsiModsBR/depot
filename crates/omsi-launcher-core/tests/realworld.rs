//! The real world's launcher side (`omsi_launcher_lib::realworld`): reading OpenWeather's
//! answer, turning it into a weather of the game, the place a session follows, the local time
//! there and how often to ask. Fixtures only: no test talks to OpenWeather or Nominatim.

use omsi_launcher_lib::realworld::*;

const CLEAR: &str = r#"{"coord":{"lon":-46.6333,"lat":-23.5505},"weather":[{"id":800,"main":"Clear"}],"main":{"temp":27.4,"pressure":1017,"humidity":48},"visibility":10000,"wind":{"speed":2.6,"deg":120},"clouds":{"all":4},"dt":1733850000,"timezone":-10800,"name":"São Paulo","cod":200}"#;
const RAIN: &str = r#"{"weather":[{"id":501,"main":"Rain"}],"main":{"temp":21.3,"pressure":1010,"humidity":90},"visibility":6000,"wind":{"speed":5.2,"deg":20},"clouds":{"all":100},"rain":{"1h":3.2},"dt":1733857200,"cod":200}"#;
const SNOW: &str = r#"{"weather":[{"id":601,"main":"Snow"}],"main":{"temp":-3.0,"pressure":1005,"humidity":88},"visibility":1200,"wind":{"speed":4.0,"deg":300},"clouds":{"all":100},"snow":{"1h":1.4},"dt":1733857200,"timezone":3600,"cod":200}"#;
const STORM_NO_RATE: &str = r#"{"weather":[{"id":211,"main":"Thunderstorm"}],"main":{"temp":29.0,"pressure":1007,"humidity":80},"visibility":8000,"wind":{"speed":7.0,"deg":200},"clouds":{"all":90},"dt":1733857200,"cod":200}"#;
const ERR401: &str = r#"{"cod":401,"message":"Invalid API key. Please see https://openweathermap.org/faq#error401 for more info."}"#;

fn read(body: &str) -> Reading {
    parse_current(body).unwrap()
}

#[test]
fn rain_maps_like_a_metar_report_would() {
    let w = weather_of(&read(RAIN), "Rio");
    assert_eq!(w.precip[0], 1.0);
    // 3.2 mm/h lies between METAR's light (70) and moderate (150) rain
    assert!(
        w.precip[1] > 100.0 && w.precip[1] < 150.0,
        "{}",
        w.precip[1]
    );
    assert_eq!(w.fog.0, 6000.0);
    assert_eq!(w.clouds.0, "Overcast 1");
    assert_eq!(w.ground_wet, [80.0, 255.0, 115.0]);
    assert!(!w.snow);
    assert_eq!(w.path.to_string_lossy(), "real:Rio");
}

#[test]
fn ten_kilometres_is_unlimited_like_cavok() {
    let r = read(CLEAR);
    let w = weather_of(&r, "São Paulo");
    assert_eq!(w.fog.0, 50_000.0);
    assert_eq!(w.clouds.0, "-1");
    assert_eq!(w.precip[0], 0.0);
    assert_eq!(r.utc_offset_s, Some(-10800));
    assert_eq!(r.name, "São Paulo");
}

#[test]
fn snow_below_two_degrees_lies_on_the_ground() {
    let w = weather_of(&read(SNOW), "Hamburg");
    assert_eq!(w.precip[0], 2.0);
    assert!(w.snow);
    assert_eq!(w.temp.0, -3.0);
}

#[test]
fn a_storm_without_an_amount_uses_the_condition_code() {
    let w = weather_of(&read(STORM_NO_RATE), "x");
    assert_eq!((w.precip[0], w.precip[1]), (1.0, 150.0));
    assert_eq!(w.clouds.0, "Cumulonimbus");
    assert_eq!(w.storm_cover, Some(4));
}

#[test]
fn an_error_answer_is_never_a_clear_day() {
    assert!(matches!(
        parse_current(ERR401),
        Err(ParseError::Api { cod: 401, .. })
    ));
    assert_eq!(parse_current("<html>"), Err(ParseError::NotJson));
    assert_eq!(
        parse_current(r#"{"cod":200}"#),
        Err(ParseError::Missing("main.temp"))
    );
}

#[test]
fn an_offset_no_time_zone_has_is_dropped() {
    let r = read(&CLEAR.replace("-10800", "90000"));
    assert_eq!(r.utc_offset_s, None);
}

#[test]
fn rain_strength_lands_near_the_metar_steps() {
    assert_eq!(intensity_of_mm_h(0.0), 0.0);
    assert!((intensity_of_mm_h(1.0) - 70.0).abs() < 10.0);
    assert!((intensity_of_mm_h(4.0) - 150.0).abs() < 10.0);
    assert!((intensity_of_mm_h(10.0) - 230.0).abs() < 10.0);
    assert_eq!(intensity_of_mm_h(100.0), 255.0);
}

#[test]
fn the_cloud_type_does_not_flicker_on_an_edge() {
    let mut prev = None;
    let mut changes = 0;
    for i in 0..200 {
        // the cover wobbles by a hundredth around the Cumulus 2/3 edge
        let c = 0.55 + if i % 2 == 0 { 0.01 } else { -0.01 };
        let l = Ladder::of_cover(c, prev);
        if prev.is_some() && prev != Some(l) {
            changes += 1;
        }
        prev = Some(l);
    }
    assert!(changes <= 1, "{changes}");
    assert_eq!(Ladder::of_cover(0.0, None), Ladder::Clear);
    assert_eq!(Ladder::of_cover(1.0, None), Ladder::Overcast);
}

// 2026-12-11 00:03:50 UTC
const T: f64 = 1_796_947_430.0;

#[test]
fn sao_paulo_is_three_hours_behind_and_still_the_tenth() {
    let n = local_now(T, -3 * 3600).unwrap();
    assert_eq!((n.year, n.month, n.day), (2026, 12, 10));
    assert_eq!(n.secs, f64::from(21 * 3600 + 3 * 60 + 50));
}

#[test]
fn hamburg_is_the_eleventh_already() {
    let n = local_now(T, 3600).unwrap();
    assert_eq!((n.month, n.day), (12, 11));
    assert_eq!(n.secs, f64::from(3600 + 3 * 60 + 50));
}

#[test]
fn the_new_year_and_a_leap_day_turn_over() {
    // 2027-12-31 23:30 UTC: still 2027 in London, already 2028 in Hamburg
    let t = 1_830_295_800.0;
    let n = local_now(t, 0).unwrap();
    let m = local_now(t, 3600).unwrap();
    assert_eq!((n.year, n.month, n.day), (2027, 12, 31));
    assert_eq!((m.year, m.month, m.day, m.secs), (2028, 1, 1, 1800.0));
    let d = local_now(1_835_395_200.0, 0).unwrap(); // 2028-02-29 00:00 UTC
    assert_eq!((d.year, d.month, d.day), (2028, 2, 29));
}

#[test]
fn absurd_offsets_are_refused() {
    assert!(local_now(T, 20 * 3600).is_none());
    assert!(local_now(T, -13 * 3600).is_none());
    assert!(local_now(f64::NAN, 0).is_none());
}

#[test]
fn the_first_place_that_applies_wins() {
    let sp = Place::new("São Paulo", -23.55, -46.63).unwrap();
    let ber = Place::new("Berlin", 52.5, 13.4).unwrap();
    let mut c = Candidates {
        default_place: Some(sp.clone()),
        ..Default::default()
    };
    assert_eq!(resolve(&c).unwrap().1, Origin::DefaultPlace);
    c.map_files = Some(ber.clone());
    assert_eq!(resolve(&c).unwrap().1, Origin::MapFiles);
    c.saved_for_map = Some(sp.clone());
    assert_eq!(resolve(&c).unwrap().1, Origin::SavedForMap);
    c.session = Some(ber);
    assert_eq!(
        resolve(&c).unwrap(),
        (c.session.clone().unwrap(), Origin::Session)
    );
    assert!(resolve(&Candidates::default()).is_none());
}

#[test]
fn a_place_is_sent_to_a_hundredth_of_a_degree() {
    let p = Place::new("  Santana  ", -23.50312, -46.62507).unwrap();
    assert_eq!(p.name, "Santana");
    assert_eq!(p.rounded(), (-23.5, -46.63));
    assert_eq!(p.key(), "-23.50,-46.63");
    assert!(Place::new("", 0.0, 0.0).is_none());
    assert!(Place::new("", 91.0, 0.0).is_none());
    assert!(Place::new("", f64::NAN, 1.0).is_none());
    assert_eq!(
        Place::parse_lat_lon(" -23.55 , -46.63 "),
        Some((-23.55, -46.63))
    );
    assert_eq!(Place::parse_lat_lon("-23.55"), None);
}

#[test]
fn asking_keeps_to_the_interval_and_backs_off_after_errors() {
    let mut t = Throttle::new(600.0);
    assert!(t.due(0.0));
    t.record(0.0, Outcome::Ok);
    assert!(!t.due(599.0));
    assert!(t.due(600.0));
    t.record(600.0, Outcome::Failed);
    assert!(!t.due(610.0));
    assert!(t.due(630.0));
    for _ in 0..10 {
        t.record(1000.0, Outcome::Failed);
    }
    // never waits longer than the interval after a failure
    assert!(t.due(1600.0));
    t.record(2000.0, Outcome::TooMany);
    assert!(!t.due(5000.0));
    assert!(t.due(5600.0));
    // an interval outside 5..30 minutes is held to it
    assert_eq!(Throttle::new(10.0).interval(), 300.0);
    assert_eq!(Throttle::new(99_999.0).interval(), 1800.0);
}

#[test]
fn a_refused_key_stops_the_asking() {
    let mut t = Throttle::new(600.0);
    t.record(0.0, Outcome::Unauthorized);
    assert!(t.stopped());
    assert!(!t.due(99_999.0));
    t.now(100_000.0);
    assert!(!t.due(100_000.0));
}

#[test]
fn a_place_search_sends_only_the_text_typed() {
    assert!(search_url("ab").is_none());
    assert!(search_url(&"x".repeat(201)).is_none());
    let u = search_url("Santana, São Paulo").unwrap();
    assert_eq!(
        u,
        "https://nominatim.openstreetmap.org/search?q=Santana%2C%20S%C3%A3o%20Paulo&format=jsonv2&limit=5"
    );
    assert!(USER_AGENT.starts_with("ProjectDepot"));
}

#[test]
fn the_real_world_file_keeps_places_by_map_folder() {
    let mut f = RealWorldFile::default();
    assert_eq!(f.interval_s(), 600.0);
    f.interval_min = 2;
    assert_eq!(f.interval_s(), 300.0);
    assert_eq!(
        RealWorldFile::map_key("C:\\OMSI 2\\maps\\SP Norte Noroeste ficticio V2\\global.cfg"),
        "sp norte noroeste ficticio v2"
    );
    let sp = Place::new("São Paulo", -23.55, -46.63).unwrap();
    f.map_places.insert(
        RealWorldFile::map_key("maps/SP Norte/global.cfg"),
        sp.clone(),
    );
    f.offsets.insert(sp.key(), -10800);
    assert_eq!(f.place_for_map("/x/Maps/sp norte/global.cfg"), Some(&sp));
    assert_eq!(f.offset_of(&sp), Some(-10800));
    let back: RealWorldFile = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back, f);
    // an old or partial file still reads
    let empty: RealWorldFile = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, RealWorldFile::default());
}

/// A place search's answer reads as places; one without coordinates, or no list at all, as
/// none.
#[test]
fn a_search_answer_reads_as_places_and_junk_as_none() {
    use omsi_launcher_lib::testing::realworld::parse_search;
    let hits = parse_search(
        r#"[{"display_name":"Santana, São Paulo","type":"suburb","lat":"-23.5030","lon":"-46.6251"},{"display_name":"no coordinates"}]"#,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, "suburb");
    assert!((hits[0].lat + 23.503).abs() < 1e-9);
    assert!(parse_search("<html>").is_empty());
    assert!(parse_search(r#"{"error":"x"}"#).is_empty());
}

// What a free key gets from "Current weather" (the shape the service documents): the clouds in
// `clouds.all`, the rain in `rain.1h`, the visibility in metres, the zone in `timezone`.
const FREE_KEY_MIAMI: &str = r#"{"coord":{"lon":-80.19,"lat":25.77},"weather":[{"id":500,"main":"Rain","description":"light rain","icon":"10d"}],"base":"stations","main":{"temp":27.8,"feels_like":31.9,"temp_min":26.0,"temp_max":29.0,"pressure":1016,"humidity":78},"visibility":9000,"wind":{"speed":4.6,"deg":90,"gust":7.2},"rain":{"1h":0.9},"clouds":{"all":75},"dt":1733857200,"sys":{"type":1,"id":4896,"country":"US","sunrise":1733830000,"sunset":1733868000},"timezone":-18000,"id":4164138,"name":"Miami","cod":200}"#;
// What One Call answers a free key (any version): the reason the game must not ask it.
const ONE_CALL_FREE_KEY_401: &str = r#"{"cod":401, "message": "Please note that using One Call 4.0 requires a separate subscription to the One Call by Call plan. Learn more here https://openweathermap.org/price."}"#;

#[test]
fn a_free_key_is_asked_current_weather_and_nothing_else() {
    let p = Place::new("Miami", 25.7743, -80.1937).unwrap();
    let url = current_url("0123456789abcdef0123456789abcdef", &p);
    assert_eq!(
        url,
        "https://api.openweathermap.org/data/2.5/weather?lat=25.77&lon=-80.19&units=metric&appid=0123456789abcdef0123456789abcdef"
    );
    assert!(!url.contains("onecall"));
}

#[test]
fn the_current_weather_answer_of_a_free_key_is_read() {
    let r = read(FREE_KEY_MIAMI);
    assert_eq!(r.clouds_pct, 75.0);
    assert_eq!(r.visibility_m, 9000.0);
    assert!((r.rain_mm_h - 0.9).abs() < 1e-6);
    assert_eq!(r.code, 500);
    assert_eq!(r.utc_offset_s, Some(-18000));
    assert_eq!(r.name, "Miami");
}

#[test]
fn a_one_call_refusal_is_an_error_never_a_weather() {
    assert!(matches!(
        parse_current(ONE_CALL_FREE_KEY_401),
        Err(ParseError::Api { cod: 401, .. })
    ));
}

// A forecast answer (`/data/2.5/forecast`): steps three hours apart, `rain.3h` in millimetres.
const FORECAST: &str = r#"{"cod":"200","message":0,"cnt":3,"list":[
{"dt":1733857200,"main":{"temp":28.0,"pressure":1015,"humidity":70},"weather":[{"id":500}],"clouds":{"all":60},"wind":{"speed":4.0,"deg":350},"visibility":9000,"pop":0.4,"rain":{"3h":0.6}},
{"dt":1733868000,"main":{"temp":24.0,"pressure":1013,"humidity":85},"weather":[{"id":501}],"clouds":{"all":100},"wind":{"speed":8.0,"deg":10},"visibility":4000,"pop":0.9,"rain":{"3h":9.0}},
{"dt":1733878800,"weather":[{"id":800}]},
{"dt":1733889600,"main":{"temp":22.0},"weather":[{"id":800}],"clouds":{"all":0}}],"city":{"name":"Miami","timezone":-18000}}"#;

#[test]
fn a_forecast_answer_is_read_in_millimetres_an_hour_and_unreadable_steps_are_left_out() {
    let steps = parse_forecast(FORECAST).unwrap();
    assert_eq!(steps.len(), 3);
    assert!((steps[1].rain_mm_h - 3.0).abs() < 1e-6);
    assert_eq!(steps[1].code, 501);
    assert_eq!(steps[2].temp_c, 22.0);
    assert!(matches!(
        parse_forecast(r#"{"cod":401,"message":"Invalid API key"}"#),
        Err(ParseError::Api { cod: 401, .. })
    ));
    assert_eq!(parse_forecast("<html>"), Err(ParseError::NotJson));
    assert!(parse_forecast(r#"{"cod":"200","list":[]}"#).is_err());
}

#[test]
fn the_forecast_url_asks_the_free_forecast_service() {
    let p = Place::new("Miami", 25.7743, -80.1937).unwrap();
    assert_eq!(
        forecast_url("0123456789abcdef0123456789abcdef", &p),
        "https://api.openweathermap.org/data/2.5/forecast?lat=25.77&lon=-80.19&units=metric&appid=0123456789abcdef0123456789abcdef"
    );
}

#[test]
fn the_weather_heads_toward_the_next_step_by_the_share_of_the_way() {
    let steps = parse_forecast(FORECAST).unwrap();
    let mut now = read(FREE_KEY_MIAMI);
    now.dt = 1733857200;
    now.wind_dir = 350.0;
    // 10 minutes of the 3 hours to the next step: a small move toward it
    let a = ahead(&now, &steps, now.dt + 600).unwrap();
    assert!(a.clouds_pct > now.clouds_pct && a.clouds_pct < 100.0);
    assert!(a.temp_c < now.temp_c && a.temp_c > 24.0);
    assert_eq!(a.code, now.code);
    assert_eq!(a.name, "Miami");
    assert_eq!(a.utc_offset_s, Some(-18000));
    // halfway: the condition of the step; the wind goes the short way round (350 to 10 via 0)
    let half = ahead(&now, &steps, now.dt + 5400).unwrap();
    assert_eq!(half.code, 501);
    assert!(half.wind_dir < 5.0 || half.wind_dir > 355.0, "{}", half.wind_dir);
    // never past the step
    let far = ahead(&now, &steps, now.dt + 100_000).unwrap();
    assert_eq!(far.clouds_pct, 100.0);
}

#[test]
fn a_forecast_with_no_step_ahead_or_too_old_is_not_used() {
    let steps = parse_forecast(FORECAST).unwrap();
    let mut now = read(FREE_KEY_MIAMI);
    now.dt = 1733889600 + 10;
    assert!(ahead(&now, &steps, now.dt + 600).is_none());
    // the next step is further than four hours away
    now.dt = 1733857200 - 5 * 3600;
    assert!(ahead(&now, &steps, now.dt + 600).is_none());
    assert!(ahead(&now, &[], now.dt + 600).is_none());
}

#[test]
fn smooth_transitions_are_on_unless_the_file_says_off() {
    assert!(RealWorldFile::default().smooth());
    let off: RealWorldFile = serde_json::from_str(r#"{"smooth_off":true}"#).unwrap();
    assert!(!off.smooth());
    // an older file with no such field keeps them on
    let old: RealWorldFile = serde_json::from_str(r#"{"interval_min":15}"#).unwrap();
    assert!(old.smooth());
}
