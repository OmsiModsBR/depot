//! Developer mode: the player's vehicle's file values, changed in the running game from the
//! Physics page, put back, and saved to the file with a copy of it kept.

use omsi_devtools_proto::Command;
use omsi_vehicle::edit::CameraList;
use omsi_vehicle::Vehicle;
use openomsi_game::testing::devtools::{
    camera_view_index, command_text, file_view, revert_file_values, revert_file_values_of_all,
    save_target, set_file_value, set_file_value_of_all, set_part_file_value, write_file,
    CommandNote, DepotWords, DevEvent, DevTools, FileBase, FileBases, FileSet, FileView, Outcome,
    Pending, PhysicsView, RowGroup, Tab, Target,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use winit::keyboard::KeyCode;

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
    [cog]\r\n\
    0\r\n\
    -1\r\n\
    0.92\r\n\
    \r\n\
    [rot_pnt_long]\r\n\
    -2.5\r\n\
    \r\n\
    [inv_min_turnradius]\r\n\
    0.11\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    2.75\r\n\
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
    -3.25\r\n\
    achse_maxwidth\r\n\
    2.5\r\n\
    achse_minwidth\r\n\
    1.8\r\n\
    achse_raddurchmesser\r\n\
    1\r\n\
    achse_feder\r\n\
    400000\r\n\
    achse_maxforce\r\n\
    150000\r\n\
    achse_daempfer\r\n\
    40000\r\n\
    achse_antrieb\r\n\
    1\r\n\
    \r\n\
    [add_camera_reflexion]\r\n\
    -1.2\r\n\
    5.5\r\n\
    2\r\n\
    0\r\n\
    30\r\n\
    201\r\n\
    -2\r\n\
    \r\n\
    [add_camera_reflexion_2]\r\n\
    1.2\r\n\
    5.5\r\n\
    2\r\n\
    0\r\n\
    30\r\n\
    159\r\n\
    -2\r\n\
    0.2\r\n\
    \r\n\
    [add_camera_driver]\r\n\
    -0.45\r\n\
    5.2\r\n\
    1.9\r\n\
    0\r\n\
    60\r\n\
    0\r\n\
    -8\r\n\
    \r\n\
    [add_camera_pax]\r\n\
    0.3\r\n\
    1\r\n\
    1.5\r\n\
    0\r\n\
    70\r\n\
    -5\r\n\
    10\r\n\
    \r\n\
    [add_camera_driver]\r\n\
    0\r\n\
    3\r\n\
    2.2\r\n\
    0\r\n\
    70\r\n\
    180\r\n\
    -20\r\n";

/// A folder of its own with the bus file in it; the folder comes with it.
fn bus_folder(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("depot_dev_file_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bus.bus");
    std::fs::write(&path, BUS).unwrap();
    (dir, path)
}

/// The player's vehicle of the file at `path`, on its rigid body.
fn player_of(path: &Path) -> omsi_sim::VehicleInstance {
    let def = Vehicle::load(path).unwrap();
    let ty = Arc::new(omsi_sim::VehicleType {
        def: def.into(),
        model: Default::default(),
        model_dir: path.parent().unwrap().to_path_buf(),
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
    let mut v = omsi_sim::VehicleInstance::new(ty, omsi_sim::VehicleHost::new(Default::default()));
    v.teleport(glam::DVec3::new(100.0, 200.0, 5.0), 30.0);
    v.enable_rigid_body();
    v
}

/// The tools with the panel open on the Physics page's file values of `def`.
fn tools_on_file(def: &Vehicle, base: Option<&FileBase>) -> DevTools {
    let mut t = DevTools::for_run(true).unwrap();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Physics.index()));
    t.apply(DevEvent::PhysicsView(PhysicsView::File.index()));
    t.file = Some(file_view(def, base, None, FileSet::Physics));
    t
}

fn rows_of(t: &DevTools) -> Vec<String> {
    match &t.file {
        Some(FileView::Rows { rows, .. }) => rows.iter().map(|r| r.label()).collect(),
        _ => Vec::new(),
    }
}

/// The page lists the file's values a number a line, in the file's order: the body's,
/// then each axle's; a value the file does not give is not offered.
#[test]
fn the_page_lists_the_file_s_numbers_in_its_order() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let t = tools_on_file(&def, None);
    let rows = rows_of(&t);
    assert_eq!(
        rows[..9],
        [
            "[mass]",
            "[momentofintertia] x",
            "[momentofintertia] y",
            "[momentofintertia] z",
            "[cog] x",
            "[cog] y",
            "[cog] z",
            "[schwerpunkt]",
            "[rollwiderstand]",
        ]
    );
    assert!(!rows.iter().any(|r| r.starts_with("[boundingbox]")));
    // (what the file leaves out runs with its default: shown, and marked so)
    let file = omsi_cfg::CfgFile::from_str("bus.bus", BUS);
    let keys = omsi_vehicle::edit::physics_keys(&def);
    let given = omsi_vehicle::edit::keys_in_file(&file, &keys);
    let FileView::Rows { rows: marked, .. } = file_view(&def, None, Some(&given), FileSet::Physics)
    else {
        panic!();
    };
    let defaults: Vec<String> = marked
        .iter()
        .filter(|r| !r.in_file)
        .map(|r| r.label())
        .collect();
    assert_eq!(defaults, ["[schwerpunkt]", "[rollwiderstand]"]);
    assert_eq!(rows.iter().filter(|r| *r == "achse_feder").count(), 2);
    assert_eq!(rows.len(), 11 + 14);
}

