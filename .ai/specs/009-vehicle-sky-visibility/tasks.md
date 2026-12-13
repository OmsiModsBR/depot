---
description: "Tasks for sky light inside vehicles in Enhanced"
---

# Tasks: Sky light inside vehicles in Enhanced

**Input**: design documents in `.ai/specs/009-vehicle-sky-visibility/` ([plan](plan.md),
[spec](spec.md), [research](research.md), [data model](data-model.md),
[quickstart](quickstart.md), [contracts](contracts/))

**Tests**: requested by the spec (SC-001, SC-003, SC-004, SC-007 automated; the rest in game, see
[quickstart](quickstart.md)) and by the constitution (principle VI: tests in each crate's
`tests/`, never in `src/`). GPU tests run on lavapipe as the existing `crates/omsi-render/tests/*.rs`
do.

## Format: `[ID] [P?] [Story] [ph N] Description`

- **[P]**: can run in parallel
- **[Story]**: US1..US3 of the spec
- **[ph N]**: the plan's delivery phase (P1 `feat/enhanced-vehicle-sky`, P2
  `feat/enhanced-vehicle-sky-all`, P3 `feat/vehicle-sky-cache`, P4 `feat/enhanced-gtao`, P5
  `docs/vehicle-sky-results`)

## Path conventions

Renderer `crates/omsi-render/src/`, its tests `crates/omsi-render/tests/`; app
`crates/omsi-app/src/`, its tests `crates/omsi-app/tests/`.

---

## Phase 1: Setup

- [ ] T001 [ph 1] Record the baseline: start-up time to drive and uncapped fps at the reference spot
  (Desafio, NEOMAN V3 cab, 12:00, Overcast and clear) with the maintainer; screenshots Q1/Q3/Q4 as
  "before" in the project files.
- [x] T002 [P] [ph 1] Synthetic test vehicles in `crates/omsi-render/tests/support/box_bus.rs`: box
  bus with glass band and seats, open-roof variant, opaque-glass variant, articulated pair.

## Phase 2: Foundational

- [x] T003 [ph 1] Create the `lighting/vehicle_sky/` package (domain, interface, implementation) with
  `BlockingSet`, `SkyVolume`, `BounceModel`, `VolumeRecord` (data-model.md).
- [x] T004 [ph 1] Blocking set from the meshes and slots via `shadow_caster`; cut-out alpha test and
  glass transmission `1 - a × (1 - lum(tint))` read at each ray's hit point from a CPU copy of the
  texture (R-3, FR-015); unreadable texture: material alpha only, logged, nothing invented; tests in
  `tests/vehicle_sky_bake.rs` (classification; a pane with an alpha gradient lets through
  different shares at its two ends; a body with windows cut out by a transmap lets the sky in only
  at the openings; a tinted texel lets more through than black of the same alpha).
- [x] T005 [ph 1] Bake on `TriTree`: grid (R-2), 96 rotated Fibonacci rays, glass transmission
  products, inside-solid fill (R-4); tests of quickstart `vehicle_sky_bake` (box, under-seat,
  opaque glass, open roof, outside cell, broken input).
- [x] T006 [ph 1] Coupling face rule (R-5); articulated pair test.
- [x] T007 [ph 1] Bounce model: inside area, reflectance from texture means (unreadable textures
  left out of the average), sun table of 64
  directions, sky share (R-6); test that a white inside gives more bounce than a dark one and a
  sun facing the windows more than one facing the roof.
- [x] T008 [ph 1] Storage buffer packing and store (`register_type`, `set_pose`, `record_of`,
  `upload`) per contracts/gpu-vehicle-sky.md, volumes keyed by type and resolved texture set
  (FR-008), per-entry record table (inst_params unchanged); packing round-trip test.

## Phase 3: User Story 1 - The player's bus inside (P1) 🎯 MVP

- [x] T009 [US1] [ph 1] Group 0 binding and per-entry record table lookup for the Enhanced
  pipelines (window and `mirror_enhanced` mirrors) only; `inst_params` and the Vanilla+ layout
  unchanged.
- [x] T010 [US1] [ph 1] `vehicle_sky_at` and `vehicle_bounce` in `enhanced.wgsl`; ambient term uses
  them; remove `CAB_AMBIENT`, `cab_e`, the `0.6 * in_cab` mix and the 35 % AO cut; misted-glass veil
  uses the volume (R-10).
- [x] T011 [US1] [ph 1] `omsi-app` `upload_vehicle` for the player's vehicle and its sections hands
  the blocking set to the bake before the first frame; pose per frame; the driver and the
  passengers riding in the player's vehicle get its record (leaving it drops the record).
- [x] T012 [US1] [ph 1] GPU test `tests/vehicle_sky_render.rs`: SC-001 ratio, SC-003 sun patch and
  roof, SC-004 ordering, SC-010 (20 % side tint, 90 % windscreen); FR-006 an interior lamp's own
  contribution (lamp on minus lamp off) equal with and without the volume; FR-009 a player
  vehicle whose bake fails is drawn as today's vehicles outside the box, no panic.
