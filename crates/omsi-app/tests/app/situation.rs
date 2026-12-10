use clap::Parser;
use openomsi_game::testing;
use openomsi_game::testing::core::cli::Args;
use openomsi_game::testing::situation::*;
use std::path::PathBuf;

/// A vehicle that fell through the map is neither saved nor spawned at its fallen height.
#[test]
fn a_fallen_height_is_not_a_spawn_height() {
    assert!(plausible_height(0.0) && plausible_height(-400.0) && plausible_height(2500.0));
    for z in [
        -119_841.0,
        -2_470_000.0,
        f64::NAN,
        f64::NEG_INFINITY,
        f64::INFINITY,
    ] {
        assert!(!plausible_height(z), "{z}");
    }
    assert_eq!(spawn_arg(1.0, 2.0, 90.0, 12.5), "1,2,90,12.5");
    assert_eq!(spawn_arg(1.0, 2.0, 90.0, -2_470_000.0), "1,2,90");
    assert_eq!(spawn_arg(1.0, 2.0, 90.0, f64::NAN), "1,2,90");
    assert_eq!(spawn_without_height("1,2,90"), Some((1.0, 2.0)));
    assert_eq!(spawn_without_height("1,2,90,12.5"), None);
}

#[test]
fn saved_odometer_prefers_the_header_and_recovers_legacy_variables() {
    use omsi_content::situation::SituationVehicle;
    let mut v = SituationVehicle {
        odometer_km: 75556.639,
        vars: vec![
            ("KMCOUNTER_KM".into(), 12345.0),
            ("kmcounter_m".into(), 678.0),
        ],
        ..Default::default()
    };
    assert_eq!(saved_odometer_km(&v, false), Some(75556.639));
    for placeholder in [1.0, 2.0, 8.0, 9.0, 10.0] {
        v.odometer_km = placeholder;
        assert_eq!(saved_odometer_km(&v, true), Some(12345.678));
    }
    v.odometer_km = 1.0;
    assert_eq!(saved_odometer_km(&v, false), Some(12345.678));
    v.vars.clear();
    assert_eq!(saved_odometer_km(&v, true), None);
    for actual in [8.0, 8.5, 9.9] {
        v.odometer_km = actual;
        assert_eq!(saved_odometer_km(&v, false), Some(actual));
    }
    v.odometer_km = f64::NAN;
    v.vars = vec![("kmcounter_km".into(), f64::INFINITY)];
    assert_eq!(saved_odometer_km(&v, false), None);
}

