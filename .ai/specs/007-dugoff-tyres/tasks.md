---
description: "Tasks for the Dugoff tyre model in Project Depot Physics"
---

# Tasks: Dugoff tyre model in Project Depot Physics

**Input**: design documents in `.ai/specs/007-dugoff-tyres/` ([plan](plan.md), [spec](spec.md),
[research](research.md), [data model](data-model.md), [quickstart](quickstart.md),
[contracts](contracts/))

**Prerequisites**: plan.md, spec.md (clarified 2026-12-02), research.md, data-model.md, contracts/

**Tests**: requested by the spec (FR-015; SC-001 to SC-005 are automated tests) and by the
constitution (Principle VI: tests in each crate's `tests/`, never in `src/`; what a test needs from
`src/` comes through the `testing` module behind `test-support`). Every model test names the
equations it checks in its doc comment (`/// Checks: D-8`).

**Organization**: by user story, as Spec Kit asks. Each task also names its **delivery phase** of the
plan (`[ph N]`): the work ships as one pull request per phase on its own branch
(`docs/dugoff-model`, `feat/dugoff-lateral`, `feat/dugoff-combined-slip`, `docs/dugoff-results`). A
phase's pull request holds every task tagged with it, whatever story the task serves.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1..US4 of the spec; setup, foundational and polish tasks carry none
- **[ph N]**: the plan's delivery phase (1-4)

## Path conventions

Rust workspace: `crates/<crate>/src/` for code, `crates/<crate>/tests/` for tests, `docs/` for public
documents. Physics paths below are under `crates/omsi-sim/src/physics/`; test paths under
`crates/omsi-sim/tests/`.

---

## Phase 1: Setup (baseline, no code)

**Purpose**: the numbers every later phase is compared against.

- [x] T001 [ph 2] As the first commit of the phase 2 branch, before any physics change, add a
  `--bench` option to `crates/omsi-sim/examples/handling.rs`: the player's coach plus 10 loose
  bodies, 60 simulated seconds of the T7-2 manoeuvre, printing wall time per physics step (median
  and 99th percentile) (research R-11; the game has no physics timing log)
- [x] T001a [ph 2] Record the baseline on that commit: `handling --bench` and, in game on the same
  map, bus and route, frame rate and 1 % low with `show_fps` (2-minute drive, then 10 AI pushed
  loose); keep the numbers for T027a (SC-006, Principle VII)
- [x] T002 [P] [ph 2] Run `scripts/physics-trace-diff.sh origin/main` on a clean branch to confirm
  the trace harness reports all identical before the work starts (SC-005 baseline)

**Checkpoint**: baseline timing and a clean trace diff exist.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the model document, the pure law, its constants, the per-tyre state and the test coach.
No vehicle behaviour changes; every trace stays identical.

### Model document (docs only, ph 1)

- [x] T003 [ph 1] Write `D-8. Tyre forces from slip (Dugoff)` in `docs/physics/depot-model.md` as
  [contracts/model-doc.md](contracts/model-doc.md) says: Inputs, Outputs, Module, Basis, Status; the
  equations of research R-2 (law, friction fall-off `μ_D`), R-3 (relaxation of `α'`), R-5 (wheel
  spin, `κ`) and R-6 (handover weight `w`) in `text` blocks; the defaults table of
  [data-model.md](data-model.md); a "What it means" paragraph (rear swinging out in a quick swerve,
  locked wheels losing the steering, a lifted wheel losing only its own grip, understeer in ordinary
  bends)