- [x] T013 [US1] [ph 1] Golden Vanilla+/Vanilla unchanged (SC-007); `cargo test --workspace`.
  (Run: offscreen golden, `omsi-render` and `omsi-app` suites; SC-003's sun patch on a seat is
  left to the in-game check, the roof in the open is tested.)
- [ ] T014 [US1] [ph 1] Measure load time and fps (Q6) against T001; CHANGELOG line; PR.
  (Bake measured on 4 cores with a 100 000-triangle saloon: 2.6 s, about 0.5 s on a 20-thread
  CPU; the in-game load time and fps against T001 need the maintainer's machine.)

## Phase 4: User Story 2 - Every vehicle (P2)

- [x] T015 [US2] [ph 2] Bake every vehicle type on the worker pool after prefetch; types shared;
  `Pending`/`Failed` instances without a record (FR-009).
  (An AI vehicle asks for its volume when it first comes within 150 m of the camera; baked
  volumes are kept for the session, so a type that comes back is linked at once.)
- [x] T016 [US2] [ph 2] Riders of every other vehicle (AI, other players) take the record of the
  vehicle they are in; leaving it drops the record.
- [x] T017 [US2] [ph 2] Release and compaction of the buffer; test with many types registered and
  released.
- [ ] T018 [US2] [ph 2] No-stall check: frame time log while 10 new types bake (SC-005); uncapped fps
  at the reference spot again with every vehicle baked (SC-006); quickstart Q7; CHANGELOG; PR.
  (Tested: asking for ten new types returns at once and they come in later from the background
  pool, `tests/app/world/vehicle_sky.rs`. The frame times and fps in the game need the
  maintainer's machine.)

## Phase 5: Disk cache (FR-014)

- [x] T019 [ph 3] Disk cache in `<depot user dir>/cache/vehicle-sky/`, one file per type, keyed by
  the hash of every file the bake reads (resolved textures included, so a repaint with other
  glass is its own entry) and the bake version (R-9); read with the prefetch on the
  worker pool; tests: hit, stale key rebuilt, corrupt file deleted and rebuilt, no panic.
- [ ] T019a [ph 3] Measure the second session's load and the frame times while traffic appears
  (SC-005): no bake runs for types already cached.

## Phase 5a: Moving parts (FR-016)

- [x] T019b [ph 3a] Bake with every moving part shut; per cell what `v` gains with each part out of
  the way (rays go on past a part's opaque faces to the fixed body), top four parts kept;
  `CELL_WORDS` 3, `BAKE_VERSION` 3; tests in `tests/vehicle_sky_bake.rs` (SC-011 doorway).
- [x] T019c [ph 3a] Record word 19 (open fraction per kept part), shader adds the gains; GPU test
  `tests/vehicle_sky_doors.rs` (SC-011).
- [x] T019d [ph 3a] `omsi-app`: parts from the animations grouped by driving variables, bake at
  rest (`omsi_sim::anim::rest_transforms`), opening per frame; test in
  `tests/app/world/vehicle_sky.rs`.
- [ ] T019e [ph 3a] In game: doors at a stop light the floor by them (with Zane).

## Phase 6: User Story 3 - Scenery soft shade (P3)

- [x] T020 [US3] [ph 4] Sky occlusion map round the camera (tops and undersides drawn from
  above) and a sky grid worked out from it on each redraw; Enhanced only, Vanilla+ keeps SSAO
  (R-11, R-13). GTAO was tried and dropped by the maintainer (R-13 outcome).
- [x] T021 [US3] [ph 4] Enhanced AO = contact SSAO (the `ssao` setting) times the grid's open
  sky (follows the shadows setting); AO at full resolution; GPU tests of a shelter (SC-008),
  with SSAO off, and a cost bench.
- [ ] T022 [US3] [ph 4] Performance measured and justified (principle VII); quickstart Q8; PR.

## Phase 7: Polish

- [ ] T023 [ph 5] In-game quickstart Q1-Q11 with the maintainer; results in plan.md; SC ticks.
  Done 2026-12-09: Q1, Q2, Q3, Q4, Q6, Q9, Q11 (plan.md, In-game results). Left: Q5, Q7, Q8, Q10.
- [x] T024 [ph 5] Remove any code left unused by the removal of the cab rule (principle X);
  documentation in `docs/` of the Enhanced lighting updated. (The cab rule's code had already
  gone with P1; the one unused shader function left, `sky_radiance`, removed; USER_GUIDE.md
  describes the sky light inside vehicles and the sky shade.)

## Dependencies & execution order

T001-T002 → T003 → T004 → T005 → (T006, T007, T008 in parallel) → T009 → T010 → T011 → T012-T014
(P1). P2 (T015-T018) after P1. P3 after P2. P4 (T020-T022) after P1. P5 last.

## Implementation strategy

MVP = P1 (US1): the player's vehicle, which fills most of the picture. Ship, check Q1-Q6 in game,
then P2. P4 is independent of P2 and can come earlier if the maintainer prefers.
