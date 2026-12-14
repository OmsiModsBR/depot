---
description: "Tasks for beam axle roll in Project Depot Physics"
---

# Tasks: Beam axle roll in Project Depot Physics

**Input**: design documents in `.ai/specs/010-beam-axle-roll/` ([plan](plan.md), [spec](spec.md),
[research](research.md), [data model](data-model.md), [quickstart](quickstart.md),
[contracts](contracts/))

**Prerequisites**: plan.md, spec.md (clarified 2026-12-09), research.md, data-model.md, contracts/

**Tests**: requested by the spec (SC-001 to SC-008 are automated) and by the constitution (Principle
VI: tests in each crate's `tests/`). Every model test names what it checks in its doc comment
(`/// Checks: D-11`, and the T10-n id of [contracts/test-bus.md](contracts/test-bus.md)).

**Organization**: by user story. Each task names its delivery phase (`[ph N]`): one pull request per
phase (`docs/beam-axle-model`, `feat/beam-axle-entries`, `feat/beam-axle-roll`,
`feat/suspension-type-required`, `docs/beam-axle-results`).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1..US4 of the spec; setup, foundational and polish tasks carry none
- **[ph N]**: the plan's delivery phase (1-5)

Physics paths are under `crates/omsi-sim/src/physics/`; `omsi-sim` test paths under
`crates/omsi-sim/tests/`.

---

## Phase 1: Setup (baseline, no code)

- [x] T001 [ph 3] As the first commit of the phase 3 branch, record the `--bench` baseline of
  `crates/omsi-sim/examples/handling.rs` (V5 plus 10 loose bodies) for T031 (SC-008)
- [x] T002 [P] [ph 3] Run `scripts/physics-trace-diff.sh origin/main` on a clean branch: all
  identical (SC-001 baseline)

**Checkpoint**: baseline timing and a clean trace diff exist.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: model document, OMSI 2 check, file entries, domain type, test vehicles. No behaviour
changes.

- [x] T003 [ph 1] Add `D-11` (status planned) to `docs/physics/depot-model.md` per
  [contracts/model-doc.md](contracts/model-doc.md): inputs, outputs, module, basis, equations,
  default tables of research R-4 to R-7
- [x] T004 [ph 1] In `docs/physics/depot-model.md` `D-10`: replace "Without a type entry ... the
  linear law" with the required type and the `air` fallback (planned under `D-11`)
- [x] T005 [P] [ph 1] In `.ai/specs/008-unsprung-mass/spec.md` mark FR-018 superseded by spec 010
  FR-007 (one line)
- [ ] T006 [ph 1] Maintainer: OMSI 2 load check of a stock bus copy with the five entries on every
  axle ([contracts/bus-entries.md](contracts/bus-entries.md)); record the result in this file
- [x] T007 [ph 2] Parse `achse_spring_track`, `achse_roll_centre`, `achse_antiroll`,
  `achse_rebound_share` into `Axle` (`Option<f32>`) in `crates/omsi-vehicle/src/vehicle.rs`, beside
  `achse_suspension`; a bad number leaves `None`
- [x] T008 [P] [ph 2] T10-11 in `crates/omsi-vehicle/tests/suspension_entries.rs`: each entry, any
  case, missing, bad number, positional `[newachse]` unaffected
- [x] T009 [ph 3] Add `BeamAxle` (data-model) in `physics/domain/beam_axle.rs`, export from
  `physics/domain/mod.rs`; `RigidBody.beams: Vec<BeamAxle>` in `physics/domain/body.rs`
- [x] T010 [P] [ph 3] Add the `D-11` ranges and type default constants (research R-4 to R-7, each
  `*estimated*`) to `physics/domain/params.rs`
- [x] T011 [P] [ph 3] Add `v1_physical(kind, hz, zeta)` (physical inertia `[130, 13, 128]`) and the
  bend/let-go manoeuvre helper to `tests/support/vehicles.rs` and `tests/support/manoeuvre.rs`

**Checkpoint**: entries parse; domain type exists; traces identical.

---

## Phase 3: User Story 1 - A leaf-sprung bus sways as a real one does (Priority: P1) 🎯 MVP

**Goal**: spring track lever, anti-roll bar and roll centre act where an axle gives them.

**Independent Test**: V1 leaf with entries through the bend and let-go (quickstart item 2).

- [x] T012 [US1] [ph 3] Build `BeamAxle`s in `fit_axles` (`implementation/depot/suspension.rs`):
  pair the sides, tyre track from attach points, entries resolved and clamped (data-model), one log
  line per vehicle for clamps
- [x] T013 [US1] [ph 3] In `implementation/depot/beam_axle.rs` (NEW): spring travel and rate from the
  two sides' travel at `t_s` (R-3), strut force through the side law, lever back to the sides and
  body force at `±t_s/2`
- [x] T014 [US1] [ph 3] Step sides by axle pair in `implementation/suspension.rs` `wheel_contacts`
  through the engine rule (`implementation/engine.rs`); Classic path unchanged
- [x] T015 [US1] [ph 3] Anti-roll bar moment `K_bar·(φ_body − φ_a)` on body and sides in
  `depot/beam_axle.rs`, taken inside the implicit side step (R-10)
- [x] T016 [US1] [ph 3] Roll centre: in `implementation/tyre.rs` apply each tyre's side force to the
  body at `h_rc`; add `±F_y·h_rc/t_t` to the axle's two tyre balances (R-4)
- [x] T017 [P] [US1] [ph 3] T10-1 in `tests/physics_beam_axle.rs`: neutral entries equal `D-10` frame
  for frame
- [x] T018 [P] [US1] [ph 3] T10-7 in `tests/physics_beam_axle.rs`: wheel lift at the closed form
- [x] T019 [P] [US1] [ph 3] Leaf with explicit entries (R-4..R-6 leaf values) in
  `tests/physics_beam_axle.rs`: roll per g and let-go within T10-3/T10-4 bounds

**Checkpoint**: entries work; files without them unchanged.

---

## Phase 4: User Story 3 - The damper holds the rebound (Priority: P2)

**Goal**: bump/rebound split and the damping part that may pull.

- [x] T020 [US3] [ph 3] Split `achse_daempfer` into bump `2c(1−r)` and rebound `2c·r` by the
  spring's rate sign in `depot/beam_axle.rs`; the damping part may take the strut below zero on axles
  with a share, the spring part keeps `[0, F_max]` (FR-006)
- [x] T021 [P] [US3] [ph 3] T10-6 in `tests/physics_beam_axle.rs`: rise slower than fall within 10 %
- [x] T022 [P] [US3] [ph 3] T10-9 in `tests/physics_beam_axle.rs`: 20–300 fps, pauses, 0.5 s spikes

---

## Phase 5: User Story 2 - An air-sprung bus does not lean like a boat (Priority: P1)

**Goal**: type required, defaults by type for every axle (FR-007, FR-018).

- [x] T023 [US2] [ph 4] In `depot/suspension.rs` `fit_laws`: `None` maps to `Air` with one log line
  per vehicle; `Linear` only for `coil`; remove the "no entry" branch (R-8)
- [x] T024 [US2] [ph 4] Resolve missing entries from the type defaults in `fit_axles` (T012)
- [x] T025 [P] [US2] [ph 4] T10-2..T10-5 in `tests/physics_beam_axle.rs` for leaf, air, mixed with
  defaults only
- [x] T026 [P] [US2] [ph 4] T10-8 in `tests/physics_beam_axle.rs`: missing type runs as air, one log
  line; clamps logged
- [x] T027 [US2] [ph 4] Rewrite T8-11 in `tests/physics_suspension_laws.rs` (no entry now air) and
  any `D-10` test that relied on the linear "no entry" law
- [x] T028 [US2] [ph 4] Regenerate the Depot traces in `tests/physics_traces.rs`; list each moved
  trace with its type and reason in the PR (T10-10); Classic identical

**Checkpoint**: every Depot axle has a type; defaults act.

---

## Phase 6: User Story 4 - The calculator writes the new values (Priority: P2)

- [x] T029 [US4] [ph 5] Calculator (`/mnt/project-files/depot-fisica-calculadora/`, outside the
  repo): per-axle fields for the four entries prefilled by type, always write `achse_suspension`,
  show roll per g and roll/bounce ratio (R-12)
- [x] T030 [US4] [ph 5] Check the calculator's roll values against T025's engine values within 10 %
  (SC-007)

---

## Phase 7: Polish & cross-cutting

- [x] T031 [ph 4] Timing before/after against T001 in the phase 3 and phase 4 PRs (SC-008, +2 %)
- [x] T032 [P] [ph 3] `CHANGELOG.md` Unreleased line (phase 3: entries); [ph 4] second line (type
  required, every Depot bus changes, mods without the type run as air)
- [ ] T033 [ph 5] In-game checks of [quickstart.md](quickstart.md) items 2–5 by the maintainer
  (SC-009); record them
- [x] T034 [ph 5] `docs/physics/depot-model.md` `D-11` status implemented, results and timing

---

## Dependencies

- T003–T006 (ph 1) before ph 2; T006 gates ph 2.
- T007 before T012; T009, T010 before T012; T012 before T013–T016, T020; T013 before T014.
- Phase 3 (US1, US3 code) before phase 4 (US2); US4 after US2.

## Parallel examples

- T008 with T009/T010/T011 (different files).
- T017, T018, T019, T021, T022 together once T013–T016, T020 land.

## Implementation strategy

MVP = phases 1–3 (US1 + US3 on buses that carry the entries): no existing vehicle changes. Phase 4
(US2) is the visible change for every Depot bus and needs the maintainer's in-game check (T033)
before phase 5 closes the feature.

## Phase 3 notes (feat/beam-axle-roll)

- T001 / T031 (phase 3 part): `handling --bench` on a leaf V1 `.bus` with `[depot_physics]` (calculator
  springs 1.8 Hz, physical inertia) and the same file with the four entries on both axles, ten loose
  copies, no-LTO release build. Before: 100.1–101.5 µs median (both files). After: 100.2–102.0 µs
  without entries, 104.4–104.9 µs with them (+3–4 % of the physics step on a bus with beams; noise
  between runs is about ±1.5 %).
- T002 / T10-10 (phase 3 part): `scripts/physics-trace-diff.sh` against the phase 2 head: all 188
  traces identical (no trace vehicle has the entries).
- T010: only the ranges were added; the type defaults are phase 4's (T023), where they are used.
- T018 (T10-7): checked as the statics of the whole bus in a steady bend (tyre loads less the axles'
  weight about `[cog]` against the pull at its height, 5 %): a wheel-lift threshold per axle depends
  on the roll stiffness split between axles and has no closed form for V1. A roll centre's moment
  handed to the tyres the wrong way misses it by about its own size (the leaf coach: 1.8 %).
- T019: with the R-4..R-6 leaf defaults (bar 1.2 × front, 0.1 × rear) V1 rolls about 10°/g, above
  SC-002's 8°/g (the springs alone at 0.80/0.97 m give 34°/g; OMSI's lever 4.8°/g). The test uses
  bars of 3 × and 2 × the springs' roll stiffness (4.5°/g). Phase 4 must revisit R-6 (stiffer bars on
  both axles, as Kong's coach has). The let-go overshoot of T10-4 (35 % with these entries, 13 % for
  plain `D-10`) is driven by the tyres' force reversing before the yaw rate (it does not change with
  the dampers' ratio); T019 checks only that the roll is under 0.1° within 3 s. SC-003 stays open for
  phase 5.
