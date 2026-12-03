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
| T7-2 | Double lane change at 60 km/h, 0.5 Hz sine for 2 s, front-wheel amplitude `δ` asking `v² κ(δ)` = 0.8 g | peak yaw rate per unit of steering on the return < 0.9 of T7-3's (SC-001) |
| T7-3 | Same with `δ` asking 0.1 g | the body holds throughout: no tyre sliding (SC-001) |
| T7-4 | Braked bend at 50 km/h, full brake, no ABS | curvature < 30 % of commanded within 0.5 s (SC-002) |
| T7-5 | Same with a test ABS (release under 80 % of road speed) | curvature >= 70 % (SC-002) |
| T7-6 | Ramp steer at entry speeds 40 to 80 km/h, step 2 km/h: steering to 0.288 of the lock (front wheels about 13.5°) in 2 s, held 3 s, throttle off | first wheel lift between 50 and 70 km/h (SC-003) |
| T7-7 | Parked on 8 %, 60 s | moves < 1 cm (SC-004) |
| T7-8 | Full lock at 5 km/h | radius within 2 % of 1 / `[inv_min_turnradius]`, today's (SC-004) |
| T7-9 | Speed swept 0.5 to 4 m/s in a bend | no step in the path's lateral acceleration > 5 % of `μ g` between frames (FR-008) |
| T7-10 | Loose AI V1 under Depot pushed sideways at 30 km/h | uses the law: the side force over the first frame within 10 % of the `D-8` closed form (FR-018) |
| T7-11 | Invalid inputs (zero load, NaN speed, h = 0) | finite forces, no panic (FR-016) |
| T7-12 | Reversing at 15 km/h with a quarter of the full lock | finite forces; yaw rate within 2 % of `v κ` with the sign of the reverse path (edge case) |
| T7-13 | Steady bend on the ice value of `C-5`, demand raised 0.02 g per second | largest lateral acceleration within 5 % of `μ_ice · g`, then the bus slides (edge case) |

Steering amplitudes are road-wheel angles of the front axle: V6 has no steering ratio, so NHTSA's
steering-wheel values do not apply. In T7-6, 13.5° (NHTSA's 270° at the handwheel over a steering
ratio of 20; curvature `tan δ / (4.67 + 2.5)` ≈ 0.033 /m with `[rot_pnt_long]` -2.5) asks by
geometry for about 0.65 g at 50 km/h. An earlier draft used 8°: with the front tyres' understeer it
never lifted a wheel up to 80 km/h (largest 0.61 g), so the amplitude was raised to NHTSA's.

The steady state of T7-1 is the single-track (bicycle) model of the same law, solved numerically
for the front-wheel angle at each lateral acceleration: each axle's force is the sum of its two
tyres' `D-8` forces (`κ = 0`, `α'` = the kinematic angle, `C_α` of research R-4 with V6's twin
rear tyres and the front axle's steering compliance), at the static axle load plus and minus
the lateral load transfer `m a_y h / track` shared by the axle's roll stiffness (springs of the
table); radius `R = v² / a_y`. It lives in `tests/support/closed_form.rs`.

The test ABS is a small closure in the test, not a script file: it releases a wheel's brake while its
speed is under 80 % of the road speed and re-applies it above 95 %.