- [x] T004 [ph 1] Update the overview table and intro of `docs/physics/depot-model.md` ("eight
  overrides", `D-8` row) and the scope notes of `D-3` ("applies while the body is under 3 m/s (the
  handover band of `D-8`)") and `D-7` ("applies while the body is under 3 m/s; above, the tyre's slip
  angle gives the scrub (`D-8`)")
- [x] T005 [P] [ph 1] Add to `docs/physics/common-model.md` one line under `C-7` ("Under Project Depot
  Physics, above 3 m/s, see `D-8`") and one line under `C-4` on the wheel's spin under `D-8`
- [x] T006 [ph 1] Check the public text against Principle VIII (sources by title only: Dugoff,
  Fancher and Segel 1970; Babulal, Stallmann and Els; Luty 2015; NHTSA DOT HS 811 633; Pacejka; no
  reference-executable details, no OMSI 2 claim)

### Constants and pure law (ph 2)

- [x] T007 [ph 2] Add the Depot `TyreLaw` constants to `domain/params.rs` with their basis in a doc
  comment: `CORNERING_LINEAR` = 15.8 /rad, `CORNERING_FALL` = 1.74e-4 /(N rad), `TWIN_WIDTH` =
  0.40 m, `STEER_COMPLIANCE` = 0.8, `LONGITUDINAL_PER_LOAD` = 12, `SLIDING_SHARE` = 0.9,
  `SLIDING_SPEED` = 3 m/s, `PEAK_SCALE` (`1 / SLIDING_SHARE`, T010), `TYRE_RELAXATION` = 1.2 m,
  `HANDOVER_LOW` = 1 m/s, `HANDOVER_HIGH` = 3 m/s, `SLIP_SPEED_MIN` = 1 m/s; keep `RELAXATION_LENGTH`
  (0.6 m, `D-3`) for the band and below
- [x] T008 [ph 2] Create `implementation/depot/tyre.rs` with pure functions and register it in
  `implementation/depot/mod.rs`: `friction(mu_surface, v_slide)` (R-2 `μ_D`), `dugoff(f_z, kappa,
  tan_alpha, mu_d, c_alpha, c_s) -> (f_x, f_y)` (R-2), `relax(alpha_lag, alpha_kin, v_x, h)` (R-3,
  exact exponential), `kinematic_slip_angle(v_x, v_y)` and `handover_weight(v_fwd)` (R-6, `w = clamp((|v_fwd| −
  HANDOVER_LOW) / (HANDOVER_HIGH − HANDOVER_LOW), 0, 1)`); apply the FR-016 rules of
  data-model.md verbatim: "`F_z <= 0`, `!F_z.is_finite()`: the tyre passes no force"; "`|v_x|` below
  `SLIP_SPEED_MIN`: slips computed with `v_min`"; "`h <= 0`: no state change"; "Any non-finite
  result: the tyre passes no force that substep and its `slip_angle` resets"
- [x] T008a [ph 2] Add `cornering_stiffness(f_side, twins, steered)` to `implementation/depot/tyre.rs`
  (research R-4: `n · C_α(F_z / n)`, `C_α(F) = (a − b · min(F, a/2b)) · min(F, a/2b)`, times
  `STEER_COMPLIANCE` when steered) and, at spawn, each `RigidWheel`'s tyre count `n` from its axle's
  `(achse_maxwidth − achse_minwidth) / 2` against `TWIN_WIDTH`, and whether its axle follows the
  steering wheel (`C-6` front axles, driver-steered `D-5` axles) (FR-010)
- [x] T009 [ph 2] Expose the pure law of T008 through the `testing` module behind `test-support`
  (`crates/omsi-sim/src/testing.rs`, inside its existing `pub mod physics`)
- [x] T010 [P] [ph 2] Unit tests in `physics_model_depot.rs` for `D-8` closed forms: `dugoff` against
  hand-computed values (pure cornering, pure slip, combined, `λ ≥ 1` and `λ < 1` branches, `κ = −1`
  gives `F_y = 0`); `friction` limits (`v_s = 0` gives `k_μ μ`, large `v_s` gives `k_μ ρ μ`);
  `relax` (converges to `α_kin`, exact after one step at `|v_x| h ≫ σ`, no change at `h = 0`);
  `handover_weight` at 0.5, 1, 2, 3, 4 m/s; a test that maximises `|F_y|` numerically at the V6
  front-axle reference load and fixes `PEAK_SCALE` so the peak equals `μ_surface · F_z` within 0.5 %
  (FR-003), then sets the value in `domain/params.rs`
- [x] T010a [P] [ph 2] Unit tests for T008a: `C_α` at 23 kN within 1 % of 4743 N/degree, at 53 kN
  within 3 % of 6101 N/degree (the cap at `a / 2b` ≈ 45.4 kN keeps it constant above), twin rule on V6 (front single,
  rear twin), compliance only on the front axle; the linear understeer gradient of V6 equals
  +1.2 °/g within 0.1 °/g (R-4)
- [x] T011 [P] [ph 2] T7-11 in `physics_model_depot.rs`: zero and negative load, NaN and infinite
  speeds, `h = 0` into every function of T008 give finite outputs and no panic (FR-016)

### Per-tyre state and test coach (ph 2)

- [x] T012 [ph 2] Add `TyreState { slip_angle: f32 }` to the domain and a `Vec<TyreState>` (indexed
  like `RigidBody::wheels`) to `EngineState::Depot`, created with the body's `EngineState`; Classic
  gets none (`domain/` engine state, `implementation/engine.rs` constructors)
- [x] T013 [P] [ph 2] Add V6 to `tests/support/vehicles.rs` with the values of
  [contracts/test-coach.md](contracts/test-coach.md) (14 000 kg; inertia 250 / 29 / 240 t m²;
  `[schwerpunkt]` 1.64 m, `[cog]` `0 / -0.35 / 1.64`; `[inv_min_turnradius]` 0.11,
  `[rot_pnt_long]` -2.5; axles 4.67 / -2.82 as listed; `[depot_physics]`), doc comment "synthetic,
  made for the test (Principle VIII)"
- [x] T014 [P] [ph 2] Add to `tests/support` the scenario drivers the stories share: a steering
  profile (ramp, sine, double lane change with lock time and frequency), a constant-speed hold, a
  trace of yaw rate, `v κ`, path curvature, per-wheel load and lateral force per substep
  (`tests/support/model.rs`, `tests/support/trace.rs`)

**Checkpoint**: `cargo test -p omsi-sim --test physics_model_depot` green; traces identical (nothing
calls the law yet).

---

## Phase 3: User Story 1 - A quick swerve at the limit: the bus runs wide, leans and lifts a wheel (Priority: P1) 🎯 MVP

**Goal**: above 3 m/s the side force of each tyre follows its lagged slip angle; no imposed `v · κ`
(FR-005, FR-006, FR-017); blended in 1 to 3 m/s (FR-008).

**Independent test**: double lane change of V6 at 60 km/h with amplitudes asking 0.8 g and 0.1 g;
steady bends at 0.1 to 0.4 g.

### Tests for User Story 1

- [x] T015 [P] [US1] [ph 2] T7-1 in `physics_model_depot.rs`: V6 steady bends at 0.1 to 0.4 g in
  0.05 g steps; radius grows monotonically with g and is within 5 % of the single-track steady
  state defined in [contracts/test-coach.md](contracts/test-coach.md) (static axle loads, lateral
  load transfer by roll stiffness, `κ = 0`, solved numerically for `δ`; write it in
  `tests/support/closed_form.rs`) (SC-004, FR-017)
- [x] T016 [P] [US1] [ph 2] T7-2 in `physics_model_depot.rs`: double lane change at 60 km/h, 0.5 Hz,
  front-wheel amplitude `δ` asking `v² κ(δ)` = 0.8 g; peak return yaw per unit of steering under
  0.9 of T017's (runs wide; decided 2026-12-03, see spec US1) (SC-001)
- [x] T017 [P] [US1] [ph 2] T7-3: same with `δ` asking 0.1 g; yaw rate within 2 % of the single-track
  steady state at that `δ` (about 8 % under `v κ` with V6's understeer), no tyre past its peak
  (SC-001)
- [x] T018 [P] [US1] [ph 2] T7-9: V6 in a bend with speed swept from 0.5 to 4 m/s; no step in a
  tyre's lateral force larger than 5 % of `μ F_z` between substeps (FR-008)
- [x] T019 [P] [US1] [ph 2] T7-10: loose AI V1 under Depot pushed sideways at 30 km/h; its tyre
  forces at the first substep match the `D-8` closed form (FR-018)
- [x] T020 [P] [US1] [ph 2] Add the Depot scenarios of T016 and T018 to `physics_traces.rs` (V6
  double lane change, V6 speed sweep) with their expected traces
- [x] T020a [P] [US1] [ph 2] T7-12 in `physics_model_depot.rs`: V6 reversing at 15 km/h with a
  quarter of the full lock; finite forces, yaw rate within 2 % of `v κ` with the reverse path's sign
  (spec edge case "Driving backwards")
- [x] T020b [P] [US1] [ph 2] T7-13: V6 steady bend on the ice value of `C-5` (`surface_grip`),
  demand raised 0.02 g per second; largest lateral acceleration within 5 % of `μ_ice · g`, then the
  bus slides (spec edge case "Surfaces of low grip", FR-003)

### Implementation for User Story 1

- [x] T021 [US1] [ph 2] Add the Engine rule for the forces across the tyre in
  `implementation/engine.rs`: Classic returns today's path; Depot computes `w` per body per substep
  and, for `w > 0`, each tyre's `F_y` from `depot::tyre` with `κ = 0` (the rolling wheel; R-2,
  phase 2 scope), `F_z` = strut force capped at `achse_maxforce`, `μ_surface` from `C-5`
  (`surface_grip`) per wheel, and `μ_D` from `friction` with the sliding speed of the slip angle
  alone, `v_s = |v| · |tan α'|` (T037 adds `κ` in phase 3) (FR-002, FR-003, FR-004)
- [x] T022 [US1] [ph 2] Advance each tyre's `slip_angle` by `relax` once per substep in the Depot
  rule; reset it to the kinematic angle when the wheel lands or the body crosses `HANDOVER_LOW`
  upwards (data-model TyreState) (FR-005)
- [x] T023 [US1] [ph 2] Blend in `implementation/tyre.rs`: `lateral_start` / `lateral_pass` /
  `lateral_end` apply `(1 − w)` of today's impulses (holding state of `C-7`, `D-3` check) and add
  `w · F_y · h` at the contact point; with `w = 0` the code path is today's exactly; with `w = 1`
  the lateral passes and the holding check are not evaluated (R-6, Principle X)
- [x] T024 [US1] [ph 2] Remove the imposed yaw `v · κ` and sideways velocity above the band: the
  holding state of `C-7` is evaluated only while `w < 1`; on re-entering the band from above it
  starts as "sliding" and re-holds by `C-7`'s rule (data-model transitions) (FR-006)
- [x] T025 [US1] [ph 2] Steerable axles (spec 004): above the band skip `D-7`'s reach
  (`hold_reach`, `SCRUB_FULL_ANGLE`) and `LineHold`, read `hold_reach` only while `w < 1`; `D-5`
  and `D-6` keep setting the angles, whose slip angles now give the scrub (R-8, FR-013)
- [x] T026 [US1] [ph 2] Route loose AI rigid bodies under Depot through the same rule (no second
  path; check that `EngineState::Depot` of a loose AI gets its `TyreState`s) (FR-018)
- [x] T027 [US1] [ph 2] Run T015-T020 and the V3/V4/V5 articulated traces; review joints for
  oscillation (plan risk; `JOINT_PASSES` unchanged); write the predicted delta per changed Depot
  trace for the pull request (`physics-delta`)
- [x] T027a [US1] [ph 2] Re-run `handling --bench` and the in-game `show_fps` drive of T001a on the
  finished phase 2 branch; put the before/after table and the justification in the phase 2 pull
  request; pass at +2 % frame time at most (SC-006, Principle VII)
  - `handling --bench` (release, V6 as a `.bus` plus ten loose copies, 60 s, µs per frame; the
    bench file was run on `origin/main` too, T001 being added at the end of the branch): Depot
    median 149 → 111, p99 about 250 → 170-250; Classic 143-146 → 138-140 (noise, code unchanged).
    The in-game `show_fps` drive is still owed by the maintainer.

**Checkpoint**: US1 tests green; Classic traces identical.

---

## Phase 4: User Story 2 - Locked wheels lose the steering, and a script ABS gives it back (Priority: P1)

**Goal**: wheel spin integrated above the band, longitudinal slip `κ`, combined slip in one force
budget (FR-002, FR-004, FR-009, FR-011).

**Independent test**: braked bend at 50 km/h with and without the test ABS; straight-line stop.

### Tests for User Story 2

- [x] T028 [P] [US2] [ph 3] T7-4 in `physics_model_depot.rs`: V6 steady bend at 50 km/h, full brake,
  no ABS; path curvature < 30 % of commanded within 0.5 s (SC-002)
- [x] T029 [P] [US2] [ph 3] T7-5: same with the test ABS closure of
  [contracts/test-coach.md](contracts/test-coach.md) (releases a wheel's brake while its speed is
  under 80 % of road speed, re-applies above 95 %); curvature ≥ 70 % until stop or exit (SC-002)
- [x] T030 [P] [US2] [ph 3] Straight-line full stop with and without the test ABS; both stop, and
  the stopping distance differs by no more than the peak-to-sliding grip ratio allows (US2
  scenario 3)
- [x] T031 [P] [US2] [ph 3] Unit test for the spin step: a light wheel (`achse_inertia_inv` 0.02)
  under full brake at 1 m/s and at 30 m/s stays stable (no sign flip of `ω`, no oscillation over
  10 substeps) (R-5)
- [x] T032 [P] [US2] [ph 3] Add the T028 and T029 scenarios to `physics_traces.rs`

### Implementation for User Story 2

- [x] T033 [US2] [ph 3] Add `longitudinal_slip(omega, r, v_x)` to `implementation/depot/tyre.rs`:
  `κ = (ω r − v_x) / max(|v_x|, SLIP_SPEED_MIN)`, clamped to [−1, 1] (R-5)
- [x] T034 [US2] [ph 3] Integrate the wheel's spin above the band in `implementation/wheel.rs`: drive
  torque, brake torque (Coulomb, never reversing the wheel) and `−F_x(κ) · r`, with
  `achse_inertia_inv` (0.002 when absent); semi-implicit in `F_x` (slope `∂F_x/∂ω` at the start of
  the substep); below the band `advance_spin` stays as today (R-5, FR-009)
- [x] T035 [US2] [ph 3] Set `RigidWheel::locked` (spin 0 under a brake) and `slipping` (`|κ| >
  κ_sat`, with `κ_sat = μ_D / (2 c_s + μ_D)` of data-model) from the slip above the band, for the
  scripts and the low-speed path; the scripts keep reading `Wheel_RotationSpeed_*` unchanged (data-model Wheel)
  *Done differently:* `slipping` is set while the tyre slides (`SLIDING_GRIP` of its grip) or the
  brake holds the wheel locked; `κ_sat` is where the force leaves its linear part, at half the grip,
  and marked a wheel driven within the grip as slipping, which `C-4`'s share in the band read as
  sliding. The wheel also keeps up with the road's change of speed (only its slip turns by the
  torques), so drive and brakes pass on as under `C-4`.
- [x] T036 [US2] [ph 3] Engine rule for the force along the tyre in `implementation/engine.rs`,
  called by `prepare` in `implementation/tyre.rs`: Depot passes `w · F_x + (1 − w) · F_today`;
  across, T021 now uses the wheel's `κ` (combined slip, one budget); Classic unchanged (FR-002,
  FR-011)
