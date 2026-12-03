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
| Tyres (derived, R-4) | front single (band 0.245 m per side), rear twin (0.57 m per side); front axle follows the steering wheel |

## Scenarios (new rows in `physics_model_depot.rs` and `physics_traces.rs`)

| Id | Scenario | Pass |
| --- | --- | --- |
| T7-1 | Steady bend, 0.1 to 0.4 g in 0.05 g steps | radius grows with g, within 5 % of the steady state below (SC-004) |
| T7-2 | Double lane change at 60 km/h, 0.5 Hz, front-wheel amplitude `δ` asking `v² κ(δ)` = 0.8 g, reached in 0.5 s | yaw rate > 1.10 `v κ` on the return (SC-001) |
| T7-3 | Same with `δ` asking 0.1 g | yaw rate within 2 % of the single-track steady state (below) at that `δ`, which with V6's understeer sits about 8 % under `v κ` (SC-001) |
| T7-4 | Braked bend at 50 km/h, full brake, no ABS | curvature < 30 % of commanded within 0.5 s (SC-002) |
| T7-5 | Same with a test ABS (release under 80 % of road speed) | curvature >= 70 % (SC-002) |
| T7-6 | Ramp steer at entry speeds 40 to 80 km/h, step 2 km/h: front wheels at 4 °/s to 8°, held 3 s, throttle off | first wheel lift between 50 and 70 km/h (SC-003) |
| T7-7 | Parked on 8 %, 60 s | moves < 1 cm (SC-004) |
| T7-8 | Full lock at 5 km/h | radius within 2 % of today's (SC-004) |
| T7-9 | Speed swept 0.5 to 4 m/s in a bend | no step in lateral force > 5 % of `μ F_z` between substeps (FR-008) |
| T7-10 | Loose AI V1 under Depot pushed sideways at 30 km/h | uses the law (forces match `D-8` closed form at the first substep) (FR-018) |
| T7-11 | Invalid inputs (zero load, NaN speed, h = 0) | finite forces, no panic (FR-016) |
| T7-12 | Reversing at 15 km/h with a quarter of the full lock | finite forces; yaw rate within 2 % of `v κ` with the sign of the reverse path (edge case) |
| T7-13 | Steady bend on the ice value of `C-5`, demand raised 0.02 g per second | largest lateral acceleration within 5 % of `μ_ice · g`, then the bus slides (edge case) |

Steering amplitudes are road-wheel angles of the front axle: V6 has no steering ratio, so NHTSA's
steering-wheel values do not apply. In T7-6, 8° (curvature `tan δ / (4.67 + 2.5)` ≈ 0.0196 /m with
`[rot_pnt_long]` -2.5) asks by geometry for about 0.39 g at 50 km/h and 0.75 g at 70 km/h, so the expected lift band lies inside the sweep.

The steady state of T7-1 is the single-track (bicycle) model of the same law, solved numerically
for the front-wheel angle at each lateral acceleration: each axle's force is the sum of its two
tyres' `D-8` forces (`κ = 0`, `α'` = the kinematic angle, `C_α` of research R-4 with V6's twin
rear tyres and the front axle's steering compliance), at the static axle load plus and minus
the lateral load transfer `m a_y h / track` shared by the axle's roll stiffness (springs of the
table); radius `R = v² / a_y`. It lives in `tests/support/closed_form.rs`.

The test ABS is a small closure in the test, not a script file: it releases a wheel's brake while its
speed is under 80 % of the road speed and re-applies it above 95 %.
