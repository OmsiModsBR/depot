//! The `clouds` setting changed while the game runs (spec 001, FR-020e): the cloud cover of
//! the next picture is the one a game started with that choice has, whatever the choice was
//! before.

use omsi_content::weather::Weather;
use openomsi_game::testing::weather_setup::*;

fn weather(kind: &str) -> Weather {
    Weather {
        fog: (50000.0, 1.0),
        clouds: (kind.into(), 100.0),
        precip: vec![0.0; 5],
        ..Default::default()
    }
}

fn density(w: &Weather) -> f32 {
    let clock = omsi_sim::SimClock::default();
    let daylight = omsi_sim::Daylight::compute(&clock, None);
    weather_lighting(
        &daylight,
        w,
        precip_here(w, None),
        [0.0; 2],
        0.0,
        false,
        omsi_cfg::GraphicsMode::VanillaPlus,
    )
    .cloud_density
}

fn lighting(w: &Weather, graphics: omsi_cfg::GraphicsMode) -> omsi_render::Lighting {
    let clock = omsi_sim::SimClock::default();
    let daylight = omsi_sim::Daylight::compute(&clock, None);
    weather_lighting(
        &daylight,
        w,
        precip_here(w, None),
        [0.0; 2],
        0.0,
        true,
        graphics,
    )
}

/// Enhanced: only a closed deck and the rain grey the light and take the shadows; the
/// clouds' shade map takes the sun from under a cumulus (spec 005, FR-009, FR-013, FR-018).
fn enhanced_light_follows_the_closed_cover_only() {
    use omsi_cfg::GraphicsMode::{Enhanced, VanillaPlus};
    let clear = lighting(&weather("-1"), Enhanced);
    let cumulus = lighting(&weather("Cumulus 3"), Enhanced);
    assert!(cumulus.cloud_density > 0.0);
    assert_eq!(cumulus.sun_intensity, clear.sun_intensity);
    assert_eq!(cumulus.sky_color, clear.sky_color);
    assert_eq!(cumulus.ambient, clear.ambient);
    // an Overcast type greys the light as before, but keeps the sun's strength and the shadows
    let overcast = lighting(&weather("Overcast 1"), Enhanced);
    assert!(overcast.sky_color != clear.sky_color);
    assert_eq!(overcast.sun_intensity, clear.sun_intensity);
    assert!(overcast.shadows, "shaded through the map");
    // below 350 m of visibility the fog takes the shadows
    let mut fog = weather("-1");
    fog.fog = (300.0, 1.0);
    assert!(!lighting(&fog, Enhanced).shadows);
    // rain does not dim the sun in Enhanced (the map is drawn closed) and does in Vanilla+
    let mut rain = weather("Cumulus 2");
    rain.precip = vec![1.0, 255.0, 0.0, 0.0, 0.0];
    let dry = weather("Cumulus 2");
    assert_eq!(
        lighting(&rain, Enhanced).sun_intensity,
        lighting(&dry, Enhanced).sun_intensity
    );
    assert!(lighting(&rain, Enhanced).rain > 0.5);
    assert!(lighting(&rain, VanillaPlus).sun_intensity < lighting(&dry, VanillaPlus).sun_intensity);
    // Vanilla+ keeps today's dimming under cloud
    assert!(
        lighting(&weather("Cumulus 3"), VanillaPlus).sun_intensity
            < lighting(&weather("-1"), VanillaPlus).sun_intensity
    );
}

/// One test, since the switches are the process's.
#[test]
fn the_cloud_cover_follows_the_setting_in_both_directions() {
    let cumulus = weather("Cumulus 2");
    set_clouds(true, true);
    let fresh_on = density(&cumulus);
    assert!(fresh_on > 0.0);
    set_clouds(false, true);
    let fresh_off = density(&cumulus);
    assert_eq!(fresh_off, 0.0);
    // on -> off -> on: the weather is untouched, the cover is the fresh one
    assert_eq!(density(&cumulus), fresh_off);
    set_clouds(true, true);
    assert_eq!(density(&cumulus), fresh_on);
    // a clear sky stays clear
    assert_eq!(density(&weather("-1")), 0.0);
    // the fair-weather clouds of an unchosen default weather do not depend on the setting
    for clouds in [true, false] {
        set_clouds(clouds, true);
        let mut w = weather("-1");
        with_fair_weather_clouds(&mut w, true);
        assert_eq!(w.clouds.0, "Cumulus 1", "clouds {clouds}");
        let mut chosen = weather("-1");
        with_fair_weather_clouds(&mut chosen, false);
        assert_eq!(chosen.clouds.0, "-1");
    }
    set_clouds(false, false);
    let mut w = weather("-1");
    with_fair_weather_clouds(&mut w, true);
    assert_eq!(w.clouds.0, "-1", "no fair-weather clouds in Vanilla");
    set_clouds(true, true);
    enhanced_light_follows_the_closed_cover_only();
    a_drawn_storm_shows_heaps_between_its_cells();
}

/// Where Enhanced draws a storm's cells, the sky between them is `Cumulus 2`'s heaps with the
/// sun; with the storm setting off, and in the other modes, the storm's sky is the closed
/// deck of `Overcast 1` (spec 006, FR-006, FR-011, FR-021).
fn a_drawn_storm_shows_heaps_between_its_cells() {
    use omsi_cfg::GraphicsMode::{Enhanced, VanillaPlus};
    let storm = weather("Cumulonimbus");
    let cumulus = lighting(&weather("Cumulus 2"), Enhanced);
    let overcast = lighting(&weather("Overcast 1"), Enhanced);
    set_storm_clouds(true);
    let drawn = lighting(&storm, Enhanced);
    assert_eq!(drawn.cloud_density, cumulus.cloud_density);
    assert_eq!(drawn.overcast, 0.0);
    assert_eq!(drawn.sky_color, cumulus.sky_color);
    let vanilla = lighting(&storm, VanillaPlus);
    assert_eq!(vanilla.cloud_density, 1.0, "Vanilla+ draws no cells");
    set_storm_clouds(false);
    let off = lighting(&storm, Enhanced);
    assert_eq!(off.cloud_density, overcast.cloud_density);
    assert_eq!(off.overcast, overcast.overcast);
    set_storm_clouds(true);
}