- [x] T037 [US2] [ph 3] Use the sliding speed `v_s = |v| · sqrt(κ² + tan² α')` in `friction` for
  every tyre (FR-004); re-run T010 to confirm `PEAK_SCALE` still holds
- [x] T038 [US2] [ph 3] Run T028-T032 plus every phase 2 test; write the predicted delta for the
  pull request (`physics-delta`)
- [x] T038a [US2] [ph 3] Run `handling --bench` and the `show_fps` drive on `main` (phase 2 merged)
  and on the finished phase 3 branch; put the before/after table and the justification in the
  phase 3 pull request; pass at +2 % frame time at most (SC-006, Principle VII)
  - `handling --bench` on the phase 2 head (#925) and on the phase 3 branch (#930), same bench
    file, three runs each: Depot median 112-115 → 129-131 (the spin step evaluates the law three
    times per wheel), still under `main` before spec 007 (149); Classic 149-153 → 149-152
    (unchanged). Table in [timing.md](timing.md). The in-game `show_fps` drive is still owed by
    the maintainer.

**Checkpoint**: US1 and US2 tests green; Classic traces identical.

---

## Phase 5: User Story 3 - A lifted wheel loses only its own grip (Priority: P2)

**Goal**: tyre forces at the ground with their full arm; no shared holding flag above the band
(FR-007, FR-012).

**Independent test**: ramp steer at rising entry speeds on V6.

### Tests for User Story 3

- [x] T039 [P] [US3] [ph 2] T7-6 in `physics_model_depot.rs`: ramp steer at entry speeds 40 to 80 km/h
  in 2 km/h steps: front wheels turn in 2 s to 13.5° and hold 3 s, throttle off (road-wheel values,
  [contracts/test-coach.md](contracts/test-coach.md)); first wheel lift between 50 and 70 km/h
  (SC-003)
- [x] T040 [P] [US3] [ph 2] In the substep a wheel lifts, the other tyres' forces change only by
  their change of load and slip (compare with `dugoff` called on the traced inputs) (US3 scenario 1)
  - `a_lifted_wheel_leaves_the_other_tyres_to_their_own_slip_v6_coach`: each tyre's last inputs
    and force are kept (`TyreTrace`, read through `RigidBodyInternals::tyre_trace`).

### Implementation for User Story 3

- [x] T041 [US3] [ph 2] Above the band apply tyre forces at the contact point `c.r` with the full arm
  (no `rn.y = 0`) and drop the holding state's roll torque `m · cog.z · v · ω_z`; in the band scale
  each by `w` and `1 − w` (R-7, FR-012) in `implementation/tyre.rs`
- [x] T042 [US3] [ph 2] A wheel with no load passes no force and touches no other tyre's state; the
  `C-7` airborne rule ("a wheel in the air drops the holding state") runs only while `w < 1`
  (FR-007)

**Checkpoint**: US3 tests green.

---

## Phase 6: User Story 4 - The bus stands and creeps as today (Priority: P2)

**Goal**: under 1 m/s nothing changes (FR-008, SC-004).

**Independent test**: the existing standing, parking and full-lock scenarios.

### Tests for User Story 4

- [x] T043 [P] [US4] [ph 2] T7-7 in `physics_model_depot.rs`: V6 parked on 8 % with the parking
  brake for 60 s moves < 1 cm (SC-004)
- [x] T044 [P] [US4] [ph 2] T7-8: full lock at 5 km/h, radius within 2 % of today's (record today's
  radius from `main` in the test) (SC-004)

