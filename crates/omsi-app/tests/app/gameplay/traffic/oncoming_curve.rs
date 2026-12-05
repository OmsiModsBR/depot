//! A car on the far lane of a bend does not brake for the player's vehicle coming the other
//! way: the player's box is looked for ahead of it along its heading (where it will be in a
//! second and a half, for a car whose way crosses its own), and in a bend that straight line
//! runs over the oncoming lane.

use super::junction_scenarios::{traffic_over, Crossroads, Layout, World};
use glam::DVec3;
use omsi_sim::traffic::{LaneBuilder, LaneKind, Network};
use openomsi_game::testing::traffic::PlayerBox;

/// The bend's centre and the radius of the player's lane (a right-hand bend for the player);
/// the car's lane runs the other way 3.5 m further out.
const CENTRE: (f64, f64) = (60.0, 0.0);
const R_PLAYER: f64 = 60.0;
const R_CAR: f64 = 63.5;
/// The angle of the bend (rad).
const BEND: f64 = 2.5;

fn on_circle(r: f64, a: f64) -> DVec3 {
    DVec3::new(CENTRE.0 - r * a.cos(), CENTRE.1 + r * a.sin(), 0.0)
}

fn bend() -> Network {
    let points: Vec<DVec3> = (0..=200)
        .map(|k| on_circle(R_CAR, BEND * (1.0 - k as f64 / 200.0)))
        .collect();
    let mut lane = LaneBuilder::polyline(points, LaneKind::Street, 3.0);
    lane.speed_limit_kmh = 50.0;
    let mut net = Network {
        lanes: vec![lane],
        ..Default::default()
    };
    net.link(1.5);
    net
}

/// The player's bus `s` metres into the bend, at `speed` m/s.
fn player_at(s: f64, speed: f32) -> PlayerBox {
    let a = s / R_PLAYER;
    (on_circle(R_PLAYER, a), a.to_degrees(), 6.0, 1.25, speed)
}

/// The hardest the car brakes while the player's bus comes round the bend towards it at
/// `speed`, until the two are level.
fn hardest_braking(speed: f32, with_player: bool) -> f32 {
    let mut w = World {
        t: traffic_over(bend(), Vec::new()),
        x: Crossroads::new(Layout::default()),
    };
    let id = w.car(0, 40.0, 11.5, 7, false);
    let mut s = 20.0;
    let mut worst = 0.0f32;
    for _ in 0..90 {
        s += speed as f64 * super::junction_scenarios::DT as f64;
        w.t.tick(
            super::junction_scenarios::DT,
            with_player.then(|| player_at(s, speed)),
        );
        let car = w.of(id);
        let apart = (car.vehicle.position - player_at(s, speed).0).length();
        if apart < 15.0 {
            break;
        }
        worst = worst.min(car.state.acc);
    }
    worst
}

#[test]
fn a_car_in_a_bend_does_not_brake_for_the_player_coming_the_other_way() {
    for speed in [12.0, 17.0, 22.0] {
        let alone = hardest_braking(speed, false);
        let a = hardest_braking(speed, true);
        assert!(
            a > alone - 0.3,
            "at {speed} m/s the car braked at {a:.2} m/s² (without the bus {alone:.2})"
        );
    }
}