/// A number of the file is typed on its line and sent with Enter: a command for the
/// player's vehicle with the key's numbers, the typed one in its place. A number the
/// physics cannot take is not sent, and the status line says why.
#[test]
fn a_file_number_is_typed_and_sent_for_the_player_s_vehicle() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_file(&def, None);
    // (the chosen object is another: the file's values are the player's vehicle's still)
    t.target = Target::Traffic(4);
    let cog_y = rows_of(&t).iter().position(|r| r == "[cog] y").unwrap();
    t.apply(DevEvent::EditFile(cog_y));
    assert_eq!(t.edit.as_ref().unwrap().text, "-1");
    t.key(KeyCode::Backspace, true);
    t.key(KeyCode::Backspace, true);
    t.type_text("-0,5");
    t.key(KeyCode::Enter, true);
    assert!(t.edit.is_none());
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].target, Target::Player);
    assert_eq!(
        t.pending[0].command,
        Command::SetFileValue {
            key: "cog".into(),
            values: vec![0.0, -0.5, 0.92],
        }
    );
    assert_eq!(command_text(&t.pending[0].command), "cog = 0 -0.5 0.92");
    t.pending.clear();
    t.apply(DevEvent::EditFile(0));
    t.edit.as_mut().unwrap().text = "0".into();
    t.key(KeyCode::Enter, true);
    assert!(t.pending.is_empty());
    assert!(t.edit.is_some());
    assert_eq!(
        t.command_note,
        Some(CommandNote::FileValue(
            "mass: out of range (0.01 to 1000)".into()
        ))
    );
}

/// A changed value reaches the running vehicle at once: its type's definition has it and
/// its body is made again from it where it stands. A revert puts the file's values back.
#[test]
fn a_changed_value_reaches_the_running_vehicle_and_a_revert_puts_it_back() {
    let (dir, path) = bus_folder("live");
    let mut v = player_of(&path);
    let origin = v.rigid().unwrap().origin();
    let (heading, _, _) = v.rigid().unwrap().heading_pitch_bank();
    assert!((v.mass_kg() - 11200.0).abs() < 0.5);
    let mut bases = FileBases::default();
    assert!(set_file_value(&mut v, "mass", &[12.5], &mut bases).unwrap());
    assert_eq!(v.ty.def.mass, 12.5);
    assert!((v.mass_kg() - 12500.0).abs() < 0.5);
    set_file_value(&mut v, "cog", &[0.0, -0.5, 0.92], &mut bases).unwrap();
    let rb = v.rigid().unwrap();
    assert!((rb.empty_cog().y - -0.5).abs() < 1e-6);
    // (the model origin and the heading stay where they were)
    assert!((rb.origin() - origin).length() < 1e-6);
    assert!((rb.heading_pitch_bank().0 - heading).abs() < 1e-6);
    // (the file as it was is kept, once)
    let kept = bases.of(&path).unwrap().clone();
    assert_eq!(kept.def.mass, 11.2);
    let view = file_view(&v.ty.def, bases.of(&path), None, FileSet::Physics);
    let FileView::Rows { changed, rows, .. } = &view else {
        panic!("{view:?}");
    };
    assert_eq!(*changed, 2);
    assert_eq!(rows[0].was, Some(11.2));
    // values the physics cannot take, or a key the file does not give, change nothing
    assert!(set_file_value(&mut v, "mass", &[-1.0], &mut bases).is_err());
    assert!(set_file_value(&mut v, "boundingbox", &[1.0; 6], &mut bases).is_err());
    assert!(set_file_value(&mut v, "newachse 3 achse_feder", &[1.0], &mut bases).is_err());
    assert_eq!(v.ty.def.mass, 12.5);
    revert_file_values(&mut v, &bases).unwrap();
    assert_eq!(*v.ty.def, kept.def);
    assert!((v.mass_kg() - 11200.0).abs() < 0.5);
    assert!((v.rigid().unwrap().origin() - origin).length() < 1e-6);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A save writes the changed values on their own lines and nothing else, after a copy of
/// the file as it was is kept apart (never in the vehicle's folder, never written over).
#[test]
fn a_save_writes_the_changed_lines_only_and_keeps_a_copy() {
    let (dir, path) = bus_folder("save");
    let store = dir.join("backups");
    let mut v = player_of(&path);
    let mut bases = FileBases::default();
    set_file_value(&mut v, "mass", &[12.5], &mut bases).unwrap();
    set_file_value(&mut v, "newachse 2 achse_feder", &[420000.0], &mut bases).unwrap();
    let (n, copy) = write_file(&v.ty.def, bases.of(&path).unwrap(), &store, "stamp").unwrap();
    assert_eq!(n, 2);
    let want = BUS
        .replace("[mass]\r\n11.2", "[mass]\r\n12.5")
        .replace("400000", "420000");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    assert_eq!(copy, store.join("stamp").join("bus.bus"));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), BUS);
    let list = std::fs::read_to_string(store.join("stamp").join("backup.txt")).unwrap();
    assert_eq!(list, format!("copy\t{}\n", path.to_string_lossy()));
    // (the vehicle's folder holds no copy)
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    // a second save at the same stamp keeps a copy of its own
    let saved = FileBase {
        path: path.clone(),
        def: (*v.ty.def).clone(),
    };
    set_file_value(&mut v, "mass", &[13.0], &mut FileBases::default()).unwrap();
    let (_, second) = write_file(&v.ty.def, &saved, &store, "stamp").unwrap();
    assert_eq!(second, store.join("stamp-2").join("bus.bus"));
    assert_eq!(std::fs::read_to_string(&second).unwrap(), want);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file changed on the disk since the vehicle was loaded is not written over, and no copy
