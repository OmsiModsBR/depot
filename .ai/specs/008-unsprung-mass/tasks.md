---
description: "Tasks for unsprung mass, tyre spring and suspension types in Project Depot Physics"
---

# Tasks: Unsprung mass, tyre spring and suspension types in Project Depot Physics

**Input**: design documents in `.ai/specs/008-unsprung-mass/` ([plan](plan.md), [spec](spec.md),
[research](research.md), [data model](data-model.md), [quickstart](quickstart.md),
[contracts](contracts/))

**Prerequisites**: plan.md, spec.md (clarified 2026-12-03 and 2026-12-04), research.md,
data-model.md, contracts/

**Tests**: requested by the spec (SC-001 to SC-009 and SC-011 to SC-015 are automated) and by the
constitution (Principle VI: tests in each crate's `tests/`, never in `src/`; what a test needs from
`src/` comes through the `testing` module behind `test-support`). Every model test names what it
checks in its doc comment (`/// Checks: D-10`, and the T8-n id of
[contracts/test-bus.md](contracts/test-bus.md)).

**Organization**: by user story, as Spec Kit asks. Each task also names its **delivery phase** of the
plan (`[ph N]`): one pull request per phase on its own branch (`docs/unsprung-mass-model`,
`feat/suspension-entries`, `feat/unsprung-axles`, `feat/suspension-types`,
`docs/unsprung-mass-results`). A phase's pull request holds every task tagged with it, whatever
story the task serves.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1..US4 of the spec; setup, foundational and polish tasks carry none
- **[ph N]**: the plan's delivery phase (1-5)

## Path conventions

Rust workspace: `crates/<crate>/src/` for code, `crates/<crate>/tests/` for tests, `docs/` for public
documents. Physics paths below are under `crates/omsi-sim/src/physics/`; `omsi-sim` test paths under
`crates/omsi-sim/tests/`.

---

## Phase 1: Setup (baseline, no code)

**Purpose**: the numbers later phases are compared against.

- [x] T001 [ph 3] As the first commit of the phase 3 branch, before any physics change, make sure
  `crates/omsi-sim/examples/handling.rs` has a `--bench` option (spec 007 phase 2 adds it; if that has
  not landed, add it here: player's V5 plus 10 loose bodies, 60 simulated seconds, wall time per
  physics step, median and 99th percentile) and record the baseline for T034a (SC-009, Principle VII).
  It sits here because every later timing compares against it, though it ships with phase 3
- [x] T002 [P] [ph 3] Run `scripts/physics-trace-diff.sh origin/main` on a clean branch to confirm
  the trace harness reports all identical before the work starts (SC-001 baseline)

**Checkpoint**: baseline timing and a clean trace diff exist.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the model document, the OMSI 2 check of the new entries, the file entries, the script
variable, the domain types and the test vehicles. No vehicle behaviour changes; every trace stays
identical.

### Model document and OMSI 2 check (ph 1)

- [x] T003 [ph 1] Write `D-10. Unsprung axles, tyre springs and suspension types` in
  `docs/physics/depot-model.md` as [contracts/model-doc.md](contracts/model-doc.md) lays out
  (inputs, outputs, module, basis, status *planned*; equations of research R-2, R-7 to R-10, R-13;
  constants table from [data-model.md](data-model.md); "What it means"), and add its Index row
