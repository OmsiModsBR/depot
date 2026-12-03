# Contract: the standard test vehicles and the conformance matrix

Synthetic vehicles built in `omsi-sim/tests/support/vehicles.rs` (small, made for the test,
Principle VI and VIII). They are the shared base of the physics tests: a physics test takes its vehicle
from this list, or from one of its variants in the same file, rather than building one of its own. Values are plausible for the class, not copied from any mod. The axle layout
and `[rot_pnt_long]` follow the usual conversion rules for each layout (the `omsi-bus-files`
reference used by the project): rear axle for a 4x2; the middle axle when the third axle steers; the
rear axle when the two front axles steer; the front section's rear axle for an articulated front
section; a rear section's first axle.

| # | Vehicle | Sections | Axles (front to rear) | `[rot_pnt_long]` |
|---|---|---|---|---|
| V1 | 4x2 solo bus, 12 m | 1 | steered front; driven rear | rear axle (today's `bus()`) |
| V2 | 6x2 rigid bus, 15 m, steered third axle | 1 | steered front; driven middle; **steered** tag | middle axle |
| V3 | 6x2 articulated bus, 18 m (pusher) | 2 | front: steered front, middle; rear: driven | front: its rear axle; rear: its axle |
| V4 | Bi-articulated bus, 27 m (8x2, puller) | 3 | front: steered front, **driven** second; middle: one axle; rear: one axle | each section per the rules above |
| V5 | Articulated bus, 23 m, 8x2 (pusher) | 2 | front: steered front, second; rear: **driven** first (third axle), **steered** fourth | front: its rear axle; rear: its first axle |
| V6 | Two-axle highway coach, 13 m | 1 | single-tyre front; driven twin-tyre rear | rear axle (spec 007, [test-coach.md](../../007-dugoff-tyres/contracts/test-coach.md)) |
| V7 | 6x2 articulated bus, 18 m (puller) | 2 | front: steered front, **driven** rear; rear: one free axle | front: its rear axle; rear: its axle |
| V8 | 6x2 rigid bus, 15 m, twin-steer | 1 | steered front; **steered** second (`achse_steer_angle`, spec 004); driven rear | rear axle |
| V9 | 4x2 minibus, 8 m | 1 | steered front; driven rear | rear axle |

Decision D5 (2026-11-08): V5 is one vehicle; five vehicles in total. Driven axles as the maintainer
gave them (2026-11-08): V4 drives the front section's second axle, V5 the rear section's first.
V6 is the coach of spec 007, which the tyre checks of `D-8` use. V7 to V9 were added by the
maintainer on 2026-12-03:

- V7 is V3's layout with the drive on the front section: the articulated puller next to V3's pusher.
- V8's second axle is declared steerable with the angle that points it at the centre of a turn about
  the rear axle at full lock (`atan(6.0 m · 0.11 /m)` = 33.42°, 200°/s back to the centre). Project
  Depot Physics steers it by that declaration (`D-5`, `D-6`); OMSI Classic ignores the declaration and
  turns it about the turning line (`C-6`), to the same angle at full lock.
- V9 is the small end of the class: 6 t on 0.78 m tyres, a 2.1 m outer width, softer springs, a
  tighter lock (`[inv_min_turnradius]` 0.15) and pitch and yaw inertia scaled to its length.

Each vehicle is also given a `[cog]` y off the origin (between 0.3 and 0.8 m forward) so that the
Classic and Depot static shares differ measurably (K-1 against D-1).

## Matrix (player body)

| Check | Ids | V1 | V2 | V3 | V4 | V5 | V7 | V8 | V9 | Engines |
|---|---|---|---|---|---|---|---|---|---|---|
| Static sag per axle and pitch at rest | C-3, K-1 / D-1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | both (they must differ by the closed form) |
| Pull-away below the grip | C-4, C-5, C-8 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | both |
| Braking below the grip, stop distance | C-4, C-5 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | both |
| Steady low-speed turn at full lock: radius of the turning line | C-6, C-7 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | both |
| Each steered axle's angle, tag axle opposite | C-6 | ✓ | ✓ (tag) | ✓ | ✓ | ✓ (fourth) | ✓ | ✓ (second) | ✓ | both |
| Steady articulation angle(s) | C-9 | — | — | ✓ | ✓ (two joints) | ✓ | ✓ | — | — | both |
| Release when the bend asks more than the grip | C-7 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | both |
| Joints closed after every frame, follower curvature | K-2, K-4 | — | — | ✓ | ✓ | — | ✓ | — | — | Classic |
| Turntable limit lets the tyres go | K-3 | — | — | ✓ | — | — | ✓ | — | — | Classic |

V6 runs the `D-8` rows of [test-coach.md](../../007-dugoff-tyres/contracts/test-coach.md), not this
matrix.

## Matrix (AI body)

| Check | Classic ids | Depot ids | Vehicles |
|---|---|---|---|
| Rotation point on the path through test bends (90° junction, roundabout, lane change); steady heading `sin ψ_r = L·κ` | KA-1 | DA-1..DA-3 (bounded error, today's behaviour: the corner cut within 0.19 of the wheelbase, as the look-ahead grows with it) | all but V6 |
| Pull-away and stop near the camera from the scripts' drive and brakes; target speed and frozen rear sections far away; physical at a stop far away | KA-2, KA-3, KA-9, KA-10 | DA-1 (planner speed) | all but V6 |
| Pose at rest and in a bend (from the path, no body motion) | KA-4, KA-7 | DA-4..DA-6 | all but V6 |
| Rear sections: steady articulation angle of a kinematic trailer | KA-5 | today's coupled followers | V3, V4, V5, V7 |
| Released by an active body on any section, chain release, whole train released without a jump, brake and hazards, back to the route when cleared or out of the radius | KA-6, KA-6b, KA-11 | today's impulse | V1, V3, V4, V7, V9 |
| Two AI vehicles on their routes overlap without contact forces, and pass through scenery; a loose one stops at a wall | KA-8 | today's behaviour | V1 |

The Depot AI checks start from today's `AiBody` behaviour and the existing `ai_traces.rs`: they make
the DA-* equations explicit without changing a bit.

## Where the tests live

- `omsi-sim/tests/support/`: the shared base. `vehicles.rs` builds the vehicles and their variants
  (the steerable-axle variants of spec 004, the trace harnesses' `bus()` and `gn92()`);
  `model.rs` puts them down, joined and with the first section leading as the player's vehicle is,
  steps them and holds the checks of the matrix; `closed_form.rs` the closed forms they are compared
  with; `matrix.rs` the `per_vehicle!` macro that gives each check one test per vehicle.
- `omsi-sim/tests/physics_model_classic.rs`, `omsi-sim/tests/physics_model_depot.rs`: one module per
  row, one test per vehicle in it, named `<check>::<vehicle>` (for example
  `static_rest::v4_biarticulated`); the module names the row's ids. A vehicle joins a row by being
  added to that row's list.
- Optional, with `OMSI_ROOT`: the same static-sag check on real installed buses the maintainer lists
  (the Mi5 first), skipped without it.