/// is kept; nor is a file with nothing changed.
#[test]
fn a_file_changed_on_the_disk_is_not_written() {
    let (dir, path) = bus_folder("changed");
    let store = dir.join("backups");
    let mut v = player_of(&path);
    let mut bases = FileBases::default();
    assert!(write_file(
        &v.ty.def,
        &FileBase {
            path: path.clone(),
            def: (*v.ty.def).clone()
        },
        &store,
        "s"
    )
    .is_err());
    set_file_value(&mut v, "mass", &[12.5], &mut bases).unwrap();
    let edited = BUS.replace("0.11", "0.12");
    std::fs::write(&path, &edited).unwrap();
    let why = write_file(&v.ty.def, bases.of(&path).unwrap(), &store, "s").unwrap_err();
    assert!(
        why.contains("not the one the vehicle was loaded from"),
        "{why}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
    assert!(!store.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Revert is sent only while a value is changed, once, for the player's vehicle.
#[test]
fn revert_is_sent_while_a_value_is_changed() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_file(&def, None);
    t.apply(DevEvent::RevertFile);
    assert!(t.pending.is_empty());
    let mut changed = def.clone();
    changed.mass = 12.0;
    let base = FileBase {
        path: def.path.clone(),
        def,
    };
    t.file = Some(file_view(&changed, Some(&base), None, FileSet::Physics));
    t.apply(DevEvent::RevertFile);
    t.apply(DevEvent::RevertFile);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].command, Command::RevertFileValues);
    assert_eq!(t.pending[0].target, Target::Player);
    let pending = Pending {
        part: 0,
        target: Target::Player,
        label: "Player's vehicle".into(),
        command: Command::RevertFileValues,
    };
    t.command_done(&pending, Outcome::Applied, 7);
    assert_eq!(t.applied, 1);
}

/// Every vehicle of the type reads the changed definition: one more vehicle of the very
/// type (an AI or placed copy that shares it) has the new number at once, and its body is
/// made again from it as the player's is (the game does so for every holder of the type).
#[test]
fn another_vehicle_of_the_type_reads_the_change_and_its_body_follows() {
    let (dir, path) = bus_folder("shared");
    let mut v = player_of(&path);
    let mut other = omsi_sim::VehicleInstance::new(
        v.ty.clone(),
        omsi_sim::VehicleHost::new(Default::default()),
    );
    other.teleport(glam::DVec3::new(300.0, 200.0, 5.0), 90.0);
    other.enable_rigid_body();
    let at = other.rigid().unwrap().origin();
    let mut bases = FileBases::default();
    set_file_value(&mut v, "mass", &[12.5], &mut bases).unwrap();
    assert_eq!(other.ty.def.mass, 12.5);
    assert!((other.mass_kg() - 11200.0).abs() < 0.5);
    assert!(other.refit_bodies_of(&v.ty));
    assert!((other.mass_kg() - 12500.0).abs() < 0.5);
    assert!((other.rigid().unwrap().origin() - at).length() < 1e-6);
    // (a vehicle of another type is not touched)
    let (dir2, path2) = bus_folder("shared_other");
    let mut third = player_of(&path2);
    assert!(third.refit_bodies_of(&v.ty));
    assert!((third.mass_kg() - 11200.0).abs() < 0.5);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&dir2).unwrap();
}

