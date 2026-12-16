//! The AI drivers and the signals of the player's vehicle: the indicator before a lane change
//! and at a junction without lights, and a flash of the high beam from behind or at a driver
//! who waits. The rules alone first, then whole scenarios stepped with `Traffic::tick` on a
//! straight road of the tests' own (one or two lanes going north) and on the synthetic
//! crossroads of `junction_scenarios`. Every scenario has its control: the same frames
//! without the signal, where the drivers do what they did before.

use super::junction_scenarios::*;
use glam::DVec3;
use omsi_sim::traffic::{LaneBuilder, LaneKey, LaneKind, Network};
use openomsi_game::testing::traffic::*;

/// Lanes of the road, west to east: the left lane at x = 0, the kerb lane at x = 3.5.
const LEFT: usize = 0;
const KERB: usize = 1;
const LANE_GAP: f64 = 3.5;
const ROAD_LEN: f64 = 900.0;

/// A straight road going north from y = 0 with `lanes` lanes side by side, all of one spline.
fn road(lanes: usize) -> World {
    let lanes = (0..lanes)
        .map(|k| {
            let x = LANE_GAP * k as f64;
            let points = (0..=(ROAD_LEN / 10.0) as usize)
                .map(|i| DVec3::new(x, i as f64 * 10.0, 0.0))
                .collect();
            let mut lane = LaneBuilder::polyline(points, LaneKind::Street, 3.0);
            lane.speed_limit_kmh = 50.0;
            lane.key = Some(LaneKey {
                tile: (0, 0),
                id: 500,
                path: k as u16,
            });
            lane.source = 1;
            lane.offset = (LANE_GAP * k as f64) as f32;
            lane
        })
        .collect();
    let mut net = Network {
        lanes,
        ..Default::default()
    };
    net.link(1.5);
    World {
        t: traffic_over(net, Vec::new()),
        x: Crossroads::new(Layout::default()),
    }
}

/// The player's bus (12 m long, 2.5 m wide) heading north with its middle at (`x`, `y`).
fn bus(x: f64, y: f64, speed: f32) -> PlayerBox {
    (DVec3::new(x, y, 0.0), 0.0, 6.0, 1.25, speed)
}

fn x_of(lane: usize) -> f64 {
    LANE_GAP * lane as f64
}

fn describe(w: &World, id: u64) -> String {
    let c = w.of(id);
    format!(
        "car {id} lane {} s {:.1} speed {:.2} change {:?} yielding {} why {:?}",
        c.state.lane,
        c.state.s,
        c.state.speed,
        c.state.change.map(|c| (c.to, c.t)),
        c.yielding,
        c.why
    )
}

/// The high beam on for a third of a second and off again, with the bus at `at`.
fn flash(w: &mut World, at: PlayerBox) {
    w.t.signals.high_beam = true;
    for _ in 0..10 {
        w.t.tick(DT, Some(at));
    }
    w.t.signals.high_beam = false;
}

#[test]
fn a_short_pulse_of_the_high_beam_is_a_flash_and_the_high_beam_left_on_is_not() {
    let mut watch = FlashWatch::default();
    let mut flashes = 0;
    // dark, a third of a second of light, dark
    for k in 0..60 {
        flashes += watch.step((20..30).contains(&k), DT) as u32;
    }
    assert_eq!(flashes, 1);
    // switched on for five seconds, then off: the high beam, no flash
    for k in 0..300 {
        flashes += watch.step(k < 150, DT) as u32;
    }
    assert_eq!(flashes, 1);
    // two pulses: two flashes
    for k in 0..90 {
        flashes += watch.step((10..20).contains(&k) || (40..50).contains(&k), DT) as u32;
    }
    assert_eq!(flashes, 3);
}

