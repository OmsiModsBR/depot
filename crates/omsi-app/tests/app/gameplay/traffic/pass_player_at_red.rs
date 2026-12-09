//! A car behind the player's bus that waits at a red light, or gives way at a junction, stays
//! behind it: the bus is not an obstacle standing for good (a parked car, a bus at its stop)
//! that the car may go round on the oncoming side.

use super::junction_scenarios::*;
use glam::DVec3;
use omsi_sim::traffic::TrafficLightController;
use openomsi_game::testing::traffic::PlayerBox;

/// The bus (12 m) standing with its front `back` metres before the northbound line, `light`:
/// red there for the whole run. Whether the car behind it ever set out to pass it.
fn tries_to_pass(back: f64, light: bool) -> bool {
    let layout = Layout {
        junction_light: [light.then_some((0, 0)), None, None, None],
        ..Default::default()
    };
    let program = TrafficLightController::new(vec![vec![(0, 300.0)]], 300.0);
    let mut w = World::new(layout, vec![program]);
    let bus: PlayerBox = (
        DVec3::new(1.75, -6.0 - back - 6.0, 0.0),
        0.0,
        6.0,
        1.25,
        0.0,
    );
    let id = w.car(w.x.approach[NORTH], 5.0, 8.0, 11, false);
    for _ in 0..(60.0 / DT) as usize {
        w.t.tick(DT, Some(bus));
        let c = w.of(id);
        // (a pass that is set out on, or one whose pull-out was tried and put off)
        if c.passing.is_some() || c.pass_retry > 0.0 || c.state.lateral.abs() > 0.3 {
            return true;
        }
    }
    false
}

#[test]
fn a_car_does_not_pass_the_players_bus_waiting_at_a_light_or_a_junction() {
    for light in [true, false] {
        for back in [1.0, 6.0, 12.0] {
            assert!(
                !tries_to_pass(back, light),
                "the bus {back} m before the line (light {light}): the car set out to pass it"
            );
        }
    }
}
