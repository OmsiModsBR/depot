//! The synthetic vehicles of the crate's tests.

use omsi_vehicle::vehicle::Coupling;
use omsi_vehicle::{Axle, Vehicle};

/// A 12 m solo bus on two axles.
pub fn bus() -> Vehicle {
    let axle = |long: f32, spring: f32, max_force: f32, driven: bool| Axle {
        long,
        max_width: 2.4,
        min_width: 1.76,
        wheel_diameter: 0.94,
        spring,
        max_force,
        damper: 20.0,
        driven,
        inertia_inv: 0.0,
        ..Default::default()
    };
    Vehicle {
        mass: 10.2,
        moment_of_inertia: [600.0, 90.0, 400.0],
        cog_height: 1.2,
        rolling_resistance: 1000.0,
        rot_pnt_long: -2.7,
        inv_min_turn_radius: 0.13,
        axles: vec![
            axle(3.238, 240.0, 90.0, false),
            axle(-2.637, 280.0, 116.0, true),
        ],
        bounding_box: Some([2.472, 11.663, 2.491, 0.0, 0.001, 1.622]),
        ..Default::default()
    }
}

/// The stock GN92's two sections: a pusher, whose front section drives no wheel;
/// `puller` drives the front section's rear axle instead.
pub fn gn92(puller: bool) -> (Vehicle, Vehicle) {
    let axle = |long: f32, max_width: f32, min_width: f32, driven: bool| Axle {
        long,
        max_width,
        min_width,
        wheel_diameter: 0.94,
        spring: 280.0,
        max_force: 116.0,
        damper: 20.0,
        driven,
        inertia_inv: 0.0,
        ..Default::default()
    };
    let front = Vehicle {
        mass: 8.0,
        moment_of_inertia: [300.0, 80.0, 300.0],
        cog_height: 1.2,
        rolling_resistance: 900.0,
        rot_pnt_long: -2.7,
        inv_min_turn_radius: 0.13,
        axles: vec![
            Axle {
                spring: 240.0,
                max_force: 90.0,
                ..axle(3.238, 2.25, 1.76, false)
            },
            axle(-2.637, 2.4, 1.2, puller),
        ],
        coupling_back: Some(Coupling {
            pos: [0.0, -4.331, 0.315],
        }),
        ..Default::default()
    };
    let rear = Vehicle {
        mass: 7.2,
        moment_of_inertia: [150.0, 40.0, 150.0],
        cog_height: 1.2,
        rolling_resistance: 500.0,
        rot_pnt_long: -0.387,
        axles: vec![axle(-0.387, 2.4, 1.2, !puller)],
        coupling_front: Some(Coupling {
            pos: [0.0, 4.169, 0.315],
        }),
        coupling_front_character: Some([52.5, -20.0, 20.0, 1.0]),
        ..Default::default()
    };
    (front, rear)
}

// ---------------------------------------------------------------------------------------
// The standard test vehicles (spec 002, `contracts/test-vehicles.md`)
//
// Synthetic, plausible for their class, copied from no mod. Each section has its `[cog]`
// 0.3-0.8 m forward of the origin, so the static share about the origin (Classic) and about
// `[cog]` (Depot) differ measurably, and its `[rot_pnt_long]` as a `.bus` file gives it:
// the turning axle's place less the `[cog]` y (the turning line is counted from `[cog]`).

/// One axle of a conformance vehicle: `spring` kN/m and `max_force` kN per wheel.
fn conformance_axle(long: f32, spring: f32, max_force: f32, driven: bool) -> Axle {
    Axle {
        long,
        max_width: 2.4,
        min_width: 1.76,
        wheel_diameter: 0.94,
        spring,
        max_force,
        damper: 20.0,
        driven,
        inertia_inv: 0.0,
        ..Default::default()
    }
}

/// A section of a conformance vehicle: its axles as `(long, driven)`, the axle the turning
/// line goes through, its `[cog]` y and the places of its couplings.
struct Section<'a> {
    mass: f32,
    cog_y: f32,
    axles: &'a [(f32, bool)],
    turning_axle: f32,
    front: Option<f32>,
    back: Option<f32>,
}

