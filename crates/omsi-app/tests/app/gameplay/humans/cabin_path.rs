//! The riders inside a bus and its paths: who is in the way of whom, and when somebody at
//! their place steps onto the path to get off.

use glam::{DVec2, DVec3, Mat4, Vec3};
use hashbrown::HashMap;
use omsi_sim::people::omsi_anim::OmsiAnim;
use omsi_sim::people::{Activity, HumanType};
use openomsi_game::testing::humans::pax::*;
use openomsi_game::testing::humans::*;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A folder of its own for each caller (the tests run side by side).
fn scratch(name: &str) -> std::path::PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("{name}-{}-{n}", std::process::id()))
}

/// A 12 m bus at the origin heading north (+y), its aisle down the middle: the front door
/// at point 0 (right side, y 4), the aisle points 1 (y 4), 2 (y 2) and 3 (y 0), and one
/// seat left of point 3.
fn aisle_bus() -> BusNow {
    let dir = scratch("omsi-cabin-path");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("test.bus"), "[boundingbox]\n2.5\n12\n3\n0\n0\n1.5\n\n[passengercabin]\ncabin.cfg\n\n[paths]\npaths.cfg\n").unwrap();
    std::fs::write(
        dir.join("paths.cfg"),
        "[pathpnt]\n1.1\n4\n0.4\n\n[pathpnt]\n0\n4\n0.4\n\n[pathpnt]\n0\n2\n0.4\n\n[pathpnt]\n0\n0\n0.4\n\n[pathlink]\n0\n1\n\n[pathlink]\n1\n2\n\n[pathlink]\n2\n3\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("cabin.cfg"),
        "[entry]\n0\n\n[exit]\n0\n\n[passpos]\n-0.6\n0\n0.9\n0.45\n0\n",
    )
    .unwrap();
    let def = omsi_vehicle::Vehicle::load(&dir.join("test.bus")).unwrap();
    let cabin = Cabin::load_train(&[(&def, Vec3::ZERO, f32::INFINITY)]).expect("cabin");
    std::fs::remove_dir_all(&dir).ok();
    BusNow {
        id: BusId::Player,
        cabin: Arc::new(cabin),
        pos: DVec3::ZERO,
        rot: Mat4::IDENTITY,
        heading: 0.0,
        speed: 0.0,
        entry_open: vec![true],
        exit_open: vec![true],
        walk_open: None,
        interior: 0.0,
        air: CabinAir::default(),
        half: DVec2::new(1.25, 6.0),
        centre: DVec2::ZERO,
        accel: DVec2::ZERO,
        trailers: Vec::new(),
        terminus: None,
        takes: Takes::Terminus,
        next_stop: None,
        places_off: Vec::new(),
        served: None,
    }
}

/// A bus standing with two exits: a shut one on the left at the front (point 0, x -1.1, y
/// 2) and an open one on the right at the rear (point 3, x 1.1, y -2), joined by the aisle
/// (points 1 and 2).
fn two_exit_bus() -> BusNow {
    let dir = scratch("omsi-cabin-exits");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("test.bus"), "[boundingbox]\n2.5\n12\n3\n0\n0\n1.5\n\n[passengercabin]\ncabin.cfg\n\n[paths]\npaths.cfg\n").unwrap();
    std::fs::write(
        dir.join("paths.cfg"),
        "[pathpnt]\n-1.1\n2\n0.4\n\n[pathpnt]\n0\n2\n0.4\n\n[pathpnt]\n0\n-2\n0.4\n\n[pathpnt]\n1.1\n-2\n0.4\n\n[pathlink]\n0\n1\n\n[pathlink]\n1\n2\n\n[pathlink]\n2\n3\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("cabin.cfg"),
        "[entry]\n3\n\n[exit]\n0\n\n[exit]\n3\n\n[passpos]\n-0.6\n2.5\n0.9\n0.45\n0\n",
    )
    .unwrap();
    let def = omsi_vehicle::Vehicle::load(&dir.join("test.bus")).unwrap();
    let cabin = Cabin::load_train(&[(&def, Vec3::ZERO, f32::INFINITY)]).expect("cabin");
    std::fs::remove_dir_all(&dir).ok();
    let mut bus = aisle_bus();
    bus.cabin = Arc::new(cabin);
    bus.entry_open = vec![true];
    bus.exit_open = vec![false, true];
    bus
}