#[test]
fn an_indicator_is_acted_on_once_noticed_and_for_a_limited_time() {
    let mut side = SideSignal::default();
    assert!(!side.asks());
    side.step(true, false, 0.2);
    assert!(!side.asks(), "not noticed yet");
    side.step(true, false, 0.4);
    assert!(side.asks());
    // the lamp's dark half does not end it
    side.step(false, false, 0.5);
    assert!(side.asks());
    // drivers hold back for it for `COURTESY_MAX` seconds in all, then no more ...
    for _ in 0..(COURTESY_MAX / 0.5) as usize + 1 {
        side.step(true, true, 0.5);
    }
    assert!(!side.asks(), "used up after {:.1} s", side.spent);
    // ... until it has been off
    for _ in 0..4 {
        side.step(false, false, 0.5);
    }
    side.step(true, false, 0.6);
    assert!(side.asks());
    // on for long with nobody holding back for it: still good
    for _ in 0..100 {
        side.step(true, false, 0.5);
    }
    assert!(side.asks());
}

#[test]
fn only_a_driver_behind_who_can_fall_back_gently_makes_room() {
    let wish = LaneWish {
        from: LEFT,
        to: KERB,
        s_to: 100.0,
        side: Side::Right,
        half_len: 6.0,
        speed: 10.0,
    };
    // behind the bus, as fast as it: the gap from his front to its rear
    assert_eq!(lane_courtesy_gap(20.0, 2.0, 10.0, &wish), Some(12.0));
    // beside its rear half: no gap yet, he falls back
    assert_eq!(lane_courtesy_gap(5.0, 2.0, 10.0, &wish), Some(0.0));
    // level with its front half, or ahead: he drives on
    assert_eq!(lane_courtesy_gap(1.5, 2.0, 10.0, &wish), None);
    assert_eq!(lane_courtesy_gap(-10.0, 2.0, 10.0, &wish), None);
    // far behind: not yet
    assert_eq!(lane_courtesy_gap(80.0, 2.0, 10.0, &wish), None);
    // coming up much faster than he could slow down for gently: he drives on
    assert_eq!(lane_courtesy_gap(13.0, 2.0, 20.0, &wish), None);
    assert!(lane_courtesy_gap(40.0, 2.0, 20.0, &wish).is_some());
}

#[test]
fn moving_over_needs_room_before_and_behind_a_vehicle_the_ai_does_not_drive() {
    // a bus 12 m long at 12 m/s; the car (2.2 m to each bumper) at the same speed
    let clear = |ahead: f32| merge_clear_of(ahead, 6.0, 12.0, 2.2, 2.2, 12.0);
    assert!(!clear(0.0), "beside it");
    assert!(!clear(9.0), "its rear a metre ahead");
    assert!(clear(11.0));
    // in front of it: the bus keeps its time gap
    assert!(!clear(-15.0));
    assert!(clear(-21.0));
    // slower than the bus behind: more room still
    assert!(!merge_clear_of(-21.0, 6.0, 12.0, 2.2, 2.2, 6.0));
}

#[test]
fn the_lane_the_player_indicates_towards_is_the_one_beside_going_the_same_way() {
    let w = road(2);
    let on_left = bus(x_of(LEFT), 100.0, 10.0);
    let wish = lane_wish(&w.t.net, &on_left, Side::Right).expect("a lane to the right");
    assert_eq!((wish.from, wish.to, wish.side), (LEFT, KERB, Side::Right));
    assert!((wish.s_to - 100.0).abs() < 0.5, "{wish:?}");
    assert_eq!(
        lane_wish(&w.t.net, &on_left, Side::Left),
        None,
        "no lane to the left"
    );
    let on_kerb = bus(x_of(KERB), 100.0, 10.0);
    assert_eq!(
        lane_wish(&w.t.net, &on_kerb, Side::Left).map(|w| w.to),
        Some(LEFT)
    );
    assert_eq!(lane_wish(&w.t.net, &on_kerb, Side::Right), None);
    // reversing, or off the road: none
    assert_eq!(
        lane_wish(&w.t.net, &bus(x_of(LEFT), 100.0, -2.0), Side::Right),
        None
    );
    assert_eq!(
        lane_wish(&w.t.net, &bus(40.0, 100.0, 10.0), Side::Right),
        None
    );
}