fn conformance_section(s: &Section) -> Vehicle {
    let joint = |y: f32| Coupling {
        pos: [0.0, y, 0.315],
    };
    Vehicle {
        mass: s.mass,
        moment_of_inertia: [s.mass * 40.0, s.mass * 9.0, s.mass * 40.0],
        cog: Some([0.0, s.cog_y, 1.2]),
        cog_height: 1.2,
        rolling_resistance: s.mass * 90.0,
        rot_pnt_long: s.turning_axle - s.cog_y,
        inv_min_turn_radius: 0.12,
        axles: s
            .axles
            .iter()
            .map(|&(long, driven)| conformance_axle(long, 260.0, 110.0, driven))
            .collect(),
        coupling_front: s.front.map(joint),
        coupling_back: s.back.map(joint),
        coupling_front_character: s.front.map(|_| [52.5, -20.0, 20.0, 1.0]),
        ..Default::default()
    }
}

/// V1: a 4x2 solo bus, 12 m; steered front axle, driven rear axle.
pub fn v1_solo_4x2() -> Vec<Vehicle> {
    vec![conformance_section(&Section {
        mass: 10.2,
        cog_y: 0.5,
        axles: &[(3.2, false), (-2.6, true)],
        turning_axle: -2.6,
        front: None,
        back: None,
    })]
}

/// V1 with springs and dampers as the physics calculator sets them: each side's spring gives
/// the side's share of the empty weight (about `[cog]`) a frequency of `hz`, its damper a
/// damping ratio of `zeta` (spec 008, T016).
pub fn v1_tuned(hz: f32, zeta: f32) -> Vec<Vehicle> {
    let mut defs = v1_solo_4x2();
    let def = &mut defs[0];
    let (y_f, y_r) = (def.axles[0].long, def.axles[1].long);
    let y_cog = def.cog.map_or(0.0, |c| c[1]);
    let tonnes = def.mass;
    let w2 = (2.0 * std::f32::consts::PI * hz).powi(2);
    for a in def.axles.iter_mut() {
        let other = if a.long == y_f { y_r } else { y_f };
        // the side's share in kg
        let side = 1000.0 * tonnes * (y_cog - other) / (a.long - other) / 2.0;
        a.spring = side * w2 / 1000.0;
        a.damper = 2.0 * zeta * (a.spring * 1000.0 * side).sqrt() / 1000.0;
    }
    defs
}

/// V1 with both axles of one suspension type (`achse_suspension`; `None`: no entry) and
/// calculator springs at `hz`; `[depot_design_travel]` when given (spec 008, T016).
pub fn v1_typed(
    kind: Option<omsi_vehicle::SuspensionType>,
    hz: f32,
    design_travel: Option<f32>,
) -> Vec<Vehicle> {
    let mut defs = v1_tuned(hz, 0.3);
    for a in defs[0].axles.iter_mut() {
        a.suspension = kind;
    }
    defs[0].design_travel = design_travel;
    defs
}

/// V1 with a physical inertia (`[130, 13, 128]` t m², as the physics calculator gives a 10 t
/// bus), both axles of `kind` and calculator springs at `hz` with damping ratio `zeta` (spec
/// 010).
pub fn v1_physical(kind: Option<omsi_vehicle::SuspensionType>, hz: f32, zeta: f32) -> Vec<Vehicle> {
    let mut defs = v1_tuned(hz, zeta);
    defs[0].moment_of_inertia = [130.0, 13.0, 128.0];
    for a in defs[0].axles.iter_mut() {
        a.suspension = kind;
    }
    defs
}

/// `defs` as `D-10` alone sees them: an axle without `achse_suspension` on coil springs (the
/// linear law), and the beam axles of `D-11` neutral (springs at the tyres, roll centre on the
/// road, no bar, dampers alike both ways), for the checks of `D-10`'s closed forms.
pub fn d10(mut defs: Vec<Vehicle>) -> Vec<Vehicle> {
    for d in defs.iter_mut() {
        for a in d.axles.iter_mut() {
            a.suspension
                .get_or_insert(omsi_vehicle::SuspensionType::Coil);
            a.roll.spring_track = Some(a.max_width);
            a.roll.roll_centre = Some(0.0);
            a.roll.antiroll = Some(0.0);
            a.roll.rebound_share = Some(0.5);
        }
    }
    defs
}