/// A rider of `bus` at `at` (its frame), facing the rear (-y).
fn rider(ty: &Arc<HumanType>, id: u32, task: Task, st: u8, at: DVec3) -> Person {
    let mut x = Pax::new(1.1, 0.5);
    x.task = task;
    x.st = st;
    x.bus = Some(BusId::Player);
    x.inside = Some(BusId::Player);
    x.pos = at;
    x.yaw = std::f64::consts::PI;
    Person {
        id,
        ty: ty.clone(),
        variant: 0,
        meshes: Vec::new(),
        position: at,
        heading: 180.0,
        lheading: 180.0,
        place: Place::Bus(BusId::Player, at.as_vec3()),
        vel: DVec2::ZERO,
        pace: 1.1,
        activity: Activity::Stand,
        anim: OmsiAnim::default(),
        state: State::Pax(Box::new(x)),
        t_state: 0.0,
        skins: Vec::new(),
        skin_bones: None,
        pose_changed: false,
        interior: 0.0,
        lit: 0.0,
        tilt: Mat4::IDENTITY,
        age: 40.0,
        stuck: 0.0,
        ghost: 0.0,
        car_wait: 0.0,
        detour: 0.0,
        detour_side: 0.0,
        why: "",
        skinned: false,
        since_posed: 0,
        posed_at: (DVec3::ZERO, 0.0),
        ankles: [Vec3::ZERO; 2],
        puppet: None,
        remote: false,
    }
}

fn human_type() -> Arc<HumanType> {
    let dir = scratch("omsi-cabin-path-hum");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("person.hum"), "[model]\nmodel.cfg\n").unwrap();
    std::fs::write(dir.join("model.cfg"), "").unwrap();
    let ty = Arc::new(HumanType::load(&dir.join("person.hum")).unwrap());
    std::fs::remove_dir_all(&dir).ok();
    ty
}

fn pax_of(h: &Humans, i: usize) -> &Pax {
    match &h.people[i].state {
        State::Pax(x) => x,
        _ => panic!("not a passenger"),
    }
}

#[test]
fn only_the_riders_walking_the_paths_are_in_the_way() {
    let mut x = Pax::new(1.1, 0.5);
    x.inside = Some(BusId::Player);
    for (task, holds, on_path, at_place) in [
        (Task::InBusToPlace, false, true, false),
        (Task::InBusToExit, false, true, false),
        (Task::InBusToExit, true, false, true),
        (Task::SittingInBus, false, false, true),
    ] {
        x.task = task;
        x.holds_place = holds;
        assert_eq!(
            (x.on_the_path(), x.at_place()),
            (on_path, at_place),
            "{task:?} holding {holds}"
        );
    }
    // (outside the bus: neither)
    x.inside = None;
    x.task = Task::InBusToExit;
    assert!(!x.on_the_path() && !x.at_place());

    // somebody walking down the aisle, a rider standing 0.4 m in front of them
    let bus = aisle_bus();
    let ty = human_type();
    let mut h = Humans::new(Path::new("/nonexistent"));
    h.people = vec![
        rider(&ty, 1, Task::InBusToPlace, 5, DVec3::new(0.0, 1.0, 0.4)),
        rider(&ty, 2, Task::SittingInBus, 0, DVec3::new(0.0, 0.6, 0.4)),
    ];
    let buses = [bus];
    assert_eq!(blockers(&h, 0, &buses).0, 0, "a rider at their place");
    // waiting there to get off, the path by them full: still at their place
    if let State::Pax(x) = &mut h.people[1].state {
        x.task = Task::InBusToExit;
        x.holds_place = true;
    }
    assert_eq!(
        blockers(&h, 0, &buses).0,
        0,
        "a rider waiting at their place"
    );
    // on the path to the exit, standing in the queue: in the way
    if let State::Pax(x) = &mut h.people[1].state {
        x.holds_place = false;
        x.st = 6;
    }
    assert_eq!(blockers(&h, 0, &buses).0, 3, "a rider queuing on the path");
}