- T021 (T10-6): checked on a kicked standing V1 (`coil`, ζ 0.25): each half swing decays by its own
  damping, so the rebound / bump decrement ratio is the closed form's (the stop of the contract
  mixes pitch into the heave).

## Phase 4 notes (feat/suspension-type-required)

- T023, T024: every axle with two sides is a beam; an entry it lacks takes its type's and role's
  default (`depot/beam_axle.rs` `Role`, values in `domain/params.rs`). `None` runs as `Air` with one
  log line per vehicle; `coil` keeps the linear law.
- T025: T10-2 (`the_defaults_leave_the_rest_pose`: leaf, air, mixed within 5 mm and 0.05° of neutral
  entries), T10-3 (`every_type_rolls_within_the_targets_on_its_defaults`: leaf 4.5, coil 5.0, air 5.5,
  mixed 3.1, none 5.5°/g; settled within 0.1° 3 s after the let-go). T10-4 (overshoot <= 20 %) not
  met: 34 % (leaf) to 60 % (air) past upright after the let-go, from the tyres' side force reversal;
  SC-003 stays open for phase 5. R-6's bars (1.2 / 0.1 steel, 1.0 air) gave about 10°/g: raised to
  3.0 / 2.0 / 2.0 steel and 2.4 / 1.8 / 1.0 air (steered / driven / other; steerable none).
