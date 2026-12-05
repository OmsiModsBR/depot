//! A bus pulling sideways into a bay (`AiState::lateral_target`) moves there smoothly on the
//! OMSI Classic body: its front axle runs on the way a few metres ahead of the origin, and
//! that stretch of the way must not jump when the S-curve into the bay begins.

use glam::DVec3;
use omsi_sim::testing::ai::*;
use omsi_sim::traffic::{AiState, LaneBuilder, LaneKind, Network};

fn road() -> Network {
    let lane = LaneBuilder::arc(DVec3::ZERO, 0.0, 400.0, 0.0, 0.0, LaneKind::Street, 3.0);
    let mut net = Network {
        lanes: vec![lane],
        ..Default::default()
    };
    net.link(1.5);
    net
}

/// The largest sideways move of the origin and turn of the heading in one frame while the
/// bus at `speed` is given the lateral targets `toggles` (frame, metres to the right).
fn worst_frame(speed: f32, toggles: &[(usize, f32)]) -> (f64, f64) {
    let net = road();
    let def = crate::support::vehicles::v1_solo_4x2().remove(0);
    let mut st = AiState::new(0, 20.0, 1);
    st.speed = speed;
    st.max_speed_kmh = speed * 3.6;
    st.desire = 1.0;
    let mut body = AiClassic::new(&def);
    st.ramp_lead = AiMotion::Classic(body.clone()).way_reach();
    body.place(&|d| st.way_point(&net, d), None, None, speed);
    let dt = 1.0 / 30.0;
    let (mut x, mut h) = (body.position.x, body.heading);
    let (mut dx, mut dh) = (0.0f64, 0.0f64);
    for k in 0..(8.0 / dt) as usize {
        if let Some(&(_, to)) = toggles.iter().find(|t| t.0 == k) {
            st.lateral_target = to;
        }
        let mut keep = |_: f32| speed;
        st.drive_with(&net, dt, None, None, Some(&mut keep));
        body.step(dt, speed, &|d| st.way_point(&net, d), None, None);
        dx = dx.max((body.position.x - x).abs());
        dh = dh.max(((body.heading - h + 540.0).rem_euclid(360.0) - 180.0).abs());
        (x, h) = (body.position.x, body.heading);
    }
    // and it gets all the way over
    let last = toggles.last().map_or(0.0, |t| t.1);
    assert!(
        (st.lateral - last).abs() < 0.01,
        "lateral {} of {last}",
        st.lateral
    );
    (dx, dh)
}

#[test]
fn pulling_into_a_bay_moves_the_classic_body_without_a_jump() {
    for (bay, speed) in [(1.0, 4.0), (2.0, 6.0), (3.0, 8.0)] {
        let (dx, dh) = worst_frame(speed, &[(30, bay)]);
        // the S-curve is at least 8 m long: at 8 m/s under 6 cm and a degree a frame
        assert!(
            dx < 0.06 && dh < 1.0,
            "bay {bay} m at {speed} m/s: {dx:.3} m and {dh:.2}° in one frame"
        );
    }
}

/// The target changing again while the bus is still on its way over (a stop decided on and
/// then passed, a kerb swerve): no jump either (the way bends where the new S-curve takes
/// over, about a degree in a frame; it jumped by over 9° before).
#[test]
fn a_bay_target_changed_on_the_way_over_moves_the_body_without_a_jump() {
    let (dx, dh) = worst_frame(6.0, &[(30, 2.0), (38, 0.0), (44, 2.0), (70, 1.0)]);
    assert!(dx < 0.07 && dh < 1.5, "{dx:.3} m and {dh:.2}° in one frame");
}
