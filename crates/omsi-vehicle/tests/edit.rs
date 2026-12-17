//! The values of a vehicle file the developer mode changes (`omsi_vehicle::edit`): their
//! keys, their checks, and the file written again with only their lines changed.

use omsi_cfg::CfgFile;
use omsi_vehicle::edit::*;
use omsi_vehicle::Vehicle;
use std::path::Path;

const BUS: &str = "Made-up bus for the tests\r\n\
    \r\n\
    [friendlyname]\r\n\
    Maker\r\n\
    Bus\r\n\
    Paint\r\n\
    \r\n\
    [mass]\r\n\
    11.2\r\n\
    \r\n\
    [momentofintertia]\r\n\
    14\r\n\
    61\r\n\
    58\r\n\
    \r\n\
    'a comment the game skips\r\n\
    [cog]\r\n\
    0\r\n\
    5.4\r\n\
    0.92\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    1.25\r\n\
    achse_maxwidth\r\n\
    2.5\r\n\
    achse_minwidth\r\n\
    1.8\r\n\
    achse_raddurchmesser\r\n\
    1\r\n\
    achse_feder\r\n\
    300000\r\n\
    achse_maxforce\r\n\
    100000\r\n\
    achse_daempfer\r\n\
    30000\r\n\
    achse_antrieb\r\n\
    0\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    -4.5\r\n\
    achse_feder\r\n\
    400000\r\n\
    achse_antrieb\r\n\
    1\r\n";

fn loaded(text: &str) -> Vehicle {
    Vehicle::parse(&CfgFile::from_str("bus.bus", text))
}

#[test]
fn a_key_reads_back_from_its_name() {
    for key in [
        FileKey::Mass,
        FileKey::BoundingBox,
        FileKey::Axle(1, AxleValue::Spring),
    ] {
        assert_eq!(FileKey::parse(&key.name()), Some(key));
    }
    assert_eq!(FileKey::parse("newachse 0 achse_feder"), None);
    assert_eq!(FileKey::parse("model"), None);
}

#[test]
fn the_file_s_keys_are_those_it_gives() {
    let def = loaded(BUS);
    let keys = physics_keys(&def);
    assert!(keys.contains(&FileKey::Mass));
    assert!(keys.contains(&FileKey::Cog));
    assert!(!keys.contains(&FileKey::BoundingBox));
    assert_eq!(
        keys.iter()
            .filter(|k| matches!(k, FileKey::Axle(..)))
            .count(),
        14
    );
}

#[test]
fn values_the_physics_cannot_take_are_refused() {
    let mut def = loaded(BUS);
    assert!(FileKey::Mass.set(&mut def, &[0.0]).is_err());
    assert!(FileKey::Mass.set(&mut def, &[f32::NAN]).is_err());
    assert!(FileKey::Cog.set(&mut def, &[1.0]).is_err());
    assert!(FileKey::BoundingBox.set(&mut def, &[1.0; 6]).is_err());
    assert_eq!(def, loaded(BUS));
    FileKey::Axle(0, AxleValue::Damper)
        .set(&mut def, &[0.0])
        .unwrap();
    assert_eq!(def.axles[0].damper, 0.0);
}

#[test]
fn a_rewrite_changes_the_values_lines_only() {
    let def = loaded(BUS);
    let changes = vec![
        (FileKey::Mass, vec![11.45]),
        (FileKey::Cog, vec![0.0, 5.5, 0.9]),
        (FileKey::Axle(1, AxleValue::Spring), vec![420000.0]),
    ];
    let out = rewrite(Path::new("bus.bus"), BUS.as_bytes(), &def, &changes).unwrap();
    let text = String::from_utf8(out).unwrap();
    let want = BUS
        .replace("[mass]\r\n11.2", "[mass]\r\n11.45")
        .replace("0\r\n5.4\r\n0.92", "0\r\n5.5\r\n0.9")
        .replace("400000", "420000");
    assert_eq!(text, want);
}

#[test]
fn a_value_the_axle_does_not_name_has_no_line() {
    let def = loaded(BUS);
    let file = CfgFile::from_str("bus.bus", BUS);
    let keys = physics_keys(&def);
    let given = keys_in_file(&file, &keys);
    assert!(given.contains(&FileKey::Axle(1, AxleValue::Spring)));
    assert!(!given.contains(&FileKey::Axle(1, AxleValue::Damper)));
    // (the four body values the file leaves out, the five the second axle does)
    assert_eq!(given.len(), keys.len() - 4 - 5);
    let changes = vec![(FileKey::Axle(1, AxleValue::Damper), vec![1.0])];
    assert_eq!(
        rewrite(Path::new("bus.bus"), BUS.as_bytes(), &def, &changes),
        Err(RewriteError::NoLine("newachse 2 achse_daempfer".into()))
    );
}

