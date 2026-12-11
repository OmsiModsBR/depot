//! Where a start's real world is: the map's own `timezone.txt`, a place saved for the map on
//! this PC, a place chosen for the start, the default place. One test in its own program: it
//! points HOME at a folder of its own (the places are kept in `~/.depot/real-world.json`).

use omsi_launcher_lib::realworld::*;

#[test]
fn a_start_follows_the_first_place_there_is() {
    let base = std::env::temp_dir().join(format!("depot-realworld-place-{}", std::process::id()));
    let home = base.join("home");
    let root = base.join("omsi");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(root.join("maps/Here")).unwrap();
    std::fs::create_dir_all(root.join("maps/Nowhere")).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);
    std::fs::write(
        root.join("maps/Here/timezone.txt"),
        "[location]\n-23.55\n-46.63\n",
    )
    .unwrap();
    let root_s = root.to_string_lossy().to_string();

    // the map's own place, named after its folder; none for a map that gives none
    let here = map_place(&root_s, "maps/Here/global.cfg").unwrap();
    assert_eq!(here.name, "Here");
    assert_eq!(here.rounded(), (-23.55, -46.63));
    assert_eq!(map_place(&root_s, "maps/Nowhere/global.cfg"), None);
    assert_eq!(start_place(&root_s, "maps/Nowhere/global.cfg", None), None);
    let (p, o) = start_place(&root_s, "maps/Here/global.cfg", None).unwrap();
    assert_eq!((p.name.as_str(), o), ("Here", Origin::MapFiles));

    // the default place, for a map without one
    let mut file = RealWorldFile::load();
    file.default_place = Place::new("Default", 51.51, -0.13);
    assert!(file.save());
    let (p, o) = start_place(&root_s, "maps/Nowhere/global.cfg", None).unwrap();
    assert_eq!((p.name.as_str(), o), ("Default", Origin::DefaultPlace));

    // a place saved for the map comes before the map's own; the one chosen for the start
    // before both - and nothing is written into the map's folder
    let mut file = RealWorldFile::load();
    file.map_places.insert(
        RealWorldFile::map_key("maps/Here/global.cfg"),
        Place::new("Saved", 48.14, 11.58).unwrap(),
    );
    assert!(file.save());
    let (p, o) = start_place(&root_s, "maps/Here/global.cfg", None).unwrap();
    assert_eq!((p.name.as_str(), o), ("Saved", Origin::SavedForMap));
    let chosen = Place::new("Chosen", 40.42, -3.70);
    let (p, o) = start_place(&root_s, "maps/Here/global.cfg", chosen).unwrap();
    assert_eq!((p.name.as_str(), o), ("Chosen", Origin::Session));
    let mut in_map: Vec<_> = std::fs::read_dir(root.join("maps/Here"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    in_map.sort();
    assert_eq!(in_map, ["timezone.txt"]);

    let _ = std::fs::remove_dir_all(&base);
}