/// The bus drives at 10 m/s on the left lane; a car comes up on the kerb lane, its front
/// `behind` metres behind the bus's rear, a little faster than the bus. `indicator`: what the
/// bus shows. Returns the gap from the car's front to the bus's rear every frame of `secs`
/// seconds (negative: the car is beside the bus or past its rear).
fn gaps_beside(behind: f32, indicator: u8, secs: f32) -> (Vec<f32>, World, u64) {
    let mut w = road(2);
    let v_bus = 10.0f32;
    let mut y = 150.0f64;
    let front = w.of_type_front();
    let id = w.car(KERB, y as f32 - 6.0 - behind - front, 11.0, 11, false);
    let mut gaps = Vec::new();
    for _ in 0..(secs / DT) as usize {
        y += (v_bus * DT) as f64;
        w.t.player_blinker = indicator;
        w.t.tick(DT, Some(bus(x_of(LEFT), y, v_bus)));
        let c = w.of(id);
        assert!(
            c.state.acc >= -LANE_COURTESY_DECEL - 0.2,
            "it braked at {:.1} m/s²",
            c.state.acc
        );
        gaps.push(y as f32 - 6.0 - (c.state.s + c.state.front));
    }
    (gaps, w, id)
}

trait Front {
    fn of_type_front(&self) -> f32;
}

impl Front for World {
    /// From a test car's origin to its front bumper (m).
    fn of_type_front(&self) -> f32 {
        extents(&car_type(), 4.5).0
    }
}

#[test]
fn a_car_behind_on_the_lane_beside_makes_room_when_the_player_indicates() {
    // without the indicator the car draws level with the bus and passes it
    let (gaps, w, id) = gaps_beside(10.0, 0, 14.0);
    assert!(
        gaps.last().unwrap() < &-2.0,
        "control: the car did not come up beside the bus: {:.1} m, {}",
        gaps.last().unwrap(),
        describe(&w, id)
    );
    // with it, the car falls back to a following distance and stays there
    let (gaps, w, id) = gaps_beside(10.0, 2, 14.0);
    let (least, last) = (
        gaps.iter().copied().fold(f32::MAX, f32::min),
        *gaps.last().unwrap(),
    );
    assert!(least > 8.0, "it came as close as {least:.1} m");
    assert!(
        last > 12.0,
        "it opened the gap only to {last:.1} m: {}",
        describe(&w, id)
    );
    // gently: never harder than the courtesy's braking (and a little for the frame's step)
    assert!(w.of(id).state.speed > 6.0, "{}", describe(&w, id));
}

#[test]
fn a_car_beside_the_players_rear_half_falls_back_without_braking_hard() {
    // its front five metres past the bus's rear: beside the rear half
    let mut w = road(2);
    let (v_bus, mut y) = (10.0f32, 150.0f64);
    let front = w.of_type_front();
    let id = w.car(KERB, y as f32 - 1.0 - front, 10.0, 11, false);
    let mut hardest = 0.0f32;
    let mut gap = 0.0;
    for _ in 0..(12.0 / DT) as usize {
        y += (v_bus * DT) as f64;
        w.t.player_blinker = 2;
        w.t.tick(DT, Some(bus(x_of(LEFT), y, v_bus)));
        let c = w.of(id);
        hardest = hardest.min(c.state.acc);
        gap = y as f32 - 6.0 - (c.state.s + c.state.front);
    }
    assert!(gap > 5.0, "it did not fall back: {gap:.1} m");
    assert!(
        hardest >= -LANE_COURTESY_DECEL - 0.2,
        "it braked at {hardest:.1} m/s²"
    );
}

#[test]
fn a_car_level_with_the_players_front_half_drives_on() {
    for indicator in [0, 2] {
        let mut w = road(2);
        let (v_bus, mut y) = (10.0f32, 150.0f64);
        // its origin three metres ahead of the bus's middle
        let id = w.car(KERB, y as f32 + 3.0, 11.0, 11, false);
        let mut least = f32::MAX;
        for _ in 0..(6.0 / DT) as usize {
            y += (v_bus * DT) as f64;
            w.t.player_blinker = indicator;
            w.t.tick(DT, Some(bus(x_of(LEFT), y, v_bus)));
            least = least.min(w.of(id).state.speed);
        }
        assert!(
            least >= 10.9,
            "indicator {indicator}: it slowed to {least:.1} m/s"
        );
        assert!(w.of(id).state.s > y as f32 + 6.0, "{}", describe(&w, id));
    }
}