#[test]
fn a_file_changed_since_it_was_loaded_is_not_written() {
    let def = loaded(BUS);
    let other = BUS.replace("11.2", "12");
    let changes = vec![(FileKey::Mass, vec![13.0])];
    assert_eq!(
        rewrite(Path::new("bus.bus"), other.as_bytes(), &def, &changes),
        Err(RewriteError::ChangedOnDisk)
    );
}

#[test]
fn the_last_block_of_a_keyword_given_twice_is_written() {
    let text = format!("{BUS}\r\n[mass]\r\n9\r\n");
    let def = loaded(&text);
    assert_eq!(def.mass, 9.0);
    let out = rewrite(
        Path::new("bus.bus"),
        text.as_bytes(),
        &def,
        &[(FileKey::Mass, vec![10.0])],
    )
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("[mass]\r\n11.2\r\n"));
    assert!(out.ends_with("[mass]\r\n10\r\n"));
}

#[test]
fn an_old_axle_block_is_written_by_place() {
    let text = "[newachse]\n1.2\n2.4\n1.6\n0.9\n200000\n80000\n20000\n1\n";
    let def = loaded(text);
    let out = rewrite(
        Path::new("bus.bus"),
        text.as_bytes(),
        &def,
        &[(FileKey::Axle(0, AxleValue::WheelDiameter), vec![0.95])],
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        text.replace("0.9\n", "0.95\n")
    );
}

#[test]
fn a_code_page_and_a_last_line_without_a_break_stay() {
    // (Windows-1252: an "ü" as one byte, and no break after the last line)
    let mut bytes = b"[friendlyname]\r\nM\xfcller\r\nBus\r\nX\r\n[mass]\r\n8".to_vec();
    let def = Vehicle::parse(&CfgFile::from_bytes("bus.bus", &bytes));
    let out = rewrite(
        Path::new("bus.bus"),
        &bytes,
        &def,
        &[(FileKey::Mass, vec![8.5])],
    )
    .unwrap();
    bytes.truncate(bytes.len() - 1);
    bytes.extend_from_slice(b"8.5");
    assert_eq!(out, bytes);
}

#[test]
fn a_value_is_written_short() {
    assert_eq!(value_text(7.3), "7.3");
    assert_eq!(value_text(300000.0), "300000");
    assert_eq!(value_text(-0.0), "0");
}

/// A number far too small or far too large for a vehicle is refused for every key, every
/// part of it, before the running vehicle or the file could get it; the message says the
/// range.
#[test]
fn numbers_no_vehicle_has_are_refused_for_every_key() {
    let mut def = loaded(BUS);
    def.bounding_box = Some([2.5, 12.0, 3.0, 0.0, 0.0, 1.5]);
    for key in physics_keys(&def) {
        let fine = key.get(&def).unwrap();
        for part in 0..key.count() {
            for wrong in [1.0e-30, 1.0e30, -1.0e30] {
                let (least, most) = key.bounds(part);
                if (least..=most).contains(&wrong) {
                    // (a key that may be 0 takes a number that near it)
                    assert_eq!(wrong, 1.0e-30, "{key:?}");
                    continue;
                }
                let mut values = fine.clone();
                values[part] = wrong;
                let mut changed = def.clone();
                let err = key.set(&mut changed, &values).unwrap_err();
                assert!(err.contains("out of range ("), "{key:?} {wrong}: {err}");
                assert_eq!(changed, def, "{key:?} {wrong}");
            }
        }
    }
    assert_eq!(
        FileKey::Mass.check(&[1.0e-30]),
        Err("mass: out of range (0.01 to 1000)".into())
    );
}

/// Two mirrors of the three kinds, numbered together, and a driver's camera between them.
const CAMERAS: &str = "[add_camera_reflexion]\r\n-1.2\r\n5.5\r\n2\r\n0\r\n30\r\n201\r\n-2\r\n\r\n\
    [add_camera_driver]\r\n-0.6\r\n5\r\n1.9\r\n0\r\n60\r\n0\r\n-10\r\n\r\n\
    [add_camera_reflexion_2]\r\n1.2\r\n5.5\r\n2\r\n0\r\n30\r\n159\r\n-2\r\n0.2\r\n";