/// The other vehicles of the type are built again only for a value of the physics: a
/// camera's value, set or put back, leaves their bodies as they are (one whose body still
/// has the mass the type had before shows it), while the mass reaches them.
#[test]
fn a_camera_s_value_builds_no_other_vehicle_s_body_again() {
    let (dir, path) = bus_folder("shared_camera");
    let mut v = player_of(&path);
    let mut other = omsi_sim::VehicleInstance::new(
        v.ty.clone(),
        omsi_sim::VehicleHost::new(Default::default()),
    );
    other.teleport(glam::DVec3::new(300.0, 200.0, 5.0), 90.0);
    other.enable_rigid_body();
    let mut bases = FileBases::default();
    // (the mass of the type changed for the player's vehicle alone: the other one's body
    // still has the mass it was built with)
    set_file_value(&mut v, "mass", &[12.5], &mut bases).unwrap();
    assert!((other.mass_kg() - 11200.0).abs() < 0.5);
    set_file_value_of_all(
        &mut v,
        [&mut other],
        "camera_reflexion 2 yaw",
        &[157.5],
        &mut bases,
    )
    .unwrap();
    assert_eq!(other.ty.def.cameras_reflexion[1].yaw, 157.5);
    assert!((other.mass_kg() - 11200.0).abs() < 0.5);
    // (a revert of the mirror alone does not either; one with the mass does)
    let mut mirror_only = FileBases::default();
    mirror_only.keep(&path, &{
        let mut d = (*v.ty.def).clone();
        d.cameras_reflexion[1].yaw = 159.0;
        d
    });
    revert_file_values_of_all(&mut v, [&mut other], &mirror_only).unwrap();
    assert_eq!(other.ty.def.cameras_reflexion[1].yaw, 159.0);
    assert!((other.mass_kg() - 11200.0).abs() < 0.5);
    set_file_value_of_all(&mut v, [&mut other], "mass", &[13.0], &mut bases).unwrap();
    assert!((other.mass_kg() - 13000.0).abs() < 0.5);
    revert_file_values_of_all(&mut v, [&mut other], &bases).unwrap();
    assert!((other.mass_kg() - 11200.0).abs() < 0.5);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The files changed are kept apart: a vehicle the player left with changes keeps its own
/// file as it was, for its Revert and Save, while another vehicle's file is changed.
#[test]
fn each_vehicle_file_keeps_its_own_values_as_they_were() {
    let (dir_a, path_a) = bus_folder("bases_a");
    let (dir_b, path_b) = bus_folder("bases_b");
    let mut a = player_of(&path_a);
    let mut b = player_of(&path_b);
    let mut bases = FileBases::default();
    set_file_value(&mut a, "mass", &[12.5], &mut bases).unwrap();
    set_file_value(&mut b, "mass", &[9.0], &mut bases).unwrap();
    set_file_value(&mut a, "mass", &[13.0], &mut bases).unwrap();
    assert_eq!(bases.of(&path_a).unwrap().def.mass, 11.2);
    assert_eq!(bases.of(&path_b).unwrap().def.mass, 11.2);
    let FileView::Rows { changed, .. } =
        file_view(&a.ty.def, bases.of(&path_a), None, FileSet::Physics)
    else {
        panic!();
    };
    assert_eq!(changed, 1);
    revert_file_values(&mut a, &bases).unwrap();
    assert_eq!(a.ty.def.mass, 11.2);
    assert_eq!(b.ty.def.mass, 9.0);
    // (nothing changed: nothing to put back)
    assert!(revert_file_values(&mut a, &bases).is_err());
    let store = dir_b.join("backups");
    write_file(&b.ty.def, bases.of(&path_b).unwrap(), &store, "s").unwrap();
    assert!(std::fs::read_to_string(&path_b)
        .unwrap()
        .contains("[mass]\r\n9\r\n"));
    std::fs::remove_dir_all(&dir_a).unwrap();
    std::fs::remove_dir_all(&dir_b).unwrap();
}

/// A number no vehicle has is refused before it reaches the vehicle, and the vehicle and
/// its body stay as they were.
#[test]
fn a_number_no_vehicle_has_changes_nothing() {
    let (dir, path) = bus_folder("absurd");
    let mut v = player_of(&path);
    let at = v.rigid().unwrap().origin();
    let mut bases = FileBases::default();
    for (key, values) in [
        ("mass", vec![1.0e-30]),
        ("mass", vec![1.0e30]),
        ("momentofintertia", vec![1.0e-30, 61.0, 58.0]),
        ("cog", vec![0.0, 1.0e30, 0.92]),
        ("newachse 1 achse_raddurchmesser", vec![1.0e-30]),
        ("newachse 2 achse_long", vec![-1.0e30]),
    ] {
        let why = set_file_value(&mut v, key, &values, &mut bases).unwrap_err();
        assert!(why.contains("out of range"), "{key}: {why}");
    }
    assert_eq!(v.ty.def.replaced(), 0);
    assert_eq!(bases, FileBases::default());
    assert!((v.mass_kg() - 11200.0).abs() < 0.5);
    assert!((v.rigid().unwrap().origin() - at).length() < 1e-9);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The tools with the panel open on the Cameras page, the mirrors of `def`.
fn tools_on_mirrors(def: &Vehicle, base: Option<&FileBase>) -> DevTools {
    let mut t = DevTools::for_run(true).unwrap();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Cameras.index()));
    t.file = Some(file_view(
        def,
        base,
        None,
        FileSet::Cameras(CameraList::Mirror),
    ));
    t
}

