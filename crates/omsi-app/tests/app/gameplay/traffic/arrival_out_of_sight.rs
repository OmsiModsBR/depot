//! A lane's new car never pops up where the player sees it: it comes onto the road back up
//! the way the traffic comes, at the first place nobody sees, or waits while the road back
//! to the network's start is in sight all the way.

use glam::DVec3;
use omsi_sim::traffic::{Lane, LaneBuilder, LaneKind, Network};
use openomsi_game::testing::traffic_density::*;

/// A straight lane along x from `x0` to `x1` (z 0).
fn along_x(x0: f64, x1: f64) -> Lane {
    let mut lane = LaneBuilder::polyline(
        vec![DVec3::new(x0, 0.0, 0.0), DVec3::new(x1, 0.0, 0.0)],
        LaneKind::Street,
        3.0,
    );
    lane.speed_limit_kmh = 50.0;
    lane
}

/// One road along x in three lanes, 0..200, 200..400, 400..600, linked end to start.
fn road() -> Network {
    let mut net = Network {
        lanes: vec![
            along_x(0.0, 200.0),
            along_x(200.0, 400.0),
            along_x(400.0, 600.0),
        ],
        ..Default::default()
    };
    net.link(1.5);
    net
}

fn everywhere(_: DVec3) -> bool {
    true
}

#[test]
fn a_car_due_out_of_sight_comes_where_it_is_due() {
    let net = road();
    let spot = arrival_spot(&net, 2, 1.0, everywhere, |_| false, 7);
    assert_eq!(spot, ArrivalSpot::Road(2, 1.0));
}

#[test]
fn a_car_due_in_sight_comes_from_back_up_the_road_where_nobody_sees() {
    let net = road();
    // the player sees x 250..700 (the arrival due at x 401, just ahead of the bus)
    let seen = |p: DVec3| p.x > 250.0;
    let ArrivalSpot::Road(lane, s) = arrival_spot(&net, 2, 1.0, everywhere, seen, 7) else {
        panic!("no place found");
    };
    let p = net.lanes[lane].at(s).0;
    assert!(!seen(p), "it came at x {:.0}, in sight", p.x);
    assert!(
        p.x > 225.0,
        "it went much further back than it had to: x {:.0}",
        p.x
    );
    assert_eq!(lane, 1, "it is on the lane before");
}

#[test]
fn a_car_due_in_sight_whose_way_back_leaves_the_range_comes_asleep() {
    let net = road();
    // everything within range is in sight; the range ends at x 300
    let in_range = |p: DVec3| p.x > 300.0;
    let spot = arrival_spot(&net, 2, 1.0, in_range, |_| true, 7);
    let ArrivalSpot::Asleep(lane, s) = spot else {
        panic!("expected a car asleep, got {spot:?}");
    };
    assert!(net.lanes[lane].at(s).0.x <= 300.0);
}

#[test]
fn a_car_waits_while_the_road_back_to_the_network_start_is_in_sight() {
    let net = road();
    let spot = arrival_spot(&net, 2, 1.0, everywhere, |_| true, 7);
    assert_eq!(spot, ArrivalSpot::Nowhere);
}

#[test]
fn the_start_of_the_network_is_a_place_too_when_nobody_sees_it() {
    let net = road();
    // only the very start of the road is hidden (behind a building, say)
    let seen = |p: DVec3| p.x > 5.0;
    let ArrivalSpot::Road(lane, s) = arrival_spot(&net, 2, 1.0, everywhere, seen, 7) else {
        panic!("no place found");
    };
    assert_eq!(lane, 0);
    assert!(net.lanes[0].at(s).0.x <= 5.0);
}

#[test]
fn a_car_does_not_come_from_a_lane_closed_to_cars() {
    let mut net = road();
    net.lanes[1].no_cars = true;
    let spot = arrival_spot(&net, 2, 1.0, everywhere, |p| p.x > 250.0, 7);
    assert_eq!(spot, ArrivalSpot::Nowhere);
}

#[test]
fn the_search_back_up_the_road_has_an_end() {
    // 1.6 km of road in sight, 20 m lanes: the search stops before the start
    let mut net = Network {
        lanes: (0..80)
            .map(|k| along_x(k as f64 * 20.0, (k + 1) as f64 * 20.0))
            .collect(),
        ..Default::default()
    };
    net.link(1.5);
    let looked = std::cell::Cell::new(f64::MAX);
    let seen = |p: DVec3| {
        looked.set(looked.get().min(p.x));
        true
    };
    assert_eq!(
        arrival_spot(&net, 79, 1.0, everywhere, seen, 7),
        ArrivalSpot::Nowhere
    );
    let back = 1581.0 - looked.get();
    assert!(
        (ARRIVAL_SEARCH as f64 - 1.0..=ARRIVAL_SEARCH as f64 + 1.0).contains(&back),
        "it looked {back:.0} m back"
    );
}

/// A camera at the origin looking along x with a vertical view of `fov_deg`.
fn viewer(fov_deg: f64) -> openomsi_game::testing::traffic::Viewer {
    let tan_y = (fov_deg * 0.5).to_radians().tan();
    openomsi_game::testing::traffic::Viewer {
        pos: DVec3::ZERO,
        forward: DVec3::X,
        tan_x: tan_y * 16.0 / 9.0,
        tan_y,
        range: 900.0,
        min_size: 0.0,
        max_dist: 0.0,
        fov: fov_deg.to_radians(),
    }
}

#[test]
fn a_car_far_down_a_straight_road_is_only_a_few_pixels() {
    let v = viewer(60.0);
    // a car's front, 2 m, on a 1080-line picture: about 4.7 pixels at 400 m
    assert!(v.tiny(400.0, 2.0));
    // at 250 m it is 7.5 pixels: a car may not appear there
    assert!(!v.tiny(250.0, 2.0));
}

#[test]
fn zoomed_in_a_far_car_is_no_longer_tiny() {
    assert!(!viewer(20.0).tiny(400.0, 2.0));
}