#[test]
fn the_room_for_a_lane_change_is_not_kept_for_good() {
    // the bus indicates and never moves over: the car holds back, then drives on and passes
    let (gaps, w, id) = gaps_beside(10.0, 2, 40.0);
    let held = gaps[(10.0 / DT) as usize];
    assert!(held > 11.0, "it did not hold back first: {held:.1} m");
    assert!(
        *gaps.last().unwrap() < -2.0,
        "it still holds back after 40 s: {:.1} m, {}",
        gaps.last().unwrap(),
        describe(&w, id)
    );
}

/// A car on the left lane, the kerb lane free: it moves back to the kerb lane. With the bus
/// driving beside it on the kerb lane (`beside`: its middle that far ahead of the car's
/// origin, at the car's own speed) it must not. Whether it began to move over within 12 s.
fn moves_to_the_kerb_lane(beside: Option<f32>) -> bool {
    let mut w = road(2);
    let id = w.car(LEFT, 100.0, 12.0, 11, false);
    for _ in 0..(12.0 / DT) as usize {
        let c = w.of(id);
        let player = beside.map(|d| bus(x_of(KERB), (c.state.s + d) as f64, c.state.speed));
        w.t.tick(DT, player);
        if w.of(id).state.change.is_some() || w.of(id).state.lane == KERB {
            return true;
        }
    }
    false
}

#[test]
fn a_car_does_not_move_over_into_the_players_vehicle_driving_beside_it() {
    assert!(moves_to_the_kerb_lane(None), "control: the car keeps right");
    for d in [-12.0, -4.0, 0.0, 4.0, 9.0] {
        assert!(
            !moves_to_the_kerb_lane(Some(d)),
            "the bus {d} m ahead on the kerb lane: the car moved over into it"
        );
    }
    // well ahead of the bus, or well behind it, there is room
    assert!(moves_to_the_kerb_lane(Some(-40.0)));
    assert!(moves_to_the_kerb_lane(Some(40.0)));
}

/// The bus stands before the northbound line of the crossroads (no lights), its front 4 m
/// before it; a car comes from the east, from the bus's right: the car has the right of way.
/// Runs `secs` seconds with the bus showing `indicator`; the lowest speed the car had before
/// the junction, and whether it is through at the end.
fn westbound_past_the_waiting_bus(indicator: u8, secs: f32) -> (f32, bool, World, u64) {
    let mut w = World::new(Layout::default(), Vec::new());
    let at = (DVec3::new(1.75, -6.0 - 4.0 - 6.0, 0.0), 0.0, 6.0, 1.25, 0.0);
    let id = w.car(w.x.approach[WEST], 40.0, 10.0, 11, false);
    let route = vec![
        w.x.approach[WEST],
        w.x.junction[WEST],
        w.x.exit[WEST],
        w.x.beyond[WEST],
    ];
    w.route(id, route);
    let mut least = f32::MAX;
    for _ in 0..(secs / DT) as usize {
        w.t.player_blinker = indicator;
        w.t.tick(DT, Some(at));
        if !w.through(id) && !w.in_junction(id) {
            least = least.min(w.of(id).state.speed);
        }
    }
    let through = w.through(id);
    (least, through, w, id)
}

#[test]
fn a_car_with_the_right_of_way_lets_the_indicating_player_out_at_a_junction() {
    // no indicator: the car drives through
    let (least, through, w, id) = westbound_past_the_waiting_bus(0, 12.0);
    assert!(
        through && least > 5.0,
        "control: it slowed to {least:.1} m/s: {}",
        describe(&w, id)
    );
    // indicating: it stops at its line and waits
    let (least, through, w, id) = westbound_past_the_waiting_bus(1, 12.0);
    assert!(
        !through && least < 0.3,
        "it did not wait (slowest {least:.1} m/s): {}",
        describe(&w, id)
    );
    // ... but not for good: the bus never goes, the car does
    let (_, through, w, id) = westbound_past_the_waiting_bus(1, 40.0);
    assert!(through, "it waits for good: {}", describe(&w, id));
}