/// The Cameras page lists the mirrors of the file, a number a line, mirror by mirror in
/// the file's order (the three kinds of block numbered together); the second kind's one
/// more value too.
#[test]
fn the_cameras_page_lists_the_mirrors_in_the_file_s_order() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let t = tools_on_mirrors(&def, None);
    let values = ["x", "y", "z", "distance", "fov", "yaw", "pitch"];
    let mut want: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    want.extend(values.iter().map(|v| v.to_string()));
    want.push("extra".into());
    assert_eq!(rows_of(&t), want);
    let Some(FileView::Rows { rows, .. }) = &t.file else {
        panic!("{:?}", t.file);
    };
    assert_eq!(rows[0].group(), RowGroup::Camera(CameraList::Mirror, 1));
    assert_eq!(rows[7].group(), RowGroup::Camera(CameraList::Mirror, 2));
    assert_eq!(rows[12].value(), 159.0);
    // (the Physics page does not list them)
    let t = tools_on_file(&def, None);
    assert!(!rows_of(&t).iter().any(|l| l == "fov"));
}

/// A mirror's number is typed on the Cameras page and sent for the player's vehicle; a
/// field of view no picture can be drawn with is refused before it is sent.
#[test]
fn a_mirror_s_number_is_typed_and_sent() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_mirrors(&def, None);
    t.apply(DevEvent::EditFile(11));
    assert_eq!(t.edit.as_ref().unwrap().text, "30");
    t.edit.as_mut().unwrap().text = "35".into();
    t.key(KeyCode::Enter, true);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].target, Target::Player);
    assert_eq!(
        t.pending[0].command,
        Command::SetFileValue {
            key: "camera_reflexion 2 fov".into(),
            values: vec![35.0],
        }
    );
    t.pending.clear();
    t.apply(DevEvent::EditFile(11));
    t.edit.as_mut().unwrap().text = "180".into();
    t.key(KeyCode::Enter, true);
    assert!(t.pending.is_empty());
    assert_eq!(
        t.command_note,
        Some(CommandNote::FileValue(
            "camera_reflexion 2 fov: out of range (1.1 to 179.9)".into()
        ))
    );
    // (the game draws a mirror of 1° or less with 50°: none is sent that it would not draw)
    t.apply(DevEvent::EditFile(11));
    t.edit.as_mut().unwrap().text = "1".into();
    t.key(KeyCode::Enter, true);
    assert!(t.pending.is_empty());
}

/// A mirror's changed number reaches the running vehicle's type at once (the mirrors are
/// drawn from it every frame); the body is not made again for it. It counts among the
/// file's changes on either page, is saved on its own line, and a revert puts it back.
#[test]
fn a_mirror_s_change_is_live_saved_and_reverted() {
    let (dir, path) = bus_folder("mirror");
    let store = dir.join("backups");
    let mut v = player_of(&path);
    let origin = v.rigid().unwrap().origin();
    let mut bases = FileBases::default();
    // (false: no value of the physics, so no vehicle of the type builds its body again)
    assert!(!set_file_value(&mut v, "camera_reflexion 2 yaw", &[157.5], &mut bases).unwrap());
    assert_eq!(v.ty.def.cameras_reflexion[1].yaw, 157.5);
    assert_eq!(v.ty.def.cameras_reflexion[0].yaw, 201.0);
    assert!((v.rigid().unwrap().origin() - origin).length() < 1e-9);
    assert!(set_file_value(&mut v, "camera_reflexion 1 extra", &[1.0], &mut bases).is_err());
    assert!(set_file_value(&mut v, "camera_reflexion 3 yaw", &[1.0], &mut bases).is_err());
    for set in [FileSet::Physics, FileSet::Cameras(CameraList::Mirror)] {
        let FileView::Rows { changed, .. } = file_view(&v.ty.def, bases.of(&path), None, set)
        else {
            panic!("{set:?}");
        };
        assert_eq!(changed, 1, "{set:?}");
    }
    let (n, _) = write_file(&v.ty.def, bases.of(&path).unwrap(), &store, "stamp").unwrap();
    assert_eq!(n, 1);
    let want = BUS.replace("159\r\n", "157.5\r\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    // (and back: a revert to the file as the vehicle was loaded)
    let loaded = Vehicle::parse(&omsi_cfg::CfgFile::from_str(&path, BUS));
    let mut bases = FileBases::default();
    bases.keep(&path, &loaded);
    assert!(!revert_file_values(&mut v, &bases).unwrap());
    assert_eq!(v.ty.def.cameras_reflexion[1].yaw, 159.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The tools with the panel open on the Cameras page, the view `view` of `def`.
fn tools_on_cameras(def: &Vehicle, view: CameraList) -> DevTools {
    let mut t = DevTools::for_run(true).unwrap();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Cameras.index()));
    t.apply(DevEvent::CameraView(camera_view_index(view)));
    t.file = Some(file_view(def, None, None, FileSet::Cameras(view)));
    t
}

/// The Cameras page's Driver and Passengers views list those cameras of the file, each
/// numbered in the file's order (a passenger camera between two driver's ones counts in
/// its own list).
#[test]
fn the_driver_s_and_the_passengers_cameras_are_listed_apart() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let t = tools_on_cameras(&def, CameraList::Driver);
    assert_eq!(t.camera_view, CameraList::Driver);
    let Some(FileView::Rows { rows, .. }) = &t.file else {
        panic!("{:?}", t.file);
    };
    assert_eq!(rows.len(), 14);
    assert_eq!(rows[0].group(), RowGroup::Camera(CameraList::Driver, 1));
    assert_eq!(rows[7].group(), RowGroup::Camera(CameraList::Driver, 2));
    assert_eq!(rows[12].value(), 180.0);
    let t = tools_on_cameras(&def, CameraList::Pax);
    let Some(FileView::Rows { rows, .. }) = &t.file else {
        panic!("{:?}", t.file);
    };
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[0].group(), RowGroup::Camera(CameraList::Pax, 1));
    assert_eq!(rows[4].value(), 70.0);
}

