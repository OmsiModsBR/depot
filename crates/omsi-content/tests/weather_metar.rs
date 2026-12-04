//! A storm in a METAR report (spec 006, FR-002, SC-004): a cloud group marked `CB` or `TCU`,
//! or a thunderstorm in the present weather, gives the `Cumulonimbus` type with its base and
//! the cover of its group.

use omsi_content::weather::{from_metar, CloudKind};

fn metar(groups: &str) -> omsi_content::weather::Weather {
    from_metar(
        "SBSP",
        &format!("SBSP 011800Z 18010KT 9999 {groups} 30/22 Q1010"),
    )
}

#[test]
fn a_storm_cloud_group_gives_the_storm_with_its_base_and_cover() {
    for (group, rank) in [
        ("FEW030CB", 1),
        ("SCT030CB", 2),
        ("BKN030CB", 3),
        ("OVC030TCU", 4),
    ] {
        let w = metar(group);
        assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus, "{group}");
        assert!((w.clouds.1 - 914.4).abs() < 0.5, "{group}: {}", w.clouds.1);
        assert_eq!(w.storm_cover, Some(rank), "{group}");
    }
}

#[test]
fn a_thunderstorm_gives_the_storm_under_the_densest_layer() {
    for weather in ["TSRA", "VCTS", "+TSRA", "TSSN", "+TSSN", "-TSRAGR"] {
        let w = metar(&format!("{weather} FEW060 BKN030"));
        assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus, "{weather}");
        assert!(
            (w.clouds.1 - 914.4).abs() < 0.5,
            "{weather}: {}",
            w.clouds.1
        );
        assert_eq!(w.storm_cover, Some(3), "{weather}");
    }
    // the precipitation keeps its strength rules
    assert_eq!(metar("+TSRA BKN030").precip[..2], [1.0, 230.0]);
    assert_eq!(metar("TSSN BKN030").precip[..2], [2.0, 150.0]);
    // (nothing falls from a storm in the vicinity)
    assert_eq!(metar("VCTS BKN030").precip[0], 0.0);
    // a thunderstorm with no cloud group: a scattered storm at 1000 m
    let w = metar("TSRA");
    assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus);
    assert_eq!((w.clouds.1, w.storm_cover), (1000.0, Some(2)));
}

#[test]
fn the_storm_cloud_gives_its_own_base_under_a_denser_layer() {
    let w = metar("FEW025CB BKN080");
    assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus);
    assert!((w.clouds.1 - 762.0).abs() < 0.5, "{}", w.clouds.1);
    assert_eq!(w.storm_cover, Some(1));
}

#[test]
fn without_a_storm_nothing_changes() {
    let w = metar("BKN030 OVC080");
    assert_eq!(w.cloud_kind(), CloudKind::Overcast);
    assert_eq!(w.storm_cover, None);
    // (a station whose name starts like a thunderstorm is no thunderstorm)
    let w = from_metar("TSXX", "TSXX 011800Z 18010KT 9999 SCT030 30/22 Q1010");
    assert_eq!(w.cloud_kind(), CloudKind::Cumulus(2));
}

#[test]
fn a_malformed_group_is_skipped() {
    // (constitution IV: bad input is skipped, never a panic)
    for group in [
        "BKNX30CB",
        "SCT03",
        "OVC030XX",
        "FEWé30CB",
        "TSXY",
        "VV",
        "SCT",
    ] {
        let w = metar(&format!("{group} FEW040"));
        assert_eq!(w.cloud_kind(), CloudKind::Cumulus(1), "{group}");
        assert_eq!(w.storm_cover, None, "{group}");
    }
    // a height the station could not measure is still a group
    let w = metar("//////CB BKN///CB");
    assert_eq!(w.cloud_kind(), CloudKind::Cumulonimbus);
    assert_eq!((w.clouds.1, w.storm_cover), (600.0, Some(3)));
}
