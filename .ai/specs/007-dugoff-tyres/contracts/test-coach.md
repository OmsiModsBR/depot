# Contract: test vehicle V6 and the scenarios of spec 007

V6 joins V1 to V5 of spec 002 (`crates/omsi-sim/tests/support`). It is synthetic: round values of a
typical 13 m two-axle highway coach, made for the test (Principle VIII).

## V6

| Item | Value |
| --- | --- |
| Mass | 14 000 kg |
| `[momentofintertia]` | 250 / 29 / 240 t m² (pitch, roll, yaw) |
| `[schwerpunkt]`, `[cog]` | 1.64 m; `0 / -0.35 / 1.64` |
| `[inv_min_turnradius]`, `[rot_pnt_long]` | 0.11; -2.5 |
| Axle 1 (front) | long 4.67, maxwidth 2.30, minwidth 1.81, diameter 1.04, feder 215, maxforce 64, daempfer 14 |
| Axle 2 (rear, driven) | long -2.82, maxwidth 2.42, minwidth 1.28, diameter 1.04, feder 416, maxforce 113, daempfer 27 |
| Key | `[depot_physics]` |

## Scenarios (new rows in `physics_model_depot.rs` and `physics_traces.rs`)

| Id | Scenario | Pass |
| --- | --- | --- |
| T7-1 | Steady bend, 0.1 to 0.4 g in 0.05 g steps | radius grows with g, within 5 % of the closed-form steady state of `D-8` (SC-004) |
| T7-2 | Double lane change at 60 km/h, full lock reached in 0.5 s, 0.5 Hz | yaw rate > 1.10 `v κ` on the return (SC-001) |
| T7-3 | Same at a quarter amplitude | yaw rate within 2 % of `v κ` (SC-001) |
| T7-4 | Braked bend at 50 km/h, full brake, no ABS | curvature < 30 % of commanded within 0.5 s (SC-002) |
| T7-5 | Same with a test ABS (release under 80 % of road speed) | curvature >= 70 % (SC-002) |
| T7-6 | Ramp steer at entry speeds 40 to 80 km/h, step 2 km/h | first wheel lift between 50 and 70 km/h (SC-003) |
| T7-7 | Parked on 8 %, 60 s | moves < 1 cm (SC-004) |
| T7-8 | Full lock at 5 km/h | radius within 2 % of today's (SC-004) |
| T7-9 | Speed swept 0.5 to 4 m/s in a bend | no step in lateral force > 5 % of `μ F_z` between substeps (FR-008) |
| T7-10 | Loose AI V1 under Depot pushed sideways at 30 km/h | uses the law (forces match `D-8` closed form at the first substep) (FR-018) |
| T7-11 | Invalid inputs (zero load, NaN speed, h = 0) | finite forces, no panic (FR-016) |

The test ABS is a small closure in the test, not a script file: it releases a wheel's brake while its
speed is under 80 % of the road speed and re-applies it above 95 %.
