# Data model: Dugoff tyre model in Project Depot Physics

Phase 1 of [plan.md](plan.md). Names are indicative; the implementation may rename them.

## TyreLaw (constants, `physics/domain/params.rs`, Depot section)

| Field | Value | Basis | Rule |
| --- | --- | --- | --- |
| `CORNERING_LINEAR` (`a`) | 15.8 /rad | *physics* (fit to a measured large tyre) | R-4 |
| `CORNERING_FALL` (`b`) | 1.74e-4 /(N rad) | *physics* (same fit); `C_α` constant above `a / 2b` | R-4 |
| `TWIN_WIDTH` | 0.40 m per side | *physics* (wider than a single 385 mm tyre) | R-4 |
| `STEER_COMPLIANCE` | 0.8 | *tuned* (steering compliance of heavy vehicles, 15 to 30 %) | R-4 |
| `LONGITUDINAL_PER_LOAD` (`c_s`) | 12 | *physics* (textbook ratio) | R-4 |
| `SLIDING_SHARE` (`ρ`) | 0.9 | *physics* (0.72 / 0.80 measured) | R-2 |
| `SLIDING_SPEED` (`v_c`) | 3 m/s | *tuned* | R-2 |
| `PEAK_SCALE` (`k_μ`) | `1 / SLIDING_SHARE` ≈ 1.11: a sliding tyre passes `μ · F_z` | *tuned* to `C-5` | R-2 |
| `TYRE_RELAXATION` (`σ`) | 1.2 m | *physics* (measured 1.22 to 1.57 m) | R-3 |
| `HANDOVER_LOW`, `HANDOVER_HIGH` | 1 m/s, 3 m/s | maintainer, Q4 | R-6 |
| `SLIP_SPEED_MIN` (`v_min`) | 1 m/s | *tuned* (below it `w` = 0 anyway) | R-3, R-5 |

Each `RigidWheel` (one axle side) gets, at spawn, its tyre count `n` (1 or 2, from its axle's
widths) and whether its axle follows the steering wheel; both are read from the `.bus` file as
today, nothing new is stored in it.

`κ_sat`, the longitudinal slip at which a tyre's force along saturates, is computed, not stored:
`λ = 1` in R-2 with `α' = 0` gives `κ_sat = μ_D / (2 c_s + μ_D)` (about 0.037 on a dry road).

`RELAXATION_LENGTH` (0.6 m, `D-3`) stays for the yaw-acceleration lag of the holding check, which now
runs only inside and below the band.

## TyreState (per wheel, in `EngineState::Depot`)

| Field | Type | Meaning |
| --- | --- | --- |
| `slip_angle` | f32, rad | the lagged slip angle `α'` (R-3); reset to the kinematic angle when the wheel lands or the body crosses `HANDOVER_LOW` upwards |

Indexed like `RigidBody::wheels`. Created with the body's `EngineState`; Classic has none.

## Wheel (existing `RigidWheel`, both engines)

| Field | Change |
| --- | --- |
| `spin` | above the band integrated from drive, brake and `F_x` (R-5); below, as today |
| `slipping`, `locked` | kept for the scripts and the low-speed path; above the band set from the slip: `locked` when `spin` is 0 under a brake, `slipping` when `|κ| > κ_sat` |
| `hold_reach` | read only while `w < 1` (R-8) |

## TyreForce (per tyre, per substep; not stored)

| Field | Meaning |
| --- | --- |
| `long`, `lat` | `F_x`, `F_y` of R-2 (N), in the tyre's frame |
| `at` | the contact point `c.r` (world, relative to the centre of gravity) |

## Handover weight

`w = clamp((|v_fwd| − HANDOVER_LOW) / (HANDOVER_HIGH − HANDOVER_LOW), 0, 1)`, one per body per
substep. `w = 0`: today's code path only. `w = 1`: today's along/across rules not evaluated.

## State transitions (per body)

```text
standing/holding (today)  --|v| rises past 1 m/s-->  blend (0 < w < 1)  --|v| > 3 m/s-->  tyre model only
        ^                                                   |                                   |
        +-------------------|v| below 1 m/s-----------------+<--------|v| below 3 m/s-----------+
```

The holding flag of `C-7` is evaluated only while `w < 1`; on re-entering the band from above it
starts as "sliding" and re-holds by `C-7`'s rule (every tyre under `REHOLD_SPEED` across).

## Validation rules (FR-016)

- `F_z <= 0`, `!F_z.is_finite()`: the tyre passes no force.
- `|v_x|` below `SLIP_SPEED_MIN`: slips computed with `v_min`; their forces are weighted by `w` = 0
  there anyway.
- `h <= 0`: no state change.
- Any non-finite result: the tyre passes no force that substep and its `slip_angle` resets.