#[test]
fn a_rider_stays_at_their_place_until_the_path_by_it_has_room() {
    let bus = aisle_bus();
    let ty = human_type();
    let seat = bus.cabin.seats[0].pos.as_dvec3() - DVec3::Z * 0.45;
    let mut h = Humans::new(Path::new("/nonexistent"));
    h.people = vec![
        rider(&ty, 1, Task::InBusToExit, 0, seat),
        // somebody walking to the front, on the point next to the seat
        rider(&ty, 2, Task::InBusToExit, 5, DVec3::new(0.0, 0.2, 0.4)),
    ];
    if let State::Pax(x) = &mut h.people[0].state {
        x.holds_place = true;
        x.seat = Some(0);
        x.pt = Some(3);
        x.pax_state = 2.0;
    }
    assert!(!leave_place(&mut h, 0, &bus));
    let x = pax_of(&h, 0);
    assert!(x.holds_place && x.seat == Some(0) && x.st == 0);
    assert_eq!(x.pos, seat, "seated where they were, not put on the path");
    assert_eq!(x.pax_state, 2.0);
    // a rider waiting at their place next to the point does not keep it taken
    if let State::Pax(x) = &mut h.people[1].state {
        x.holds_place = true;
        x.st = 0;
    }
    assert!(leave_place(&mut h, 0, &bus));
    let x = pax_of(&h, 0);
    assert!(!x.holds_place && x.seat.is_none() && x.st == 5);
    assert!(
        (x.pos - DVec3::new(0.0, 0.0, 0.4)).length() < 1e-6,
        "on the point nearest the seat: {:?}",
        x.pos
    );
    assert_eq!(x.pax_state, 1.0);
}

#[test]
fn a_walker_two_metres_on_leaves_the_point_free() {
    let bus = aisle_bus();
    let ty = human_type();
    let q = Vec3::new(0.0, 0.0, 0.4);
    let near = rider(&ty, 1, Task::InBusToPlace, 5, DVec3::new(0.3, 0.3, 0.4));
    let far = rider(&ty, 2, Task::InBusToPlace, 5, DVec3::new(0.0, 2.0, 0.4));
    let x = |p: &Person| match &p.state {
        State::Pax(x) => (**x).clone(),
        _ => unreachable!(),
    };
    assert!(!path_point_free(q, bus.id, [&x(&near)]));
    assert!(path_point_free(q, bus.id, [&x(&far)]));
    // (another bus's rider standing on the same spot of their own bus)
    let mut other = x(&near);
    other.inside = Some(BusId::Ai(9));
    assert!(path_point_free(q, bus.id, [&other]));
}

#[test]
fn the_way_out_is_the_nearest_open_exit() {
    let mut bus = two_exit_bus();
    let front = Vec3::new(0.0, 2.0, 0.4);
    // the left door is nearer but shut: the open right one
    assert_eq!(exit_for(&bus, front, None), (Some(3), Some(1)));
    // every exit shut (the bus rolling in): the nearest
    bus.exit_open = vec![false, false];
    assert_eq!(exit_for(&bus, front, None), (Some(0), Some(0)));
}

/// A rider who got up at a standing bus had never had the once-a-second look for an open
/// exit timed (the timer is set only while the bus rolls): waiting at the shut left door
/// with the right one open, they stood there for good, and the riders whose way onto the
/// path they stood on stayed at their places.
#[test]
fn a_rider_waiting_at_a_shut_exit_turns_to_an_open_one() {
    let bus = two_exit_bus();
    let ty = human_type();
    let mut h = Humans::new(Path::new("/nonexistent"));
    // 0.7 m short of the shut left exit, never timed
    h.people = vec![rider(
        &ty,
        1,
        Task::InBusToExit,
        6,
        DVec3::new(-0.4, 2.0, 0.4),
    )];
    if let State::Pax(x) = &mut h.people[0].state {
        x.pt = Some(0);
        x.pt_target = Some(0);
        x.door = Some(0);
        x.short = true;
        x.timer = 0.0;
    }
    let at_stops: HashMap<BusId, BusAtStops> = [(
        bus.id,
        BusAtStops {
            next: Some(42),
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    exit_step(&mut h, 0, std::slice::from_ref(&bus), &at_stops);
    let x = pax_of(&h, 0);
    assert_eq!(
        (x.pt_target, x.door),
        (Some(3), Some(1)),
        "to the open exit"
    );
    assert_eq!(x.st, 5, "walking again");
}