/// V2: a 6x2 rigid bus, 15 m; steered front axle, driven middle axle, steered tag axle.
pub fn v2_rigid_6x2() -> Vec<Vehicle> {
    vec![conformance_section(&Section {
        mass: 14.5,
        cog_y: 0.4,
        axles: &[(4.4, false), (-1.9, true), (-5.2, false)],
        turning_axle: -1.9,
        front: None,
        back: None,
    })]
}

/// V3: a 6x2 articulated bus, 18 m, a pusher: two axles in front, the driven one behind.
pub fn v3_articulated_6x2() -> Vec<Vehicle> {
    vec![
        conformance_section(&Section {
            mass: 8.5,
            cog_y: 0.5,
            axles: &[(3.4, false), (-2.6, false)],
            turning_axle: -2.6,
            front: None,
            back: Some(-4.3),
        }),
        conformance_section(&Section {
            mass: 7.5,
            cog_y: 0.4,
            axles: &[(-0.4, true)],
            turning_axle: -0.4,
            front: Some(4.2),
            back: None,
        }),
    ]
}

/// V4: a bi-articulated bus, 27 m, a puller (8x2): the front section's second axle drives.
pub fn v4_biarticulated() -> Vec<Vehicle> {
    vec![
        conformance_section(&Section {
            mass: 9.0,
            cog_y: 0.5,
            axles: &[(3.4, false), (-2.4, true)],
            turning_axle: -2.4,
            front: None,
            back: Some(-4.4),
        }),
        conformance_section(&Section {
            mass: 7.0,
            cog_y: 0.4,
            axles: &[(-0.3, false)],
            turning_axle: -0.3,
            front: Some(4.2),
            back: Some(-4.2),
        }),
        conformance_section(&Section {
            mass: 7.0,
            cog_y: 0.4,
            axles: &[(-0.3, false)],
            turning_axle: -0.3,
            front: Some(4.2),
            back: None,
        }),
    ]
}

/// V5: an articulated bus, 23 m, 8x2, a pusher: the rear section's first axle drives and
/// its fourth (last) axle steers.
pub fn v5_articulated_8x2() -> Vec<Vehicle> {
    vec![
        conformance_section(&Section {
            mass: 9.0,
            cog_y: 0.5,
            axles: &[(3.4, false), (-2.5, false)],
            turning_axle: -2.5,
            front: None,
            back: Some(-4.4),
        }),
        conformance_section(&Section {
            mass: 10.0,
            cog_y: 0.6,
            axles: &[(1.2, true), (-4.2, false)],
            turning_axle: 1.2,
            front: Some(5.6),
            back: None,
        }),
    ]
}

/// V7: a 6x2 articulated bus, 18 m, a puller: the front section's rear axle drives and the
/// rear section's axle rolls free.
pub fn v7_articulated_6x2_puller() -> Vec<Vehicle> {
    vec![
        conformance_section(&Section {
            mass: 9.5,
            cog_y: 0.3,
            axles: &[(3.3, false), (-2.5, true)],
            turning_axle: -2.5,
            front: None,
            back: Some(-4.4),
        }),
        conformance_section(&Section {
            mass: 6.5,
            cog_y: 0.6,
            axles: &[(-0.6, false)],
            turning_axle: -0.6,
            front: Some(4.0),
            back: None,
        }),
    ]
}

/// The lock (degrees) of V8's second axle: the angle that points it at the centre of a turn
/// about the rear axle at full lock, `atan((3.4 - -2.6) * 0.11)`.
pub const V8_SECOND_AXLE_LOCK: f32 = 33.42;

/// V8: a 6x2 rigid bus, 15 m, twin-steer: the two front axles steer, the rear axle drives.
/// As a `.bus` file gives it, the second axle steers by its `achse_steer_angle` (spec 004,
/// Project Depot Physics; OMSI Classic ignores the parameter and turns every axle about the
/// turning line), and the turning line is the rear axle's.
pub fn v8_rigid_6x2_twin_steer() -> Vec<Vehicle> {
    let mut defs = vec![conformance_section(&Section {
        mass: 15.0,
        cog_y: 0.6,
        axles: &[(5.2, false), (3.4, false), (-2.6, true)],
        turning_axle: -2.6,
        front: None,
        back: None,
    })];
    defs[0].inv_min_turn_radius = 0.11;
    steerable(defs, 0, 1, V8_SECOND_AXLE_LOCK, 200.0)
}

