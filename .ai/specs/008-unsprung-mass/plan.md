# Implementation Plan: Unsprung mass, tyre spring and suspension types in Project Depot Physics

**Branch**: one per delivery phase (see "Delivery phases") | **Date**: 2026-12-04 |
**Spec**: [spec.md](spec.md)

**Input**: the maintainer's request (2026-12-03) to plan the Depot model option of unsprung mass and
tyre spring, widened on 2026-12-04 with air-spring levelling and suspension types (script-controlled
levelling and kneeling, optional per-axle type entry, design travel 11.8 cm by default and a
per-vehicle entry, mixed split with `achse_feder` as total rate, a read-only script variable, a
calculator field).

**Execution notes**: `.ai/.specify/extensions.yml` does not exist, so no hooks ran. Code read at
`main` `bf1bd82`. Rule id `D-10` (`D-8` and `D-9` are on `feat/dugoff-tyres`).

## Summary

Under Project Depot Physics each side of each axle gets a vertical state of its own, the strut
travel, between a tyre spring on the road and the strut under the body ([research.md](research.md)
R-2, R-3). The body loses the axles' mass up and down and their share of pitch and roll inertia,
and keeps them along, across and in yaw (R-4). The strut's law depends on the axle's optional type
entry: today's linear law without one or for a coil, linear plus Fancher friction for leaves (R-9),
a preloaded air law that stands at the design travel with `Axle_Springfactor` as the pressure ratio
(R-7), or a mixed steel-plus-air split (R-10). The design travel comes from `[depot_design_travel]`
or 0.118 m (R-11), and scripts read it through `Axle_DesignTravel_{a}` (R-15). The engine never levels
or kneels. A bus without entries stands where it stands today (R-14). OMSI Classic is untouched
(R-16).

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as pinned)
**Primary Dependencies**: `glam` (already used); no new crate
**Storage**: three optional `.bus` entries (R-11, R-12); no setting; no situation field (the travel
restarts at rest on load, R-14)
**Testing**: `cargo test --workspace`; `crates/omsi-sim/tests/physics_model_depot.rs` (T8-1..T8-13,
T8-16 of [contracts/test-bus.md](contracts/test-bus.md)), `crates/omsi-vehicle/tests/suspension_entries.rs`
(T8-15), trace scenarios in `physics_traces.rs`, `scripts/physics-trace-diff.sh` (T8-14)
**Target Platform**: Windows x64
**Project Type**: game (Cargo workspace): `omsi-vehicle` (file), `omsi-sim` domain `physics`, script
bridge in `omsi-sim/src/vehicle.rs` and `vehicle/coupled/`
**Performance Goals**: physics share of a frame +10 % at most on V5 (SC-009)
**Constraints**: Classic traces bit-identical (SC-001); no crash on invalid input; stable at 20–300 fps
(SC-008); nothing from the reference executable in public text
**Scale/Scope**: up to 5 sections and ~10 axles (20 sides) per vehicle; player plus loose AI

## Constitution Check

*Gate before Phase 0 research; re-checked after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I Own path | Depot-only model, new Depot entries; no openOMSI constraint | Pass |
| II Fidelity with validation | no OMSI 2 claim; OMSI 2 reading of the new entries checked in the game (phase 1); `physics-delta` label; Classic identical | Pass |
| III No compensation | OMSI-tuned values give their own motion; the engine never levels a bus for its script (FR-021); the rest-pose shift of R-14 keeps today's stance, it does not correct a model | Pass |
| IV No crash | every invalid entry has a fallback and a log line ([data-model.md](data-model.md)) | Pass |
| V Domains as packages | file in `omsi-vehicle`; law in `physics/implementation/depot/suspension.rs`; constants and `SuspensionLaw` in `physics/domain`; dispatch in `engine.rs` | Pass |
| VI Tests outside `src/` | `tests/` of both crates, `tests/support` vehicles | Pass |
| VII Performance | new feature widening per-substep work: justification (R-18), before/after measurement in each code PR | Pass with measurement |
| VIII Provenance | synthetic test vehicles; sources cited by title | Pass |
| IX Small changes | five phases, one PR each, `docs/` and `feat/` prefixes | Pass |
| X Lean code | one law enum, one strut path per engine; no flag kept for the old Depot path (removed, not gated) | Pass |

Post-design re-check: unchanged, all pass.

## Project Structure

### Documentation (this feature)