/// A driver's camera's number is sent like a mirror's, under its own list's name, and a
/// changed camera is saved on its own line; the mirrors' and the cameras' lines of the
/// file are told apart.
#[test]
fn a_driver_s_camera_is_changed_and_saved() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_cameras(&def, CameraList::Driver);
    t.apply(DevEvent::EditFile(13));
    t.edit.as_mut().unwrap().text = "-15".into();
    t.key(KeyCode::Enter, true);
    assert_eq!(
        t.pending[0].command,
        Command::SetFileValue {
            key: "camera_driver 2 pitch".into(),
            values: vec![-15.0],
        }
    );
    let (dir, path) = bus_folder("camera");
    let store = dir.join("backups");
    let mut v = player_of(&path);
    let at = v.rigid().unwrap().origin();
    let mut bases = FileBases::default();
    set_file_value(&mut v, "camera_driver 2 pitch", &[-15.0], &mut bases).unwrap();
    set_file_value(&mut v, "camera_pax 1 fov", &[75.0], &mut bases).unwrap();
    assert_eq!(v.ty.def.cameras_driver[1].pitch, -15.0);
    assert_eq!(v.ty.def.cameras_pax[0].fov, 75.0);
    assert!((v.rigid().unwrap().origin() - at).length() < 1e-9);
    let (n, _) = write_file(&v.ty.def, bases.of(&path).unwrap(), &store, "s").unwrap();
    assert_eq!(n, 2);
    let want = BUS
        .replace("180\r\n-20\r\n", "180\r\n-15\r\n")
        .replace("0\r\n70\r\n-5\r\n", "0\r\n75\r\n-5\r\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// "Look through it" asks the game for the camera's view: a driver's or a passenger
/// camera, by its place in the file's list; a mirror has none, nor does a closed panel.
#[test]
fn look_through_it_asks_for_the_camera() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_cameras(&def, CameraList::Driver);
    t.apply(DevEvent::GoToCamera(1));
    assert_eq!(t.go_to, Some((CameraList::Driver, 1)));
    t.go_to = None;
    t.apply(DevEvent::CameraView(camera_view_index(CameraList::Pax)));
    t.apply(DevEvent::GoToCamera(0));
    assert_eq!(t.go_to, Some((CameraList::Pax, 0)));
    t.go_to = None;
    t.apply(DevEvent::CameraView(camera_view_index(CameraList::Mirror)));
    t.apply(DevEvent::GoToCamera(0));
    assert_eq!(t.go_to, None);
    t.apply(DevEvent::CameraView(camera_view_index(CameraList::Driver)));
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::GoToCamera(0));
    assert_eq!(t.go_to, None);
}

/// The panel names the file Save writes into before the click: from the game's `Vehicles`
/// folder on (any case), or the whole path of a file in none.
#[test]
fn the_file_save_writes_into_is_named_from_the_vehicles_folder() {
    let inside = Path::new("/games/OMSI 2/Vehicles/MAN_SD200/SD200.bus");
    assert_eq!(save_target(inside), "Vehicles/MAN_SD200/SD200.bus");
    let lower = Path::new("/games/OMSI 2/vehicles/Bus/a.bus");
    assert_eq!(save_target(lower), "vehicles/Bus/a.bus");
    let outside = Path::new("/tmp/bus/a.bus");
    assert_eq!(save_target(outside), "/tmp/bus/a.bus");
}

/// "Look through it" and the schedule's and ticket desk's keys choose a driver's camera by
/// the camera keys' choice, which counts from the file's standard camera: the choice made
/// for a camera shows that camera, whatever the standard one and the number of cameras.
#[test]
fn the_choice_made_for_a_driver_s_camera_shows_it() {
    use openomsi_game::testing::player::{driver_camera_choice, driver_camera_shown};
    // (three cameras, the standard one the second: the choice 0 shows it)
    assert_eq!(driver_camera_shown(1, 0, 3), 1);
    assert_eq!(driver_camera_choice(1, 0, 3), 2);
    for n in 1..=6 {
        for std in 0..8 {
            for camera in 0..n {
                let choice = driver_camera_choice(std, camera, n);
                assert!(choice < n);
                assert_eq!(
                    driver_camera_shown(std, choice, n),
                    camera,
                    "{n} {std} {camera}"
                );
            }
        }
    }
}