#[test]
fn legacy_odometer_ids_fall_back_for_player_and_placed_buses() {
    use omsi_content::situation::{Situation, SituationVehicle};
    let mut sit = Situation {
        description: "Saved by the openOMSI at 08:45".into(),
        vehicles: (1..=10)
            .map(|id| SituationVehicle {
                odometer_km: id as f64,
                is_my_vehicle: id == 1,
                vars: vec![
                    ("kmcounter_km".into(), 12000.0 + id as f64),
                    ("kmcounter_m".into(), 125.0),
                ],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut args = Args::parse_from(["depot"]);
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.situation_odometer_km, Some(12001.125));
    assert_eq!(args.situation_others[0].odometer_km, Some(12002.125));
    assert_eq!(args.situation_others[8].odometer_km, Some(12010.125));
    sit.vehicles[0].vars.clear();
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.situation_odometer_km, None);
}

#[test]
fn situation_others_preserve_their_colorscheme() {
    let sit = omsi_content::situation::Situation {
        map: "maps/Berlin/global.cfg".into(),
        vehicles: vec![
            omsi_content::situation::SituationVehicle {
                file: "Vehicles/MAN_SD200/MAN_SD77.bus".into(),
                is_my_vehicle: true,
                odometer_km: 10001.125,
                vars: vec![("Colorscheme".into(), 1.0)],
                ..Default::default()
            },
            omsi_content::situation::SituationVehicle {
                file: "Vehicles/MAN_NL_NG/MAN_EN92.bus".into(),
                is_my_vehicle: false,
                odometer_km: 20002.375,
                vars: vec![("Colorscheme".into(), 4.0)],
                string_vars: vec![("destination".into(), "  Manual destination  ".into())],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut args = testing::core::cli::Args::parse_from(["depot"]);
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.paint.as_deref(), Some("1"));
    assert_eq!(args.situation_odometer_km, Some(10001.125));
    assert_eq!(args.situation_others.len(), 1);
    assert_eq!(args.situation_others[0].paint.as_deref(), Some("4"));
    assert_eq!(args.situation_others[0].odometer_km, Some(20002.375));
    assert_eq!(
        args.situation_others[0].strvars,
        vec![("destination".into(), "  Manual destination  ".into())]
    );
}

/// The rear sections saved after a vehicle (`[coupledWith]` -1: the vehicle before them)
/// come back as their bends against it, for the driven bus and for a placed one; a placed
/// vehicle after them is not one of its parts.
#[test]
fn an_articulated_bus_keeps_its_bend() {
    use omsi_content::situation::{Situation, SituationVehicle};
    let turned = |deg: f64| {
        let h = deg.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos(), 0.0, 0.0, 0.0, 0.0, 0.0]
    };
    let part = |deg: f64| SituationVehicle {
        file: "Vehicles/MAN_NL_NG/MAN_GN92_trail.bus".into(),
        orientation: turned(deg),
        coupled_with: Some(-1),
        ..Default::default()
    };
    let sit = Situation {
        map: "maps/Berlin/global.cfg".into(),
        vehicles: vec![
            SituationVehicle {
                file: "Vehicles/MAN_NL_NG/MAN_GN92_main.bus".into(),
                orientation: turned(350.0),
                is_my_vehicle: true,
                ..Default::default()
            },
            part(10.0),
            SituationVehicle {
                file: "Vehicles/MAN_NL_NG/MAN_GN92_main.bus".into(),
                orientation: turned(90.0),
                ..Default::default()
            },
            part(70.0),
            SituationVehicle {
                file: "Vehicles/MAN_SD200/MAN_SD77.bus".into(),
                orientation: turned(0.0),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut args = testing::core::cli::Args::parse_from(["depot"]);
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.situation_trailers.len(), 1);
    assert!(
        (args.situation_trailers[0] - 20.0).abs() < 1e-6,
        "{:?}",
        args.situation_trailers
    );
    assert_eq!(args.situation_others.len(), 2);
    assert_eq!(args.situation_others[0].trailers.len(), 1);
    assert!((args.situation_others[0].trailers[0] + 20.0).abs() < 1e-6);
    assert!(args.situation_others[1].trailers.is_empty());
    assert!(coupled_bends(&sit.vehicles, 4).is_empty());
    assert!(coupled_bends(&sit.vehicles, 9).is_empty());
}

/// #653: a saved duty goes on at the trip of the tour it was saved on, with the rest of
/// the tour after it.
#[test]
fn a_saved_duty_goes_on_at_its_trip() {
    let sit = omsi_content::situation::Situation {
        map: "maps/Berlin/global.cfg".into(),
        vehicles: vec![omsi_content::situation::SituationVehicle {
            file: "Vehicles/MAN_SD200/MAN_SD77.bus".into(),
            is_my_vehicle: true,
            timetable: ["137", "4", "3", "2", "0", "0"].map(String::from).to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut args = testing::core::cli::Args::parse_from(["depot"]);
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(
        (
            args.line.as_deref(),
            args.tour.as_deref(),
            args.trip.as_deref()
        ),
        (Some("137"), Some("4"), Some("4"))
    );
    assert!(args.whole_tour);
    assert_eq!(args.situation_next_stop, Some(2));
}

#[test]
fn legacy_and_invalid_saved_stop_fields_keep_legacy_selection() {
    let mut args = testing::core::cli::Args::parse_from(["depot"]);
    for fields in [
        vec!["109", "65104", "16"],
        vec!["109", "65104", "16", "-1"],
        vec!["109", "65104", "16", "invalid"],
        vec![],
    ] {
        args.situation_next_stop = Some(9);
        let sit = omsi_content::situation::Situation {
            vehicles: vec![omsi_content::situation::SituationVehicle {
                is_my_vehicle: true,
                timetable: fields.into_iter().map(String::from).collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        apply_situation_parsed(&sit, &mut args);
        assert_eq!(args.situation_next_stop, None);
    }
}

#[test]
fn a_string_only_snapshot_is_a_resume() {
    let mut args = testing::core::cli::Args::parse_from(["depot"]);
    assert!(!args.is_resuming());
    args.situation_strvars
        .push(("destination".into(), "Manual".into()));
    assert!(args.is_resuming());
}

#[test]
fn an_odometer_only_snapshot_is_a_resume() {
    let mut args = Args::parse_from(["depot"]);
    args.situation_odometer_km = Some(75556.639);
    assert!(args.is_resuming());
}

/// A vehicle with `[scripttexture]`s of these sizes and no scripts.
fn with_script_textures(sizes: &[(i32, i32)]) -> omsi_sim::VehicleInstance {
    let mut model = omsi_model::Model::default();
    model.script_textures = sizes.to_vec();
    let ty = std::sync::Arc::new(omsi_sim::VehicleType {
        def: Default::default(),
        model,
        model_dir: PathBuf::new(),
        program: omsi_script::Program::default().into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    omsi_sim::VehicleInstance::new(ty, omsi_sim::VehicleHost::new(Default::default()))
}

/// #34: what the scripts drew (an IBIS, a destination sign) comes back with the
/// situation, in OMSI's files next to it, for each vehicle saved; a missing or damaged
/// file leaves its texture empty.
#[test]
fn script_textures_come_back_with_the_situation() {
    let dir = std::env::temp_dir().join(format!("depot_sit_scripttex_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let osn = dir.join("Slot 1.osn");
    let mut player = with_script_textures(&[(4, 2), (8, 8)]);
    let mut placed = with_script_textures(&[(2, 2)]);
    player.host.script_textures[0].color = [200, 100, 50, 255];
    player.host.script_textures[0].rect(1, 0, 2, 1);
    placed.host.script_textures[0].color = [1, 2, 3, 4];
    placed.host.script_textures[0].rect(0, 0, 1, 1);
    let drawn = player.host.script_textures[0].rgba.clone();
    // a file of an earlier save under the same name, for a texture this save has not
    std::fs::write(dir.join("Slot 1.osn_0_7.dds"), b"old").unwrap();
    assert_eq!(save_script_textures(&osn, &[&player, &placed]), 3);
    assert!(dir.join("Slot 1.osn_0_0.dds").is_file());
    assert!(dir.join("Slot 1.osn_1_0.dds").is_file());
    assert!(!dir.join("Slot 1.osn_0_7.dds").exists());

    // the situation as read back: each vehicle finds its own files
    let mut args = Args::parse_from(["depot"]);
    let sit = omsi_content::situation::Situation {
        path: osn.clone(),
        vehicles: vec![
            omsi_content::situation::SituationVehicle {
                is_my_vehicle: true,
                ..Default::default()
            },
            omsi_content::situation::SituationVehicle::default(),
        ],
        ..Default::default()
    };
    apply_situation_parsed(&sit, &mut args);
    let mine = args.situation_script_textures.clone().unwrap();
    let other = args.situation_others[0].script_textures.clone().unwrap();

    let mut back = with_script_textures(&[(4, 2), (8, 8)]);
    assert_eq!(restore_script_textures(&mut back, &mine), 2);
    assert_eq!(back.host.script_textures[0].rgba, drawn);
    assert!(
        back.host.script_textures[0].take_upload().is_some(),
        "goes up to the GPU"
    );
    let mut back_placed = with_script_textures(&[(2, 2)]);
    assert_eq!(restore_script_textures(&mut back_placed, &other), 1);
    assert_eq!(back_placed.host.script_textures[0].get(1, 1), [1, 2, 3, 4]);

    // a damaged file: an empty texture and a line in the log, no panic
    std::fs::write(dir.join("Slot 1.osn_0_0.dds"), b"DDS broken").unwrap();
    std::fs::remove_file(dir.join("Slot 1.osn_0_1.dds")).unwrap();
    let mut damaged = with_script_textures(&[(4, 2), (8, 8)]);
    damaged.host.script_textures[0].color = [9, 9, 9, 9];
    damaged.host.script_textures[0].rect(0, 0, 3, 1);
    assert_eq!(restore_script_textures(&mut damaged, &mine), 0);
    assert!(damaged.host.script_textures[0].rgba.iter().all(|b| *b == 0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A buffer the script keeps locked saves the image it last released, not its
/// half-drawn next one.
#[test]
fn a_locked_texture_saves_what_it_shows() {
    let mut st = omsi_sim::scripttex::ScriptTexture::new(2, 1);
    st.put(0, 0, [1, 1, 1, 1]);
    st.unlock();
    st.locked = true;
    st.put(1, 0, [2, 2, 2, 2]);
    assert_eq!(st.shown(), &[1, 1, 1, 1, 0, 0, 0, 0]);
}

fn rider(seat: usize, dest: Option<&str>) -> SavedRider {
    SavedRider {
        seat: Some(seat),
        dest: dest.map(String::from),
        alt: None,
        alt_seen: false,
        alt_m: 0.0,
        left_km: 3.5,
        request_random: 0.25,
    }
}

/// #613: the passengers of a saved bus come back in the places they held, going where they
/// were going, in a file next to the situation; names with odd characters survive it.
#[test]
fn riders_round_trip_through_their_file() {
    let dir = std::env::temp_dir().join(format!("depot_sit_riders_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let osn = dir.join("Slot 1.osn");
    let mut a = rider(0, Some("Praça\t100% \"Central\""));
    a.alt = Some("Alt\nStop".into());
    a.alt_seen = true;
    a.alt_m = 800.0;
    let mut leaving = rider(0, Some("Terminal"));
    leaving.seat = None;
    let riders = vec![a, rider(7, None), rider(31, Some("Terminal")), leaving];
    assert_eq!(save_riders(&osn, &riders), 4);
    assert_eq!(
        riders_file(&osn).unwrap().file_name().unwrap(),
        "Slot 1.osn.riders"
    );
    assert_eq!(load_riders(&osn), riders);

    // the situation as read back hands them to the game
    let mut args = Args::parse_from(["depot"]);
    let sit = omsi_content::situation::Situation {
        path: osn.clone(),
        vehicles: vec![omsi_content::situation::SituationVehicle {
            is_my_vehicle: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.situation_riders, riders);

    // another game saving over the situation (OMSI 2, openOMSI) leaves the file behind: the
    // passengers of the earlier save are not seated into whatever the situation is now
    std::fs::write(&osn, b"saved elsewhere").unwrap();
    assert!(load_riders(&osn).is_empty());
    std::fs::write(&osn, b"saved here").unwrap();
    save_riders(&osn, &riders);
    assert_eq!(load_riders(&osn), riders);
    std::fs::write(&osn, b"saved by another game").unwrap();
    apply_situation_parsed(&sit, &mut args);
    assert!(args.situation_riders.is_empty());
    std::fs::write(&osn, b"saved here").unwrap();
    apply_situation_parsed(&sit, &mut args);
    assert_eq!(args.situation_riders, riders);

    // an empty bus saved under the same name leaves nobody behind in the older file
    assert_eq!(save_riders(&osn, &[]), 0);
    assert!(!riders_file(&osn).unwrap().exists());
    apply_situation_parsed(&sit, &mut args);
    assert!(args.situation_riders.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// #613: situations without the file (every older one, every one the reference game wrote)
/// load an empty bus as before; a damaged or foreign file never stops the load.
#[test]
fn missing_or_damaged_rider_files_load_an_empty_bus() {
    let dir = std::env::temp_dir().join(format!("depot_sit_riders_bad_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let osn = dir.join("Old.osn");
    assert!(load_riders(&osn).is_empty());
    let file = riders_file(&osn).unwrap();
    for bad in [
        &b"\xff\xfe not text"[..],
        b"depot-riders 99\nseat=1\n",
        b"",
        b"depot-riders 1\nseat=x\tleft_km=NaN\nnothing here\n",
    ] {
        std::fs::write(&file, bad).unwrap();
        assert!(load_riders(&osn).is_empty(), "{bad:?}");
    }
    // one good line among bad ones: what can be kept is kept, and a nonsense distance is 0
    let header = {
        save_riders(&osn, &[rider(0, None)]);
        std::fs::read_to_string(&file)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_string()
    };
    std::fs::write(
        &file,
        format!("{header}\nseat=2\tleft_km=-5\trandom=NaN\tmystery=1\talt_m=1e30\nseat=\n"),
    )
    .unwrap();
    let got = load_riders(&osn);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].seat, got[0].left_km), (Some(2), 0.0));
    assert!((0.0..=1.0).contains(&got[0].request_random));
    // the situation file itself is untouched by any of this
    std::fs::remove_dir_all(&dir).unwrap();
}

/// #613: a passenger seated again rides what was left of the ride, counted from the clock
/// of the bus they are in now, and holds the same place.
#[test]
fn a_rider_keeps_the_ride_that_is_left() {
    use testing::humans::pax::{Pax, Task};
    let mut x = Pax::new(1.1, 0.4);
    x.inside = Some(testing::humans::BusId::Player);
    x.seat = Some(12);
    x.task = Task::SittingInBus;
    x.km_start = 100.0;
    x.ride_km = 6.0;
    x.dest = Some("Central".into());
    // 2 km into the ride at the odometer reading 102
    let r = SavedRider::from_pax(&x, 102.0).unwrap();
    assert_eq!((r.seat, r.dest.as_deref()), (Some(12), Some("Central")));
    assert!((r.left_km - 4.0).abs() < 1e-4);
    // the same ride at 0 km on the new clock
    let back = r.to_pax(1.1, 0.0);
    assert_eq!((back.seat, back.task), (Some(12), Task::SittingInBus));
    assert!((back.km_start + back.ride_km as f64 - 4.0).abs() < 1e-4);
    assert_eq!(back.dest.as_deref(), Some("Central"));
    // a ride that was over saves as over, never negative
    assert_eq!(SavedRider::from_pax(&x, 200.0).unwrap().left_km, 0.0);
    // nobody outside a bus, or without a place, is a rider
    x.inside = None;
    assert!(SavedRider::from_pax(&x, 0.0).is_none());
    x.inside = Some(testing::humans::BusId::Player);
    x.seat = None;
    assert!(SavedRider::from_pax(&x, 0.0).is_none());
    // but one on the way to the door gave their place up and is still aboard
    x.task = Task::InBusToExit;
    assert_eq!(SavedRider::from_pax(&x, 0.0).unwrap().seat, None);
}

/// A situation loaded from the game (the pause menu's "Load the quicksave", the restart
/// after a lost graphics device) starts the game as the launcher's "continue" does: the
/// same command line, so the same session comes back. Built by hand it had left the people
/// out, and a bus saved with passengers came back empty. Here a saved articulated bus with
/// passengers is read back through both command lines.
#[test]
fn a_situation_loaded_from_the_game_starts_as_from_the_launcher() {
    use omsi_content::situation::{Situation, SituationVehicle};
    let dir = std::env::temp_dir().join(format!("depot_sit_reload_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let osn = dir.join("quicksave.osn");
    let turned = |deg: f64| {
        let h = deg.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos(), 0.0, 0.0, 0.0, 0.0, 0.0]
    };
    Situation {
        name: "Quicksave".into(),
        map: "maps/Berlin/global.cfg".into(),
        vehicles: vec![
            SituationVehicle {
                file: "Vehicles/MAN_NL_NG/MAN_GN92_main.bus".into(),
                orientation: turned(350.0),
                is_my_vehicle: true,
                ..Default::default()
            },
            SituationVehicle {
                file: "Vehicles/MAN_NL_NG/MAN_GN92_trail.bus".into(),
                orientation: turned(10.0),
                coupled_with: Some(-1),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
    .save(&osn)
    .unwrap();
    let riders = vec![rider(3, Some("Terminal")), rider(12, None)];
    assert_eq!(save_riders(&osn, &riders), 2);

    // the session the player is in: started by the launcher, with people and traffic
    let root = dir.join("omsi");
    let session = Args::parse_from([
        "depot",
        "--root",
        &root.to_string_lossy(),
        "--driver",
        "Drivers/Zane.odr",
        "--traffic",
        "45",
        "--passengers",
        "--monitor-at=-1500,300",
        "--log-level",
        "debug",
    ]);
    let from_launcher = omsi_launcher_lib::situation_args(&omsi_launcher_lib::SituationStart {
        root: &root,
        situation: &osn.to_string_lossy(),
        driver: Some("Drivers/Zane.odr"),
        traffic: 45,
        passengers: true,
    });
    let from_game = reload_args(&session, &osn, false);
    // the launcher's command line, then what only a running game knows
    assert_eq!(from_game[..from_launcher.len()], from_launcher[..]);
    assert_eq!(
        from_game[from_launcher.len()..],
        ["--monitor-at=-1500,300", "--log-level=debug"]
    );
    assert_eq!(
        reload_args(&session, &osn, true)[from_launcher.len()],
        "--autostart"
    );

    // and the game each starts: the same people, traffic, passengers and bend
    let start = |line: &[String]| {
        let mut args =
            Args::try_parse_from(std::iter::once("depot".to_string()).chain(line.iter().cloned()))
                .unwrap();
        let file = PathBuf::from(args.situation.clone().unwrap());
        apply_situation_parsed(&Situation::load(&file).unwrap(), &mut args);
        args
    };
    for args in [start(&from_launcher), start(&from_game)] {
        assert!(args.passengers);
        assert_eq!(args.traffic, 45);
        assert_eq!(args.driver.as_deref(), Some("Drivers/Zane.odr"));
        assert_eq!(args.situation_riders, riders);
        assert_eq!(args.situation_trailers.len(), 1);
        // (the file holds the turn to three places: a twentieth of a degree)
        assert!(
            (args.situation_trailers[0] - 20.0).abs() < 0.1,
            "{:?}",
            args.situation_trailers
        );
    }
    assert_eq!(start(&from_game).monitor_at.as_deref(), Some("-1500,300"));

    // a session without people stays without them
    let quiet = Args::parse_from(["depot", "--root", &root.to_string_lossy()]);
    let line = reload_args(&quiet, &osn, false);
    assert!(!line.iter().any(|a| a == "--passengers"), "{line:?}");
    assert!(!start(&line).passengers);
    std::fs::remove_dir_all(&dir).unwrap();
}