#[test]
fn a_light_says_who_goes_not_the_players_indicator() {
    use omsi_sim::traffic::TrafficLightController;
    // the car's light is green for the whole run
    let mut lights = [None; 4];
    lights[WEST] = Some((0, 0));
    let layout = Layout {
        junction_light: lights,
        ..Default::default()
    };
    let program = TrafficLightController::new(vec![vec![(6, 10_000.0)]], 10_000.0);
    let mut w = World::new(layout, vec![program]);
    let at = (DVec3::new(1.75, -16.0, 0.0), 0.0, 6.0, 1.25, 0.0);
    let id = w.car(w.x.approach[WEST], 40.0, 10.0, 11, false);
    let mut least = f32::MAX;
    for _ in 0..(12.0 / DT) as usize {
        w.t.player_blinker = 1;
        w.t.tick(DT, Some(at));
        if !w.through(id) && !w.in_junction(id) {
            least = least.min(w.of(id).state.speed);
        }
    }
    assert!(
        w.through(id) && least > 5.0,
        "it slowed to {least:.1} m/s at its green light: {}",
        describe(&w, id)
    );
}

/// The bus follows a car on the kerb lane of a road with `lanes` lanes, both at the car's
/// own cruising speed, 25 m between them; after 10 s it flashes (`flashes`). The car's lane
/// and the fastest it drove in the 10 s after, and its cruising speed before.
fn flashed_from_behind(lanes: usize, flashes: bool) -> (usize, f32, f32, World, u64) {
    let mut w = road(lanes);
    let kerb = lanes - 1;
    let id = w.car(kerb, 120.0, 12.0, 11, false);
    let behind = |w: &World| {
        let c = w.of(id);
        bus(
            x_of(kerb),
            (c.state.s - c.state.rear - 25.0 - 6.0) as f64,
            c.state.speed,
        )
    };
    for _ in 0..(10.0 / DT) as usize {
        let p = behind(&w);
        w.t.tick(DT, Some(p));
    }
    let cruising = w.of(id).state.speed;
    if flashes {
        let p = behind(&w);
        flash(&mut w, p);
    }
    let mut fastest = 0.0f32;
    for _ in 0..(10.0 / DT) as usize {
        let p = behind(&w);
        w.t.tick(DT, Some(p));
        fastest = fastest.max(w.of(id).state.speed);
    }
    let c = w.of(id);
    let lane = c.state.change.map(|c| c.to).unwrap_or(c.state.lane);
    (lane, fastest, cruising, w, id)
}

#[test]
fn a_car_flashed_at_from_behind_moves_over_to_the_lane_beside() {
    let (lane, _, _, w, id) = flashed_from_behind(2, false);
    assert_eq!(lane, KERB, "control: {}", describe(&w, id));
    let (lane, _, _, w, id) = flashed_from_behind(2, true);
    assert_eq!(w.t.signals.flashes, 1);
    assert_eq!(lane, LEFT, "it kept its lane: {}", describe(&w, id));
}

/// A flash waves on the drivers who hold back for the player, and nobody else: the car that
/// just drives ahead of the bus is asked to let it by, but is not told to go before it.
#[test]
fn a_flash_does_not_wave_on_a_car_that_does_not_wait_for_the_player() {
    let mut w = road(1);
    let id = w.car(0, 120.0, 12.0, 11, false);
    let behind = |w: &World| {
        let c = w.of(id);
        bus(
            x_of(0),
            (c.state.s - c.state.rear - 25.0 - 6.0) as f64,
            c.state.speed,
        )
    };
    for _ in 0..(3.0 / DT) as usize {
        let p = behind(&w);
        w.t.tick(DT, Some(p));
    }
    let p = behind(&w);
    flash(&mut w, p);
    let p = behind(&w);
    w.t.tick(DT, Some(p));
    let seen =
        w.t.signals
            .cars
            .get(&id)
            .expect("the flash was meant for it");
    assert!(seen.hurry_until > w.t.time, "{seen:?}");
    assert!(!w.t.signals.waved(id, w.t.time), "{seen:?}");
}