/// A vehicle with coupled parts lists the cameras of the part chosen on the Cameras page
/// (the driver's and the passengers'; the game uses the front part's mirrors only), a value
/// typed there is sent for that part, and the Physics page and a revert stay the front's.
#[test]
fn the_cameras_page_chooses_the_part_whose_cameras_it_lists() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_cameras(&def, CameraList::Pax);
    // (a vehicle of three parts: an articulated bus's two, and a biarticulated one's third)
    assert_eq!(t.part_in_use(), 0);
    t.file_parts = 3;
    t.apply(DevEvent::FilePart(2));
    assert_eq!(t.part_in_use(), 2);
    assert_eq!(t.frame(0.0).panel.unwrap().file_part, 2);
    // (a part past the last is the last)
    t.apply(DevEvent::FilePart(9));
    assert_eq!(t.part_in_use(), 2);
    t.apply(DevEvent::FilePart(1));
    t.edit = None;
    t.apply(DevEvent::EditFile(4));
    t.edit.as_mut().unwrap().text = "75".into();
    t.key(KeyCode::Enter, true);
    assert_eq!(t.pending[0].part, 1);
    assert_eq!(t.pending[0].target, Target::Player);
    // (the mirrors and the other pages are the front part's)
    t.apply(DevEvent::CameraView(camera_view_index(CameraList::Mirror)));
    assert_eq!(t.part_in_use(), 0);
    t.apply(DevEvent::CameraView(camera_view_index(CameraList::Driver)));
    assert_eq!(t.part_in_use(), 1);
    t.apply(DevEvent::Tab(Tab::Physics.index()));
    assert_eq!(t.part_in_use(), 0);
    // (a vehicle of one part has no choice)
    let mut one = tools_on_cameras(&def, CameraList::Driver);
    one.file_parts = 1;
    one.apply(DevEvent::FilePart(1));
    assert_eq!(one.part_in_use(), 0);
}