- [x] T004 [P] [ph 1] Add the `C-3` note in `docs/physics/common-model.md` (under Project Depot
  Physics `D-10` replaces the strut's lower end) and the `D-1` / `D-2` notes in
  `docs/physics/depot-model.md` (nominal load `P0`; payload on the sprung body)
- [ ] T005 [ph 1] Maintainer, in OMSI 2: copy a stock bus, add `[depot_design_travel]`,
  `achse_suspension` and `achse_steel_share` as in [contracts/bus-entries.md](contracts/bus-entries.md);
  the copy loads and drives as the unmodified one (same stance, same info-bar axle loads). Record
  the result in the phase 1 PR; if it fails, stop and revise R-11 / R-12 before phase 2

### File entries and script variable (ph 2)

- [x] T006 [ph 2] Add `SuspensionType` (`Air`, `Mixed`, `Leaf`, `Coil`, `LeafCoil`) and the fields
  `Axle::suspension`, `Axle::steel_share` in `crates/omsi-vehicle/src/vehicle.rs`; read
  `achse_suspension` and `achse_steel_share` in the `[newachse]` loop beside `achse_steer_*`, with
  the rules of research R-12 (unknown word → `None` + log; share clamped to 0..1 + log; share on a
  non-mixed axle ignored + log; given twice → first kept + log)
- [x] T007 [ph 2] Add `Vehicle::design_travel` and read the `[depot_design_travel]` section in
  `crates/omsi-vehicle/src/vehicle.rs` (one value line in metres, decimal comma accepted;
  `0 ≤ t0 < 0.24` else `None` + log with file and line; twice → first kept + log) (research R-11)
- [x] T008 [P] [ph 2] Tests in `crates/omsi-vehicle/tests/suspension_entries.rs` (T8-15): every type
  word in any case, missing entries, unknown word, share out of range and on a non-mixed axle, design
  travel valid / comma / negative / 0.24 / not a number / twice; each invalid case logs once and
  never panics
- [x] T009 [ph 2] Write `Axle_DesignTravel_{a}` before each script frame in
  `crates/omsi-sim/src/vehicle.rs` (player) and `crates/omsi-sim/src/vehicle/coupled/articulation.rs`
  and `vehicle/coupled/trailer.rs` (sections), resolved with `program.var` like the other `Axle_*`
  names; it reads 0 until phase 4 fills it (research R-15)
- [x] T010 [P] [ph 2] Test in `crates/omsi-sim/tests/suspension_scripts.rs` (as
  `steer_axle_scripts.rs` does for spec 004): a script that writes `Axle_DesignTravel_0` sees the
  game's value again on the next frame; an undeclared name changes nothing (T8-16, first half)
- [x] T011 [ph 2] Run `scripts/physics-trace-diff.sh` (every trace identical) and add the
  **Unreleased** line to `CHANGELOG.md` (new optional entries, no effect yet)

### Domain types and test vehicles (ph 3)

- [x] T012 [ph 3] Add the `D-10` constants of [data-model.md](data-model.md) to
  `domain/params.rs`, each with its basis in the doc comment (physics / estimate / tuned)
- [x] T013 [ph 3] Add `domain/suspension.rs` with `SuspensionLaw` (`Linear`, `Leaf`, `Air`, `Mixed`)
  and the side state fields on `RigidWheel` in `domain/wheel.rs` (`law`, `unsprung`, `tyre_k`,
  `tyre_c`, `tyre_deflection0`, `travel`, `travel_rate`, `leaf_friction`); export
  through `domain/mod.rs`
  *(done: `SuspensionLaw` with `Linear`, `Leaf`, `Air`, `Mixed { steel_share }`; the side state on
  `RigidWheel` (`law`, `unsprung`, `tyre_k`, `tyre_c`, `leaf_friction`), `compression` /
  `compression_rate` kept as the travel and its rate; `P0` and `δ_0` follow `rest_load`, which a
  train's joints change after the body is built)*
- [x] T014 [ph 3] Add `sprung_mass`, `sprung_inertia`, `sprung_cog`, `design_travel` to `RigidBody` in
  `domain/body.rs`; Classic bodies set them equal to the whole body's (no effect)
  *(phase 3: `axle_mass` and `axle_inertia` on `RigidBody`, the sprung values derived from them;
  `[cog]` is kept and each side's weight is given back where the side is, which stands the body
  the same; the design travel is on each side, `RigidWheel::design_travel`)*
- [x] T015 [P] [ph 3] Unsprung mass defaults (research R-6) in `implementation/spec.rs`: kind from
  steered / driven / twin (spec 007's width rule), scaled by rated load, clamped to 200..2500 kg +
  log; expose through `testing`
- [x] T016 [P] [ph 3] V1 variants (no entry, `air`, `leaf`, `mixed` 0.5, with 1.15 Hz / 1.8 Hz
  springs) built by one helper in `crates/omsi-sim/tests/support/vehicles.rs`, plus
  `[depot_design_travel]` on demand ([contracts/test-bus.md](contracts/test-bus.md))
  *(done: `v1_tuned(hz, zeta)` and `v1_typed(kind, hz, design_travel)`)*
- [x] T017 [P] [ph 3] Two-stage closed forms (body bounce, pitch and roll on suspension in series with
  tyres; axle hop `sqrt((k + k_t) / m_s)`) in `crates/omsi-sim/tests/support/closed_form.rs`

**Checkpoint**: entries parsed and validated, script variable in place, domain ready; traces identical.

---

## Phase 3: User Story 1 - A bump hits the axle first, then the body (Priority: P1) 🎯 MVP

**Goal**: under Project Depot Physics each side of each axle moves on its tyre spring under the
strut; the body feels the road only through the strut.

**Independent Test**: V1 at 30 km/h over a 5 cm step up and down (T8-1).

### Tests for User Story 1

- [x] T018 [P] [US1] [ph 3] T8-1 in `tests/physics_model_depot.rs`: axle hop 8–15 Hz, decays to a
  tenth within 0.5 s, body peak vertical acceleration at the driver's seat lower than today's
  (today's value taken from the `main` baseline trace) (SC-002 hop, SC-003)
- [x] T019 [P] [US1] [ph 3] T8-14: Classic runs of every existing scenario identical, through
  `scripts/physics-trace-diff.sh` and a Classic copy of T8-1 in `tests/physics_model_depot.rs`
  (US1 scenario 2, SC-001)

### Implementation for User Story 1

- [x] T020 [US1] [ph 3] Add `implementation/depot/suspension.rs`: tyre force
  `max(0, k_t · δ + c_t · δ̇)` capped at `achse_maxforce`, strut force for `SuspensionLaw::Linear`
  (today's `k · sf · s` + damper, limited to `[0, achse_maxforce]`), the side's implicit step and the
  stop at `BUMP` (research R-2, R-13); register in `depot/mod.rs`
- [x] T021 [US1] [ph 3] Add the rule `Engine::strut` in `implementation/engine.rs`: Classic runs
  today's strut code unchanged; Depot calls `depot::suspension`. Move today's strut lines of
  `implementation/suspension.rs` into the Classic branch byte for byte (R-16)
- [x] T022 [US1] [ph 3] In `implementation/suspension.rs`, under Depot, hand the tyre force (not the
  strut force) to `Contact::grip`, `w.load` and the step push, and the strut force to the body's
  force and torque; `compression` / `compression_rate` become `travel` / `travel_rate` (FR-003,
  FR-009, FR-012)
- [x] T023 [US1] [ph 3] Build the laws and side state in `implementation/body.rs`
  (`RigidBody::for_engine`): unsprung masses (T015), tyre stiffness single/twin and `c_t`, `δ_0`
  from the side's empty rest load (research R-5), `SuspensionLaw::Linear` for every axle in this phase
- [x] T024 [US1] [ph 3] Rest placement in `RigidBody::place` and `place_train` (`implementation/body.rs`,
  `implementation/train.rs`): each side at `s_rest`, rate 0; the linear law takes the side's own
  weight off the strut so a bus stands where `D-1` stands it today (research R-14)
- [x] T025 [US1] [ph 3] Wheel in the air: tyre force 0, the side hangs on its strut and weight down
  to `−DROOP`, comes back without a bounce larger than the drop (edge case) in
  `depot/suspension.rs`

- [x] T025a [US1] [ph 3] Loose AI under Depot (FR-015): a loose AI body built with the Depot engine
  gets the same side state and laws as the player's (`RigidBody::for_engine`, no separate path); test
  in `tests/physics_model_depot.rs` with a loose V1 copy over the T8-1 step (axle hop present) and a
  check that the kinematic AI on its route (`DA-*`) traces stay identical in `tests/ai_traces.rs`

**Checkpoint**: T018, T019 and T025a pass; the axles hop, the body is filtered, Classic identical.

---

## Phase 4: User Story 2 - The body moves as a real bus does, with physical values (Priority: P1)

**Goal**: pitch, roll and bounce follow the two-stage model with the axles' mass taken out of the
body.

**Independent Test**: V1 kicked in pitch and roll at rest; braking stop at 2.5 m/s² (T8-2, T8-5).

### Tests for User Story 2

- [x] T026 [P] [US2] [ph 3] T8-2 in `tests/physics_model_depot.rs`: pitch and roll within 10 % of the
  closed form (T017), bounce 1.0–1.5 Hz for calculator values (SC-002)
- [x] T027 [P] [US2] [ph 3] T8-5: 2.5 m/s² stop and 0.3 g bend, no tyre load reaches 0, stop and
  bend end within 2 % of today (SC-006)
- [x] T028 [P] [US2] [ph 3] T8-3: V1 and V5 without entries stand within 5 mm and 0.05° of today's
  pose (SC-004); T8-11: V1 with no entries equals the unsprung model alone (SC-014); a file with an
  axle whose unsprung mass falls out of range and a `[momentofintertia]` below the axles' share
  logs one line each, uses the clamp and the floor, and never panics (edge cases, Principle IV)

### Implementation for User Story 2

- [x] T029 [US2] [ph 3] Sprung body in `implementation/body.rs`: translation along the body's up axis
  with `sprung_mass`, along and across with `[mass]`; pitch and roll with `sprung_inertia`, yaw with
  the file's; `sprung_cog`; floor `INERTIA_FLOOR_SHARE` + log (research R-4, FR-005, FR-006)
- [x] T030 [US2] [ph 3] `D-2` payload adds to the sprung body only (`depot/load_share.rs::loaded_body`
  takes the sprung values), axles unchanged; `D-4` keeps working from the sprung mass
- [x] T031 [US2] [ph 3] Side acceleration term `a_up` (the body's acceleration along its up axis at
  the attachment, gravity included, from the last substep) in `depot/suspension.rs` (R-2)

**Checkpoint**: T026–T028 pass.

---

## Phase 5: User Story 3 - The wheels move against the body (Priority: P2)

**Goal**: scripts and drawn wheels show the axle's own motion.

**Independent Test**: one front wheel on a 15 cm kerb; body leaning in a steady bend (T8-6).

### Tests for User Story 3

- [x] T032 [P] [US3] [ph 3] T8-6 in `tests/physics_model_depot.rs`: kerb climbed at walking pace,
  head-on is a wall, axle rolls with the kerb and more than the body; in a steady bend the axle rolls
  less than a tenth of the body; `Axle_Suspension` = −travel (SC-007, US3 scenarios)

### Implementation for User Story 3

- [x] T033 [US3] [ph 3] `Axle_Suspension_{a}_{s}` reads `−travel` under Depot in
  `crates/omsi-sim/src/vehicle.rs` and `vehicle/coupled/articulation.rs` (FR-010, FR-011: the drawn
  wheels follow through the model's existing `Axle_Suspension` animations)
- [x] T034 [US3] [ph 3] Stability: T8-4 (flat 50 km/h after each scenario, below 1 mm in 3 s) and T8-7
  (V1, V5, V9 at 20–300 fps, 0.5 s spikes, pauses) in `tests/physics_model_depot.rs` (SC-005, SC-008);
  plus the edge cases: a wheel dropped 10 cm off an edge comes back without a bounce larger than the
  drop, and a 30 cm step at speed never takes the travel past `BUMP` (0.24 m) (T025, T020 stop)
- [x] T034a [US3] [ph 3] Timing after the phase with `handling --bench` against T001, both numbers in
  the PR body (SC-009, Principle VII)
- [x] T035 [US3] [ph 3] Update `D-10` status (phase 3 part implemented) in
  `docs/physics/depot-model.md`, **Unreleased** line in `CHANGELOG.md`, PR with label `physics-delta`
  and the predicted delta

**Checkpoint**: phase 3 PR complete: US1–US3 work with today's strut law on every axle.

---

## Phase 6: User Story 4 - An air-suspended bus stands at its height with soft springs (Priority: P1)

**Goal**: the type entries select the strut law; air and mixed sides stand at the design travel,
scripts level and kneel through `Axle_Springfactor`, leaves have friction.

**Independent Test**: V1-air empty at sf 1, +3 t, sf raised, sf 0.55; V1-leaf small and large
inputs; V1 with no entry (T8-8 to T8-13).

### Tests for User Story 4

- [x] T036 [P] [US4] [ph 4] T8-8: V1-air at sf 1 with springs 0.9–1.8 Hz, every strut at
  0.118 ± 0.005 m (SC-011)
- [x] T037 [P] [US4] [ph 4] T8-9: sf 0.55 drops `0.45 · P0 / k` ± 5 %, back to 0.118; +3 t at sf 1
  sinks `ΔW / k` and the engine does not lift it (SC-012, FR-021)
- [x] T038 [P] [US4] [ph 4] T8-10: V1-leaf, small sine below breakaway moves < 1 mm, large one shows a
  loop of width `2 · F_c` ± 10 % (SC-013)
- [x] T039 [P] [US4] [ph 4] T8-12: `[depot_design_travel]` 0.08 and 0.15 → struts at that travel
  ± 5 mm; T8-13: V1-mixed stands at t0 and only the air part drops at sf 0.55 (SC-015, FR-023)
- [x] T040 [P] [US4] [ph 4] T8-16 second half in `tests/suspension_scripts.rs`: `Axle_DesignTravel_{a}`
  reads `−t0` on air and mixed axles, 0 on others (FR-025)

### Implementation for User Story 4

- [x] T041 [US4] [ph 4] Laws `Air` (research R-7, `P0 = P_rest_side − m_s · g`), `Leaf` (R-9, Fancher
  envelope, `F_c = LEAF_FRICTION_SHARE · P_rest_strut`, `β = LEAF_BETA`) and `Mixed` (R-10,
  `k_steel = min(share · P0 / t0, k)` + log when it bites) in `depot/suspension.rs`; `Coil` and no
  entry stay `Linear`, `LeafCoil` is `Leaf`
- [x] T042 [US4] [ph 4] Pick each side's law from `Axle::suspension` / `steel_share` and `t0` from
  `Vehicle::design_travel` (else `DESIGN_TRAVEL_REF`) in `implementation/body.rs`; a design travel on
  a vehicle without air or mixed axles changes nothing
- [x] T043 [US4] [ph 4] Rest placement for air and mixed sides at `t0` in
  `RigidBody::place` (research R-14)
- [x] T044 [US4] [ph 4] Fill `Axle_DesignTravel_{a}` with `−t0` on air and mixed axles (T009's writer)
- [x] T045 [US4] [ph 4] Timing after the phase with `handling --bench` against T001 in the PR
  (SC-009); `D-10` status, **Unreleased** line in `CHANGELOG.md` (air buses stand at the design
  travel; `[depot_design_travel]` per vehicle), PR with `physics-delta`

**Checkpoint**: phase 4 PR complete: US4 works; buses without entries unchanged.

---

## Phase 7: Polish & cross-cutting concerns (ph 5)

- [x] T046 [ph 5] Calculator (`/mnt/project-files/depot-fisica-calculadora/calculadora-fisica-depot.html`,
  project file, not in the repo): unsprung mass per axle (research R-6), two-stage frequencies, type
  and steel share per axle written as `achse_suspension` / `achse_steel_share`, optional design travel
  field written as `[depot_design_travel]`, mixed split with it (FR-017)
- [x] T047 [ph 5] Maintainer in game ([quickstart.md](quickstart.md) items 2–5): Mi5 air at 1.15 Hz
  stands level, kneels ~8 cm and returns; design travel 0.08 raises it ~4 cm; ride over speed table,
  kerb and braking stop no longer too firm (SC-010); Classic unchanged
- [x] T048 [ph 5] `docs/unsprung-mass-results`: performance table from T034a and T045, in-game results
  from T047, `D-10` status *implemented* with what the game showed, in
  `docs/physics/depot-model.md` and this folder's `quickstart.md`

---

## Dependencies & execution order

- **ph 1** (T003–T005) first: T005 (OMSI 2 check) gates ph 2.
- **ph 2** (T006–T011) after T005; independent of physics.
- **ph 3** (T001, T002, T012–T035) after ph 2 merges: foundation T012–T017, then US1 (T018–T025a),
  then US2 (T026–T031) and US3 (T032–T035). US2 and US3 need US1's side state.
- **ph 4** (T036–T045) after ph 3 merges; US4 needs the side state and the entries.
- **ph 5** (T046–T048) after ph 4 merges.
- Spec 007 (Dugoff) is independent: whichever lands second hands the tyre spring's force to `D-8`
  as its load (FR-009) and re-runs its trace diff.

### Parallel opportunities

- ph 1: T003 and T004 (different documents).
- ph 2: T008 and T010 (tests) beside T006/T007 and T009.
- ph 3: T015, T016, T017 together; T018 and T019; then T026, T027, T028; T032 with T034's tests.
- ph 4: T036–T040 (tests) together before T041.

### Parallel example (US4)

```text
T036 T8-8 air height      T037 T8-9 kneel and load      T038 T8-10 leaf friction
T039 T8-12/T8-13 design travel and mixed               T040 T8-16 script variable
```

## Implementation strategy

- **MVP**: ph 1 + ph 2 + ph 3 (US1–US3): the axles move under every bus, no bus changes its stance.
  The maintainer drives it in game before ph 4, as the plan's risk table asks (the removed wheel-mass
  model floated).
- **Increment**: ph 4 (US4) fixes the low air buses; ph 5 closes with the calculator and results.
- Every code phase: `cargo test --workspace`, `cargo build --release`, trace diff, timing before and
  after in the PR body.