**Checkpoint**: the existing standing and parking traces of `physics_traces.rs` unchanged; T043,
T044 green. No implementation task: T023's `w = 0` path is today's code.

---

## Phase 7: Polish & cross-cutting concerns

- [x] T045 [ph 4] Gather the timing tables of T027a and T038a (overall: T001a against phase 3) in
  `.ai/specs/007-dugoff-tyres/` and the phase 4 pull request (SC-006)
  - [timing.md](timing.md): the `handling --bench` table from `main` through phase 3, and the
    in-game rounds on `main` and on the integration branch (2026-12-04: median 194 → 198 fps,
    1 % low 164 → 170 fps, `player` stage 0.59-0.72 → 0.58-0.68 ms a frame; SC-006 passes).
- [x] T046 [P] [ph 2] Add an **Unreleased** line to `CHANGELOG.md` for phase 2 (swerve, lifted
  wheel, understeer)
- [x] T046a [P] [ph 3] Add an **Unreleased** line to `CHANGELOG.md` for phase 3 (locked wheels,
  script ABS)
- [x] T047 [ph 2] Maintainer in game after phase 2 merges: quickstart Q1, Q4, Q5 with a steering
  wheel; tune `STEER_COMPLIANCE` only if the bus feels too loose or stiff (plan risk), before
  phase 3 starts. *Done 2026-12-04 on the integration branch (phases 2 and 3 with the review
  fixes): Q4 and Q5 pass, `STEER_COMPLIANCE` kept; Q1 passes in the physics log (inner front wheel
  off the ground at 5.4 to 6.1 m/s², 62 to 64 km/h, no tyre sliding) but the lift is too small to
  see in game.*
