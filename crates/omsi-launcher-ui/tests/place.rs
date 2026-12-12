//! The window that chooses a real place (the real world, OpenWeather): which source it opens
//! on, and the place each source gives.

use omsi_launcher_lib::realworld::{Hit, Place};
use omsi_launcher_ui::window::*;

fn sp() -> Place {
    Place::new("São Paulo", -23.55, -46.63).unwrap()
}

#[test]
fn it_opens_on_the_first_source_that_gives_a_place() {
    let mut v = PlaceView::default();
    v.open_with(
        "Where is this map?",
        "SP Norte",
        vec![
            PlaceSource::MapFiles(None),
            PlaceSource::DefaultPlace(Some(sp())),
            PlaceSource::Search,
            PlaceSource::Coordinates,
        ],
        Some(PlaceScope::Session),
    );
    assert!(v.open);
    assert_eq!(v.source, 1);
    assert_eq!(v.chosen(), Some(sp()));
    // a map with no place and no default: the search
    v.open_with(
        "Where is this map?",
        "",
        vec![
            PlaceSource::MapFiles(None),
            PlaceSource::DefaultPlace(None),
            PlaceSource::Search,
        ],
        None,
    );
    assert_eq!(v.source, 2);
    assert_eq!(v.chosen(), None);
}

#[test]
fn a_search_result_becomes_a_short_named_place() {
    let mut v = PlaceView::default();
    v.open_with("t", "", vec![PlaceSource::Search], None);
    v.hits = vec![Hit {
        name: "Santana, São Paulo, Região Imediata de São Paulo, São Paulo, Brasil".into(),
        kind: "suburb".into(),
        lat: -23.503,
        lon: -46.625,
    }];
    let p = v.chosen().unwrap();
    assert_eq!(p.name, "Santana, São Paulo, Região Imediata de São Paulo");
    assert_eq!((p.lat, p.lon), (-23.503, -46.625));
}

#[test]
fn typed_coordinates_are_a_place_only_when_they_can_be_one() {
    let mut v = PlaceView::default();
    v.open_with("t", "", vec![PlaceSource::Coordinates], None);
    v.coords = "-23.55, -46.63".into();
    assert_eq!(v.chosen().map(|p| p.name), Some("-23.55, -46.63".into()));
    for bad in ["", "-23.55", "95, 10", "0, 0", "a, b"] {
        v.coords = bad.into();
        assert_eq!(v.chosen(), None, "{bad}");
    }
}

#[test]
fn a_place_reads_as_its_name_and_coordinates() {
    assert_eq!(place_line(&sp()), "São Paulo · -23.55, -46.63");
    let p = Place::new("-23.55, -46.63", -23.55, -46.63).unwrap();
    assert_eq!(place_line(&p), "-23.55, -46.63");
    assert_eq!(short_name("  a , b,, c, d "), "a, b, c");
}