- T026: `no_entry_is_air_and_coil_the_linear_law` (T8-11 rewritten): an axle without a type runs the
  air law, bit for bit as one typed `air`. The log line is not checked by a test (the crate has no
  log capture in its tests).
- T027: `D-10` closed-form tests build their buses through `support::vehicles::d10` (type `coil` where
  none, neutral beam entries); the roll closed form adds the body's swing about the roll centre on
  the road (`m h²`, `m g h`). `an_axle_without_a_type_reads_the_air_travel_and_the_game_rewrites_it` (`tests/suspension_scripts.rs`) reads the air design travel
  0.118 m on untyped axles.
- T028 / T10-10: `scripts/physics-trace-diff.sh` against main 3fac972: the 30 Depot vehicle traces move
  (every trace vehicle has no `achse_suspension`, so it now stands on air at the design travel and
  rolls on beam defaults); every Classic, AI, traffic and people trace identical.
- T031: `handling --bench`, same files as phase 3, no-LTO release build: leaf V1 without entries
  (now on defaults) 95.7 µs median, with entries 95.8 µs: a bus with defaults costs what one with
  entries did.

## Phase 5 notes (results, on feat/suspension-type-required)

- T029: the physics calculator (project file, outside the repository) has a "beam axle roll" table
  per section: tyre track (read from the file), spring track, roll centre, bar and rebound share,
  each empty by default with the game's default shown; a filled field writes its entry. It always
  writes `achse_suspension`, keeps `coil` and `leaf_coil` as read, adds the steered tag axle type
  (no bar) and shows roll per g (empty bus), the free roll frequency in motion and its ratio to the
  bounce frequency.