```text
.ai/specs/008-unsprung-mass/
├── spec.md
├── plan.md              # this file
├── research.md          # R-1..R-20
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── bus-entries.md   # [depot_design_travel], achse_suspension, achse_steel_share, Axle_DesignTravel
│   ├── model-doc.md     # D-10 in docs/physics/depot-model.md
│   └── test-bus.md      # V1 variants and T8-1..T8-16
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/omsi-vehicle/src/
└── vehicle.rs                    # Axle.suspension, Axle.steel_share, Vehicle.design_travel
crates/omsi-vehicle/tests/
└── suspension_entries.rs         # T8-15
crates/omsi-sim/src/physics/
├── domain/
│   ├── params.rs                 # D-10 constants
│   ├── suspension.rs             # NEW: SuspensionLaw
│   ├── wheel.rs                  # side state (travel, rate, unsprung, tyre, friction)
│   └── body.rs                   # sprung mass, inertia, cog; design travel
├── implementation/
│   ├── engine.rs                 # Engine::strut and sprung-body rules
│   ├── suspension.rs             # strut call goes through the engine rule
│   ├── body.rs                   # build: laws, unsprung masses, sprung body; place at rest
│   ├── spec.rs                   # unsprung mass defaults (R-6)
│   └── depot/
│       ├── mod.rs
│       └── suspension.rs         # NEW: tyre spring, strut laws, friction, implicit side step
crates/omsi-sim/src/vehicle.rs and vehicle/coupled/   # Axle_DesignTravel_{a}
crates/omsi-sim/tests/
├── physics_model_depot.rs        # T8-1..T8-13, T8-16
├── physics_traces.rs             # Depot scenarios
└── support/vehicles.rs           # V1 variants
docs/physics/
├── depot-model.md                # D-10; D-1, D-2 notes
└── common-model.md               # C-3 note
CHANGELOG.md                      # Unreleased line per player-visible phase
```

**Structure Decision**: the file entries stay in `omsi-vehicle` beside `achse_steer_*`; the model is a
Depot rule module beside `grip.rs`, `steering.rs` and `load_share.rs`, reached only through
`engine.rs`.

## Delivery phases

| Phase | Branch | Content | Gate |
| --- | --- | --- | --- |
| 1 | `docs/unsprung-mass-model` | `D-10` and the notes of [contracts/model-doc.md](contracts/model-doc.md); OMSI 2 check of the new entries in the game | maintainer review; OMSI 2 check passed |
| 2 | `feat/suspension-entries` | parsing and validation of the three entries; `Axle_DesignTravel_{a}` (reads 0 until phase 4); T8-15, T8-16 | no physics change: all traces identical |
| 3 | `feat/unsprung-axles` | side state, tyre spring, sprung body, implicit step, stop, rest placement; today's law for every axle; T8-1..T8-7, T8-11, T8-14 | `physics-delta`; Classic identical; US1–US3; timing before/after |
| 4 | `feat/suspension-types` | air, leaf, mixed laws, design travel; T8-8..T8-10, T8-12, T8-13 | `physics-delta`; US4; timing before/after |
| 5 | `docs/unsprung-mass-results` | performance table, in-game results (SC-010), statuses in `depot-model.md`; calculator update (project file, outside the repo) | maintainer's in-game checks |

Phase 3 is playable on its own (the axles move, no bus changes its stance); phase 4 makes air buses
stand at their design travel. Each code PR adds an **Unreleased** line to `CHANGELOG.md`. Spec 007
(Dugoff) is independent: whichever lands second takes the tyre spring's force as the load (FR-009).

## Risks

| Risk | Mitigation |
| --- | --- |
| The bus floats or rocks like the removed wheel-mass model | today's envelope kept, no smoothing; T8-4 (SC-005) in phase 3; in-game check before phase 4 |
| Stiff tyre stage unstable at some frame rates | implicit dampers, `h · ω ≈ 0.3` (R-13); T8-7 at 20–300 fps |
| Air buses rise by 5–7 cm when phase 4 lands, wheels look low in arches modelled for the OMSI sag | that is the design (0.118 m is the OMSI look for 1.45 Hz); `[depot_design_travel]` per vehicle; noted in CHANGELOG |
| Leaf friction defaults off | named estimated constants; SC-013 checks the law, SC-010 the feel |
| Payload of `D-2` and `D-4` damping interplay | `D-4` still lowers the body's pitch/roll damping with payload; traces reviewed in phase 3 |
| Articulated sections (V3–V5) with joints on the sprung bodies | trace review in phase 3; joint solver unchanged |

## Complexity Tracking

No constitution violations to justify.
