//! The cloud type of a weather read into a type (spec 006, T003): every name a weather file
//! or a sky pack writes keeps the cover it had, and `Cumulonimbus` is read.

use omsi_content::weather::{CloudKind, Weather};

#[test]
fn the_cloud_types_are_read_whatever_their_case_and_spaces() {
    assert_eq!(CloudKind::parse("-1"), CloudKind::Clear);
    assert_eq!(CloudKind::parse(""), CloudKind::Clear);
    assert_eq!(CloudKind::parse("  -1  "), CloudKind::Clear);
    assert_eq!(CloudKind::parse("Cumulus 1"), CloudKind::Cumulus(1));
    assert_eq!(CloudKind::parse("cumulus 2"), CloudKind::Cumulus(2));
    assert_eq!(CloudKind::parse(" CUMULUS 3 "), CloudKind::Cumulus(3));
    assert_eq!(CloudKind::parse("Cumulus"), CloudKind::Cumulus(1));
    assert_eq!(CloudKind::parse("Overcast 1"), CloudKind::Overcast);
    assert_eq!(CloudKind::parse("overcast 2"), CloudKind::Overcast);
    assert_eq!(CloudKind::parse("Cumulonimbus"), CloudKind::Cumulonimbus);
    assert_eq!(CloudKind::parse(" cumulonimbus "), CloudKind::Cumulonimbus);
    assert_eq!(
        CloudKind::parse(" Stratus 4 "),
        CloudKind::Other("Stratus 4".into())
    );
}

#[test]
fn every_type_keeps_the_cover_it_had() {
    // (the numbers the sky took from the type's name before it was a type)
    for (name, cover) in [
        ("-1", 0.0),
        ("Cumulus 1", 0.35),
        ("Cumulus 2", 0.55),
        ("Cumulus 3", 0.75),
        ("Overcast 1", 1.0),
        ("Stratus 4", 0.5),
    ] {
        assert_eq!(CloudKind::parse(name).cover(), cover, "{name}");
    }
}

#[test]
fn a_storm_shows_the_overcast_sky_where_no_cells_are_drawn() {
    let cb = CloudKind::Cumulonimbus;
    assert_eq!(cb.cover(), 1.0);
    assert!(cb.is_overcast());
    assert_eq!(cb.texture_type("Cumulonimbus"), Some("Overcast 1"));
    assert!(CloudKind::Overcast.is_overcast());
    assert!(!CloudKind::Cumulus(3).is_overcast());
    assert_eq!(CloudKind::Clear.texture_type("-1"), None);
    assert_eq!(
        CloudKind::Cumulus(2).texture_type(" Cumulus 2 "),
        Some("Cumulus 2")
    );
}

#[test]
fn a_weather_file_with_a_storm_reads_it() {
    let cfg = omsi_cfg::CfgFile::from_str("x.owt", "[clouds]\r\nCumulonimbus\r\n900\r\n");
    let w = Weather::parse(&cfg);
    assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus);
    assert_eq!(w.clouds.1, 900.0);
    // (a file says nothing of how many cells)
    assert_eq!(w.storm_cover, None);
}