#[test]
fn a_camera_s_values_are_keys_of_their_own() {
    let def = loaded(CAMERAS);
    let mirrors = camera_keys(&def, CameraList::Mirror);
    // (seven a camera, and the one more of the second)
    assert_eq!(mirrors.len(), 7 + 8);
    assert_eq!(camera_keys(&def, CameraList::Driver).len(), 7);
    assert!(camera_keys(&def, CameraList::Pax).is_empty());
    let fov = FileKey::Camera(CameraList::Mirror, 1, CameraValue::Fov);
    assert_eq!(fov.get(&def), Some(vec![30.0]));
    assert_eq!(fov.name(), "camera_reflexion 2 fov");
    assert_eq!(FileKey::parse("CAMERA_REFLEXION 2 FOV"), Some(fov));
    assert!(!fov.is_physics());
    let extra = FileKey::Camera(CameraList::Mirror, 0, CameraValue::Extra);
    assert_eq!(extra.get(&def), None);
    let mut changed = def.clone();
    assert!(extra.set(&mut changed, &[1.0]).is_err());
    assert!(fov.set(&mut changed, &[180.0]).is_err());
    assert!(fov.set(&mut changed, &[0.0]).is_err());
    assert!(fov.set(&mut changed, &[1.0]).is_err());
    assert_eq!(changed, def);
    fov.set(&mut changed, &[35.0]).unwrap();
    assert_eq!(changed.cameras_reflexion[1].fov, 35.0);
}

#[test]
fn a_camera_s_value_is_written_on_its_own_line() {
    let def = loaded(CAMERAS);
    let changes = vec![
        (
            FileKey::Camera(CameraList::Mirror, 1, CameraValue::Yaw),
            vec![157.5],
        ),
        (
            FileKey::Camera(CameraList::Mirror, 1, CameraValue::Extra),
            vec![0.25],
        ),
        (
            FileKey::Camera(CameraList::Driver, 0, CameraValue::Pitch),
            vec![-12.0],
        ),
    ];
    let out = rewrite(Path::new("bus.bus"), CAMERAS.as_bytes(), &def, &changes).unwrap();
    let want = CAMERAS
        .replace("159\r\n-2\r\n0.2", "157.5\r\n-2\r\n0.25")
        .replace("0\r\n-10\r\n", "0\r\n-12\r\n");
    assert_eq!(String::from_utf8(out).unwrap(), want);
}

/// A bus with what only Project Depot Physics reads: the body's design travel, a steered
/// rear axle on a mixed suspension, and the roll values of the front one.
const DEPOT_BUS: &str = "Made-up bus for the tests\r\n\
    \r\n\
    [mass]\r\n\
    11.2\r\n\
    \r\n\
    [depot_physics]\r\n\
    \r\n\
    [depot_design_travel]\r\n\
    0.08\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    1.25\r\n\
    achse_feder\r\n\
    300000\r\n\
    achse_spring_track\r\n\
    1.1\r\n\
    achse_roll_centre\r\n\
    0.35\r\n\
    achse_antiroll\r\n\
    120\r\n\
    achse_rebound_share\r\n\
    0.7\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    -4.5\r\n\
    achse_steer_angle\r\n\
    15\r\n\
    achse_steer_centring\r\n\
    20\r\n\
    achse_suspension\r\n\
    mixed\r\n\
    achse_steel_share\r\n\
    0.25\r\n";

#[test]
fn what_only_depot_physics_reads_is_listed_where_the_file_gives_it() {
    let def = loaded(DEPOT_BUS);
    let keys = physics_keys(&def);
    let depot: Vec<FileKey> = keys.iter().copied().filter(|k| k.is_depot()).collect();
    assert_eq!(
        depot,
        vec![
            FileKey::DesignTravel,
            FileKey::Axle(0, AxleValue::SpringTrack),
            FileKey::Axle(0, AxleValue::RollCentre),
            FileKey::Axle(0, AxleValue::AntiRoll),
            FileKey::Axle(0, AxleValue::ReboundShare),
            FileKey::Axle(1, AxleValue::SteerAngle),
            FileKey::Axle(1, AxleValue::SteerCentring),
            FileKey::Axle(1, AxleValue::SteelShare),
        ]
    );
    assert_eq!(FileKey::DesignTravel.get(&def), Some(vec![0.08]));
    assert_eq!(
        FileKey::Axle(1, AxleValue::SteerAngle).get(&def),
        Some(vec![15.0])
    );
    assert_eq!(
        FileKey::Axle(1, AxleValue::SteelShare).get(&def),
        Some(vec![0.25])
    );
    assert_eq!(
        FileKey::Axle(0, AxleValue::AntiRoll).get(&def),
        Some(vec![120.0])
    );
    // (every one has its line in the file)
    let file = CfgFile::from_str("bus.bus", DEPOT_BUS);
    let given = keys_in_file(&file, &keys);
    assert!(depot.iter().all(|k| given.contains(k)));
    // (a bus without them lists none, and none of OMSI's keys is one of them)
    assert!(physics_keys(&loaded(BUS)).iter().all(|k| !k.is_depot()));
    for key in depot {
        assert_eq!(FileKey::parse(&key.name()), Some(key));
    }
    assert_eq!(
        FileKey::parse("depot_design_travel"),
        Some(FileKey::DesignTravel)
    );
}