- [x] T048 [ph 4] Maintainer in game after phase 3 merges: quickstart Q2, Q3 (SC-007); findings go to
  `fix/` pull requests with their failing test. *Done 2026-12-04: both pass, no finding.*
- [x] T049 [ph 4] Update the statuses in `docs/physics/depot-model.md` (`D-8`) with the in-game results
  of T047-T048 and the performance of T045. *The in-game frame rate is in
  [timing.md](timing.md).*
- [x] T050 [ph 2] Before the phase 2 pull request: `cargo test --workspace`, `cargo build --release`,
  `scripts/physics-trace-diff.sh origin/main` (Classic all identical, SC-005), rustfmt 100 cols
  - *`cargo test -p omsi-sim`, the trace diff (Classic identical) and rustfmt before each pull request;
    the workspace tests and the release build by CI (`windows-workspace`, `quality`) on #934, the
    head of the integration branch, and the maintainer's release build of `605e53d7`.*
- [x] T050a [ph 3] The same checks before the phase 3 pull request

---

## Dependencies

- **Setup (T001-T002)**: T001 is the first commit of ph 2, T001a right after it, before any physics
  change.
- **Foundational**: T003-T006 (ph 1, docs) block ph 2. T007 before T008; T008 before T009-T011;
  T012-T014 before every story test.