/// A coupled part's camera changes in the part's own type, which every holder reads and
/// whose file keeps its own base; a physics value is told apart, as the bodies are made again.
#[test]
fn a_coupled_part_s_camera_is_changed_in_its_own_type() {
    let (dir, path) = bus_folder("part_camera");
    let part = player_of(&path);
    let mut bases = FileBases::default();
    // (a camera builds no body again)
    assert!(
        !set_part_file_value(&part.ty, "camera_pax 1 fov", &[75.0], &mut bases)
            .unwrap()
            .0
    );
    assert_eq!(part.ty.def.cameras_pax[0].fov, 75.0);
    assert!(bases.of(&path).is_some());
    assert_eq!(bases.of(&path).unwrap().def.cameras_pax[0].fov, 70.0);
    // (a physics value does: the part's bodies are made again from the new definition)
    assert!(
        set_part_file_value(&part.ty, "mass", &[9.0], &mut bases)
            .unwrap()
            .0
    );
    assert_eq!(part.ty.def.mass, 9.0);
    // (a number the file's key does not take changes nothing)
    assert!(set_part_file_value(&part.ty, "mass", &[-1.0], &mut bases).is_err());
    assert_eq!(part.ty.def.mass, 9.0);
    assert!(set_part_file_value(&part.ty, "no such key", &[1.0], &mut bases).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Physics page's file values are of the part chosen there too: the part choice is the
/// page's in the File view only, and a value typed is sent for that part.
#[test]
fn the_physics_file_values_are_of_the_part_chosen() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_file(&def, None);
    t.file_parts = 2;
    assert_eq!(t.part_in_use(), 0);
    t.apply(DevEvent::FilePart(1));
    assert_eq!(t.part_in_use(), 1);
    assert_eq!(t.frame(0.0).panel.unwrap().file_part, 1);
    t.apply(DevEvent::EditFile(0));
    t.edit.as_mut().unwrap().text = "11.5".into();
    t.key(KeyCode::Enter, true);
    assert_eq!(t.pending[0].part, 1);
    // (the Reading view has no part: it is the vehicle's own motion)
    t.apply(DevEvent::PhysicsView(PhysicsView::Reading.index()));
    assert_eq!(t.part_in_use(), 0);
}

/// What only Project Depot Physics reads, appended to the bus: the body's design travel,
/// and a third axle that steers, on a mixed suspension, with its roll values.
const DEPOT_KEYS: &str = "\r\n[depot_physics]\r\n\
    \r\n\
    [depot_design_travel]\r\n\
    0.08\r\n\
    \r\n\
    [newachse]\r\n\
    achse_long\r\n\
    -6.1\r\n\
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
    achse_steer_angle\r\n\
    15\r\n\
    achse_steer_centring\r\n\
    20\r\n\
    achse_suspension\r\n\
    mixed\r\n\
    achse_steel_share\r\n\
    0.25\r\n\
    achse_antiroll\r\n\
    120\r\n";

fn depot_bus() -> String {
    format!("{BUS}{DEPOT_KEYS}")
}

/// The file's values that only Project Depot Physics reads stand on the page with the
/// others, each where the file gives it and marked as such; what the file says to that
/// physics in words comes with them, and a file without any shows none.
#[test]
fn the_page_lists_what_only_depot_physics_reads() {
    let text = depot_bus();
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", &text));
    assert_eq!(def.axles.len(), 3);
    let view = file_view(&def, None, None, FileSet::Physics);
    let FileView::Rows { rows, depot, .. } = &view else {
        panic!("{view:?}");
    };
    let marked: Vec<(RowGroup, String)> = rows
        .iter()
        .filter(|r| r.key.is_depot())
        .map(|r| (r.group(), r.label()))
        .collect();
    assert_eq!(
        marked,
        [
            (RowGroup::Body, "[depot_design_travel]".to_string()),
            (RowGroup::Axle(3), "achse_steer_angle".to_string()),
            (RowGroup::Axle(3), "achse_steer_centring".to_string()),
            (RowGroup::Axle(3), "achse_steel_share".to_string()),
            (RowGroup::Axle(3), "achse_antiroll".to_string()),
        ]
    );
    assert_eq!(
        *depot,
        DepotWords {
            physics_key: true,
            suspension: vec![None, None, Some("mixed")],
        }
    );
    // (a file without them: no such line, nothing said in words; the cameras' pages
    // say nothing of the physics either)
    let plain = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let FileView::Rows { rows, depot, .. } = file_view(&plain, None, None, FileSet::Physics) else {
        panic!();
    };
    assert!(rows.iter().all(|r| !r.key.is_depot()));
    assert_eq!(
        depot,
        DepotWords {
            physics_key: false,
            suspension: vec![None, None],
        }
    );
    let FileView::Rows { depot, .. } =
        file_view(&def, None, None, FileSet::Cameras(CameraList::Mirror))
    else {
        panic!();
    };
    assert_eq!(depot, DepotWords::default());
}

/// A value of Project Depot Physics is typed and sent as any other of the file, reaches
/// the running vehicle, is put back by a revert and written on its own line by a save.
#[test]
fn a_depot_value_is_typed_changed_live_and_saved() {
    let (dir, path) = bus_folder("depot_keys");
    let text = depot_bus();
    std::fs::write(&path, &text).unwrap();
    let mut v = player_of(&path);
    let mut t = tools_on_file(&v.ty.def, None);
    let at = rows_of(&t)
        .iter()
        .position(|r| r == "achse_steer_angle")
        .unwrap();
    t.apply(DevEvent::EditFile(at));
    assert_eq!(t.edit.as_ref().unwrap().text, "15");
    t.edit.as_mut().unwrap().text = "12.5".into();
    t.key(KeyCode::Enter, true);
    assert_eq!(
        t.pending[0].command,
        Command::SetFileValue {
            key: "newachse 3 achse_steer_angle".into(),
            values: vec![12.5],
        }
    );
    // (a number the file's own rule refuses is not sent)
    t.pending.clear();
    t.apply(DevEvent::EditFile(at));
    t.edit.as_mut().unwrap().text = "90".into();
    t.key(KeyCode::Enter, true);
    assert!(t.pending.is_empty());

    let mut bases = FileBases::default();
    assert!(set_file_value(&mut v, "newachse 3 achse_steer_angle", &[12.5], &mut bases).unwrap());
    assert!(set_file_value(&mut v, "depot_design_travel", &[0.1], &mut bases).unwrap());
    assert!(set_file_value(&mut v, "newachse 3 achse_antiroll", &[150.0], &mut bases).unwrap());
    assert_eq!(v.ty.def.axles[2].steer.map(|s| s.lock_deg), Some(12.5));
    assert_eq!(v.ty.def.design_travel, Some(0.1));
    assert_eq!(v.ty.def.axles[2].roll.antiroll, Some(150.0));
    assert!(v.rigid().is_some());
    // (one the file does not give an axle cannot be set)
    assert!(set_file_value(&mut v, "newachse 1 achse_antiroll", &[150.0], &mut bases).is_err());
    let view = file_view(&v.ty.def, bases.of(&path), None, FileSet::Physics);
    let FileView::Rows { changed, .. } = &view else {
        panic!("{view:?}");
    };
    assert_eq!(*changed, 3);

    let base = bases.of(&path).unwrap().clone();
    let (n, _) = write_file(&v.ty.def, &base, &dir.join("backups"), "stamp").unwrap();
    assert_eq!(n, 3);
    let want = text
        .replace("achse_steer_angle\r\n15", "achse_steer_angle\r\n12.5")
        .replace("0.08", "0.1")
        .replace("achse_antiroll\r\n120", "achse_antiroll\r\n150");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);

    revert_file_values(&mut v, &bases).unwrap();
    assert_eq!(*v.ty.def, base.def);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Another vehicle under the player: the pages that show the player's vehicle's file go
/// back to its first part, and a number being typed for the vehicle before is dropped,
/// not sent to the new one.
#[test]
fn another_vehicle_under_the_player_drops_what_was_typed_for_the_one_before() {
    let def = Vehicle::parse(&omsi_cfg::CfgFile::from_str("bus.bus", BUS));
    let mut t = tools_on_file(&def, None);
    t.player_vehicle_is(Some(1), String::new);
    t.file_parts = 2;
    t.apply(DevEvent::FilePart(1));
    t.apply(DevEvent::EditFile(0));
    assert!(t.edit.is_some());
    // (the same vehicle: nothing lets go)
    t.player_vehicle_is(Some(1), String::new);
    assert!(t.edit.is_some());
    assert_eq!(t.part_in_use(), 1);
    t.player_vehicle_is(Some(2), String::new);
    assert!(t.edit.is_none());
    assert_eq!(t.part_in_use(), 0);
    assert!(t.pending.is_empty());
}