/// V9: a 4x2 minibus, 8 m: 6 t on smaller tyres (0.78 m), a narrower track and softer
/// springs, and a tighter lock than the full-size buses.
pub fn v9_minibus_4x2() -> Vec<Vehicle> {
    let mut defs = vec![conformance_section(&Section {
        mass: 6.0,
        cog_y: 0.3,
        axles: &[(2.2, false), (-2.1, true)],
        turning_axle: -2.1,
        front: None,
        back: None,
    })];
    let bus = &mut defs[0];
    // pitch and yaw inertia shrink with the square of the length: (8 / 12)² of a 12 m bus's
    bus.moment_of_inertia = [bus.mass * 18.0, bus.mass * 6.0, bus.mass * 18.0];
    bus.cog = Some([0.0, 0.3, 1.0]);
    bus.cog_height = 1.0;
    bus.inv_min_turn_radius = 0.15;
    for axle in &mut bus.axles {
        axle.max_width = 2.1;
        axle.min_width = 1.5;
        axle.wheel_diameter = 0.78;
        axle.spring = 150.0;
        axle.max_force = 60.0;
        axle.damper = 12.0;
    }
    defs
}

/// `defs` with axle `axle` of section `section` steerable (`achse_steer_angle` `lock_deg`,
/// `achse_steer_centring` `centring_deg_s`).
pub fn steerable(
    mut defs: Vec<Vehicle>,
    section: usize,
    axle: usize,
    lock_deg: f32,
    centring_deg_s: f32,
) -> Vec<Vehicle> {
    // (read from a `[newachse]` as a file gives it, so that the same scenario builds on a
    // commit that does not know the parameters: there the axle stays rigid, and the trace
    // diff shows what they change)
    let a = &defs[section].axles[axle];
    let text = format!(
        "[newachse]\nachse_long\n{}\nachse_maxwidth\n{}\nachse_minwidth\n{}\n\
         achse_raddurchmesser\n{}\nachse_feder\n{}\nachse_maxforce\n{}\n\
         achse_daempfer\n{}\nachse_antrieb\n{}\nachse_inertia_inv\n{}\n\
         achse_steer_angle\n{lock_deg}\nachse_steer_centring\n{centring_deg_s}\n",
        a.long,
        a.max_width,
        a.min_width,
        a.wheel_diameter,
        a.spring,
        a.max_force,
        a.damper,
        u8::from(a.driven),
        a.inertia_inv,
    );
    let parsed = Vehicle::parse(&omsi_cfg::CfgFile::from_str("steer.bus", &text));
    defs[section].axles[axle] = parsed.axles[0].clone();
    defs
}

/// V2 with its tag axle steerable: 15° each side, 200°/s (spec 004).
pub fn v2_tag_steer() -> Vec<Vehicle> {
    steerable(v2_rigid_6x2(), 0, 2, 15.0, 200.0)
}

/// V2 with the parameters on its front axle only, which the driver steers: no steerable
/// axle (spec 004).
pub fn v2_front_declared() -> Vec<Vehicle> {
    steerable(v2_rigid_6x2(), 0, 0, 15.0, 200.0)
}

/// A 15 m 6x2-4 whose `[cog]` stands 1.4 m ahead of its driven axle, its tag axle 1.5 m
/// behind that axle steerable by the 10.5° a turn about it asks at full lock (60°/s): at speed
/// in a turn its middle moves across faster than `GRIPPED_ACROSS` (spec 004).
pub fn tag_6x2_4_long() -> Vec<Vehicle> {
    let mut defs = vec![conformance_section(&Section {
        mass: 15.5,
        cog_y: -0.75,
        axles: &[(4.9, false), (-2.15, true), (-3.65, false)],
        turning_axle: -2.15,
        front: None,
        back: None,
    })];
    defs[0].inv_min_turn_radius = 0.124;
    steerable(defs, 0, 2, 10.5, 60.0)
}