- **US1 (ph 2)**: needs the foundational phase. T015-T020 can be written first in parallel; T021
  before T022-T026.
- **US3 (ph 2)**: same pull request as US1; T041 after T023, T042 after T024.
- **US4 (ph 2)**: same pull request; its tests guard T023's `w = 0` path.
- **US2 (ph 3)**: needs ph 2 merged and T047's in-game check. T033 before T034-T036; T037 after T036.
- **Polish**: T046, T050 with ph 2; T046a, T050a with ph 3; T045, T048, T049 after ph 3 merges.
- **Timing**: T027a closes ph 2, T038a closes ph 3; T045 only gathers them.

## Parallel examples

- ph 1: T005 alongside T003-T004.
- ph 2 foundational: T010, T011 together after T008; T013, T014 with T012.
- US1/US3/US4 tests: T015-T020b, T039-T040, T043-T044 together before T021.
- US2 tests: T028-T032 together before T033.

## Implementation strategy

1. MVP = ph 1 + ph 2: US1, US3, US4 playable (a quick swerve lags and runs wide, a lifted wheel
   loses only its own grip, standing unchanged).
2. Maintainer's in-game check of the understeer (`STEER_COMPLIANCE`, T047) before ph 3.
3. ph 3 adds US2 (locked wheels, script ABS).
4. ph 4 closes with performance and in-game results.
5. Each phase is one pull request; each keeps `cargo test --workspace` green and every Classic trace
   identical.