#[test]
fn a_car_flashed_at_from_behind_with_no_lane_beside_drives_faster_for_a_while() {
    let (_, fastest, cruising, w, id) = flashed_from_behind(1, false);
    assert!(
        fastest < cruising + 0.3,
        "control: {cruising:.1} to {fastest:.1} m/s: {}",
        describe(&w, id)
    );
    let (_, fastest, cruising, mut w, id) = flashed_from_behind(1, true);
    assert!(
        fastest > cruising * 1.1,
        "it drove no faster: {cruising:.1} to {fastest:.1} m/s: {}",
        describe(&w, id)
    );
    // (10 s after the flash; the hurry lasts `FLASH_HURRY_SECS`) ... and then as before
    for _ in 0..(12.0 / DT) as usize {
        let c = w.of(id);
        let p = bus(0.0, (c.state.s - c.state.rear - 31.0) as f64, c.state.speed);
        w.t.tick(DT, Some(p));
    }
    let now = w.of(id).state.speed;
    assert!(
        (now - cruising).abs() < 0.4,
        "it cruised at {cruising:.1} m/s, now {now:.1}: {}",
        describe(&w, id)
    );
}

/// A car comes from the west, the bus from the south (from the car's right: the bus has the
/// right of way), creeping at `bus_speed` with its front 2 m before its line for the whole
/// run. Whether the car is through the junction after 14 s; the bus flashes after 5 s when
/// `flashes`.
fn eastbound_before_the_creeping_bus(bus_speed: f32, flashes: bool) -> (bool, World, u64) {
    let mut w = World::new(Layout::default(), Vec::new());
    let at = (
        DVec3::new(1.75, -6.0 - 2.0 - 6.0, 0.0),
        0.0,
        6.0,
        1.25,
        bus_speed,
    );
    let id = w.car(w.x.approach[EAST], 60.0, 8.0, 11, false);
    let route = vec![
        w.x.approach[EAST],
        w.x.junction[EAST],
        w.x.exit[EAST],
        w.x.beyond[EAST],
    ];
    w.route(id, route);
    for _ in 0..(5.0 / DT) as usize {
        w.t.tick(DT, Some(at));
    }
    if flashes {
        flash(&mut w, at);
    }
    for _ in 0..(9.0 / DT) as usize {
        w.t.tick(DT, Some(at));
    }
    (w.through(id), w, id)
}

#[test]
fn a_car_waiting_for_the_player_at_a_junction_goes_when_the_player_flashes() {
    let (through, w, id) = eastbound_before_the_creeping_bus(2.0, false);
    assert!(!through, "control: it did not wait: {}", describe(&w, id));
    let (through, w, id) = eastbound_before_the_creeping_bus(2.0, true);
    assert!(
        through,
        "it still waits after the flash: {}",
        describe(&w, id)
    );
}

#[test]
fn a_flash_from_a_player_coming_at_speed_does_not_call_a_car_out_in_front_of_it() {
    let (through, w, id) = eastbound_before_the_creeping_bus(8.0, true);
    assert!(!through, "it pulled out: {}", describe(&w, id));
}

/// The bus comes from the south at 8 m/s, a car from the west at 10 m/s (the bus comes from
/// its right and has the right of way), both about four seconds from the junction: the car
/// gives way by the rules, braking gently, not at the last moment for the bus's body.
#[test]
fn a_car_at_speed_gives_way_to_the_player_coming_from_its_right() {
    let mut w = World::new(Layout::default(), Vec::new());
    let id = w.car(w.x.approach[EAST], 55.0, 10.0, 11, false);
    let route = vec![
        w.x.approach[EAST],
        w.x.junction[EAST],
        w.x.exit[EAST],
        w.x.beyond[EAST],
    ];
    w.route(id, route);
    let (v_bus, mut y) = (8.0f32, -6.0 - 30.0 - 6.0f64);
    let mut hardest = 0.0f32;
    let mut in_first = false;
    for _ in 0..(12.0 / DT) as usize {
        y += (v_bus * DT) as f64;
        w.t.tick(DT, Some((DVec3::new(1.75, y, 0.0), 0.0, 6.0, 1.25, v_bus)));
        // the bus's rear is past the car's lane (y = -1.75, and the car's half width)
        let bus_through = y - 6.0 > 0.0;
        in_first |= !bus_through && (w.in_junction(id) || w.through(id));
        if !w.through(id) {
            hardest = hardest.min(w.of(id).state.acc);
        }
    }
    assert!(
        !in_first,
        "it drove in before the bus: {}",
        describe(&w, id)
    );
    assert!(hardest > -3.5, "it braked at {hardest:.1} m/s²");
    assert!(w.through(id), "it never went: {}", describe(&w, id));
}