/// V5 with its fourth axle, the rear section's last, steerable by the 34.85° that points it at
/// the centre of a steady turn at half steering, 60°/s (spec 004).
pub fn v5_last_axle_steer() -> Vec<Vehicle> {
    steerable(v5_articulated_8x2(), 1, 1, 34.85, 60.0)
}

/// V4 with the axle of its rear section steerable (10°, 60°/s): a section whose every axle
/// steers turns about its file's line (spec 004).
pub fn v4_rear_axle_steer() -> Vec<Vehicle> {
    steerable(v4_biarticulated(), 2, 0, 10.0, 60.0)
}

/// V6 (spec 007, `contracts/test-coach.md`): a two-axle 13 m highway coach, 14 t, its centre
/// of gravity 1.64 m high and a third of its weight on the front axle; single front tyres
/// (a band of 0.245 m a side) and twin rear tyres (0.57 m a side), the rear axle driven.
/// Synthetic: the round values of the class, made for the test.
pub fn v6_coach() -> Vec<Vehicle> {
    let axle = |long, max_width, min_width, spring, max_force, damper, driven| Axle {
        long,
        max_width,
        min_width,
        wheel_diameter: 1.04,
        spring,
        max_force,
        damper,
        driven,
        inertia_inv: 0.0,
        ..Default::default()
    };
    vec![Vehicle {
        mass: 14.0,
        moment_of_inertia: [250.0, 29.0, 240.0],
        cog: Some([0.0, -0.35, 1.64]),
        cog_height: 1.64,
        rolling_resistance: 1260.0,
        rot_pnt_long: -2.5,
        inv_min_turn_radius: 0.11,
        axles: vec![
            axle(4.67, 2.30, 1.81, 215.0, 64.0, 14.0, false),
            axle(-2.82, 2.42, 1.28, 416.0, 113.0, 27.0, true),
        ],
        bounding_box: Some([2.55, 13.0, 3.7, 0.0, 0.5, 1.85]),
        depot_physics: true,
        ..Default::default()
    }]
}

/// A pusher with the weight and inertia of a modern 18 m low-floor bus: heavy on soft springs
/// for a light pitch inertia, its joint 0.5 m up, the hinge 0.785 m behind the ball, and the
/// engine in the rear section's tail: its centre of gravity 0.74 m behind its axle.
pub fn light_pusher() -> (Vehicle, Vehicle) {
    let axle =
        |long: f32, max_width: f32, min_width: f32, spring: f32, max_force: f32, damper: f32| {
            Axle {
                long,
                max_width,
                min_width,
                wheel_diameter: 1.04,
                spring,
                max_force,
                damper,
                inertia_inv: 0.034,
                ..Default::default()
            }
        };
    let front = Vehicle {
        mass: 11.3,
        moment_of_inertia: [119.0, 23.0, 113.0],
        cog: Some([0.0, 0.77, 1.38]),
        cog_height: 1.38,
        rolling_resistance: 950.0,
        rot_pnt_long: -2.67,
        inv_min_turn_radius: 0.11,
        axles: vec![
            axle(3.35, 2.39, 1.8, 171.0, 68.7, 14.2),
            axle(-1.9, 2.43, 1.22, 144.5, 98.1, 12.0),
        ],
        coupling_back: Some(Coupling {
            pos: [0.0, -4.43, 0.5],
        }),
        ..Default::default()
    };
    let rear = Vehicle {
        mass: 9.1,
        moment_of_inertia: [50.0, 15.5, 45.0],
        cog: Some([0.0, -0.74, 1.35]),
        cog_height: 1.35,
        rolling_resistance: 860.0,
        axles: vec![Axle {
            driven: true,
            ..axle(0.0, 2.43, 1.22, 286.0, 120.6, 23.8)
        }],
        coupling_front: Some(Coupling {
            pos: [0.0, 4.17, 0.5],
        }),
        coupling_pitch_offset: Some(0.785),
        coupling_front_character: Some([62.0, -20.0, 20.0, 1.0]),
        ..Default::default()
    };
    (front, rear)
}