- T030 / SC-007: five `.bus` files from the calculator's rigid 4x2 preset (12.5 t, 1.30 m cog), one
  per type on defaults plus the air one with the K270 entries, run in the engine (bend of
  `bend_and_let_go`, roll kick at 10 m/s). Roll per g, calculator against engine: air 6.90 / 7.53
  (-8 %), leaf 4.59 / 4.39 (+5 %), mixed 3.75 / 3.97 (-6 %), coil 4.59 / 4.85 (-5 %), K270 entries
  6.48 / 7.08 (-8 %). Free roll frequency: air 0.67 / 0.71 Hz, leaf 0.90 / 0.95, mixed 0.97 / 0.92,
  coil 0.90 / 0.90, K270 0.68 / 0.71: all within 10 %. In the engine the free roll swings about the
  ground (the tyres hold their contact points, which the body carries), not about the roll centre;
  the calculator's closed form says so.
- Roll against bounce: the same buses roll at 0.50 (steel) to 0.61 (mixed) of their bounce
  frequency, below the 0.6 to 0.9 of the research (Kong et al. 2014: 0.83 for a leaf bus); with the
  swing about the ground this is the model's, not the defaults'. SC-003 stays open with the let-go
  overshoot (34 to 60 %).
- T034: `D-11` status, results and timing in `docs/physics/depot-model.md`.
- Open: T033 (SC-009), the maintainer's in-game checks of the quickstart items 2 to 5.