#[test]
fn a_depot_value_is_written_on_its_own_line() {
    let def = loaded(DEPOT_BUS);
    let changes = vec![
        (FileKey::DesignTravel, vec![0.1]),
        (FileKey::Axle(0, AxleValue::AntiRoll), vec![150.0]),
        (FileKey::Axle(0, AxleValue::ReboundShare), vec![0.6]),
        (FileKey::Axle(1, AxleValue::SteerAngle), vec![12.5]),
        (FileKey::Axle(1, AxleValue::SteelShare), vec![0.3]),
    ];
    let out = rewrite(Path::new("bus.bus"), DEPOT_BUS.as_bytes(), &def, &changes).unwrap();
    let want = DEPOT_BUS
        .replace("0.08", "0.1")
        .replace("120", "150")
        .replace("0.7", "0.6")
        .replace("achse_steer_angle\r\n15", "achse_steer_angle\r\n12.5")
        .replace("0.25", "0.3");
    assert_eq!(String::from_utf8(out).unwrap(), want);
    let read = loaded(&want);
    assert_eq!(read.design_travel, Some(0.1));
    assert_eq!(read.axles[1].steer.map(|s| s.lock_deg), Some(12.5));
    assert_eq!(read.axles[1].steel_share, Some(0.3));
    assert_eq!(read.axles[0].roll.antiroll, Some(150.0));
}

#[test]
fn a_depot_value_the_file_does_not_give_is_not_set() {
    let mut def = loaded(DEPOT_BUS);
    // (the front axle does not steer by the file, the rear one has no roll values)
    assert_eq!(FileKey::Axle(0, AxleValue::SteerAngle).get(&def), None);
    assert_eq!(FileKey::Axle(1, AxleValue::AntiRoll).get(&def), None);
    assert_eq!(
        rewrite(
            Path::new("bus.bus"),
            DEPOT_BUS.as_bytes(),
            &def,
            &[(FileKey::Axle(1, AxleValue::AntiRoll), vec![100.0])]
        ),
        Err(RewriteError::NoLine("newachse 2 achse_antiroll".into()))
    );
    // (numbers the file's own rules refuse)
    assert!(FileKey::Axle(1, AxleValue::SteerAngle)
        .set(&mut def, &[90.0])
        .is_err());
    assert!(FileKey::Axle(1, AxleValue::SteelShare)
        .set(&mut def, &[1.5])
        .is_err());
    assert!(FileKey::DesignTravel.set(&mut def, &[-0.01]).is_err());
    assert_eq!(def, loaded(DEPOT_BUS));
}

#[test]
fn the_first_of_a_depot_value_given_twice_is_written() {
    let twice = DEPOT_BUS
        .replace(
            "achse_antiroll\r\n120\r\n",
            "achse_antiroll\r\n120\r\nachse_antiroll\r\n999\r\n",
        )
        .replace(
            "[depot_design_travel]\r\n0.08\r\n",
            "[depot_design_travel]\r\n0.08\r\n\r\n[depot_design_travel]\r\n0.05\r\n",
        );
    let def = loaded(&twice);
    assert_eq!(def.axles[0].roll.antiroll, Some(120.0));
    assert_eq!(def.design_travel, Some(0.08));
    let changes = vec![
        (FileKey::Axle(0, AxleValue::AntiRoll), vec![150.0]),
        (FileKey::DesignTravel, vec![0.1]),
    ];
    let out = rewrite(Path::new("bus.bus"), twice.as_bytes(), &def, &changes).unwrap();
    let want = twice
        .replace("achse_antiroll\r\n120", "achse_antiroll\r\n150")
        .replace("0.08", "0.1");
    assert_eq!(String::from_utf8(out).unwrap(), want);
}
