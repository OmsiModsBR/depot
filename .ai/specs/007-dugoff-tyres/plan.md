# Implementation Plan: Dugoff tyre model in Project Depot Physics

**Branch**: one per delivery phase (see "Delivery phases") | **Date**: 2026-12-02 |
**Spec**: [spec.md](spec.md)

**Input**: the maintainer's request (2026-12-02) "implement the Dugoff tyre model in the Depot
physics", clarified the same day: realistic understeer in ordinary bends (Q1), no new `.bus` keys
(Q2), every Depot rigid body including loose AI (Q3), handover band 1 to 3 m/s (Q4), script variables
for an ESP left to a later spec (Q5).

**Execution notes**: `.ai/.specify/extensions.yml` does not exist, so no hooks ran. Code read at
`main` `60c9de2` and later.

## Summary

Above 3 m/s, Project Depot Physics stops imposing the yaw rate `v · κ` and the all-or-nothing hold of
`C-7` / `D-3`: each tyre passes the force the Dugoff law gives for its longitudinal slip and lagged
slip angle, from one force budget (combined slip), capped by the surface grip of `C-5`
([research.md](research.md) R-2, R-3). The wheel's spin is integrated from drive, brake and the tyre's
force, so a braked wheel can lock and a script ABS can release it (R-5). Between 1 and 3 m/s the new
forces blend with today's; below 1 m/s nothing changes (R-6). Tyre forces act at the ground, so the
roll comes from them, and a lifted wheel loses only its own force (R-7). Steerable axles keep `D-5`
and `D-6`; their scrub follows from slip angles (R-8). OMSI Classic is untouched.

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as pinned)
**Primary Dependencies**: `glam` (already used); no new crate
**Storage**: none new (no `.bus` key, no setting, no situation field: the lagged slip angle restarts
from the kinematic angle on load)
**Testing**: `cargo test --workspace`; `crates/omsi-sim/tests/physics_model_depot.rs` (closed-form
`D-8` law, T7-1..T7-11 of [contracts/test-coach.md](contracts/test-coach.md)), new trace scenarios in
`physics_traces.rs`, `scripts/physics-trace-diff.sh` for Classic identity
**Target Platform**: Windows x64
**Project Type**: game (Cargo workspace), crate `omsi-sim`, domain `physics`
**Performance Goals**: +2 % frame time at most against today's Depot physics (SC-006)
**Constraints**: Classic traces bit-identical (SC-005); no crash on invalid input (FR-016); nothing
from the reference executable in public text
**Scale/Scope**: up to 5 sections and ~10 axles (20 wheels) per vehicle; player plus loose AI

## Constitution Check

*Gate before Phase 0 research; re-checked after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I Own path | Depot-only override; no openOMSI constraint | Pass |
| II Fidelity with validation | no OMSI 2 claim; `physics-delta` label with predicted delta; Classic traces identical | Pass |
| III No compensation | understeer and tipping follow the model's values; no correction to today's radius (FR-017) | Pass |
| IV No crash | FR-016 rules in [data-model.md](data-model.md) | Pass |
| V Domains as packages | law in `physics/implementation/depot/tyre.rs`, constants in `domain/params.rs`, state in `domain` `EngineState`, dispatch in `engine.rs` | Pass |
| VI Tests outside `src/` | `tests/physics_model_depot.rs`, `tests/support` (V6) through `testing` | Pass |
| VII Performance | new feature widening per-substep work: justification, before/after measurement in each code pull request (R-11) | Pass with measurement |
| VIII Provenance | V6 synthetic; sources cited by title | Pass |
| IX Small changes | four phases, one PR each, `docs/` and `feat/` prefixes | Pass |
| X Lean code | above the band today's rules are not evaluated, not duplicated; `D-7` reach and `LineHold` stay only for the band and below, where they still act | Pass |

Post-design re-check: unchanged, all pass.

## Project Structure

### Documentation (this feature)

```text
.ai/specs/007-dugoff-tyres/
├── spec.md
├── plan.md              # this file
├── research.md          # R-1..R-12
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── model-doc.md     # D-8 in docs/physics/depot-model.md
│   └── test-coach.md    # V6 and scenarios T7-1..T7-11
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/omsi-sim/src/physics/
├── domain/
│   ├── params.rs                 # D-8 constants (data-model TyreLaw)
│   └── (EngineState)             # Depot variant gains per-wheel TyreState
├── implementation/
│   ├── engine.rs                 # rules: tyre forces along / across, handover weight
│   ├── tyre.rs                   # prepare / lateral_* call the rules; blend by w
│   ├── wheel.rs                  # spin above the band (semi-implicit, R-5)
│   └── depot/
│       ├── mod.rs
│       └── tyre.rs               # NEW: Dugoff law, friction law, slips, relaxation
crates/omsi-sim/tests/
├── physics_model_depot.rs        # T7-1..T7-11
├── physics_traces.rs             # new Depot scenarios
└── support/                      # V6
docs/physics/
├── depot-model.md                # D-8; D-3, D-7 scope notes
└── common-model.md               # C-4, C-7 pointers
CHANGELOG.md                      # Unreleased line per player-visible phase
```

**Structure Decision**: everything stays in the `physics` domain of `omsi-sim`; the new law is a
Depot rule module beside `grip.rs` and `steering.rs`, reached only through `engine.rs`.

## Delivery phases

| Phase | Branch | Content | Gate |
| --- | --- | --- | --- |
| 1 | `docs/dugoff-model` | `D-8` and the scope notes of [contracts/model-doc.md](contracts/model-doc.md) | maintainer review |
| 2 | `feat/dugoff-lateral` | law + relaxation across, blend, roll at the ground, lifted wheel, steerable-axle scrub; along stays today's (κ from the rolling wheel = 0, friction fall-off from the slip angle alone); V6; `--bench` in `examples/handling.rs`; T7-1..T7-3, T7-6..T7-13 | `physics-delta`; Classic identical; US1, US3, US4; timing before/after in the PR (SC-006) |
| 3 | `feat/dugoff-combined-slip` | wheel spin above the band, κ, combined slip, friction fall-off with κ; T7-4, T7-5 | `physics-delta`; US2; timing before/after in the PR (SC-006) |
| 4 | `docs/dugoff-results` | performance table gathered from phases 2 and 3 (SC-006), in-game results (SC-007), statuses in `depot-model.md` | maintainer's in-game checks |

Phase 2 is playable on its own (US1, US3, US4); phase 3 adds US2. Each PR adds an **Unreleased** line
to `CHANGELOG.md`.

## Risks

| Risk | Mitigation |
| --- | --- |
| Buses feel too loose or too stiff, or the understeer is off | `STEER_COMPLIANCE` is the one tuned constant; maintainer's in-game check in phase 2 before phase 3 |
| Twin tyres misread from a bus's widths | the rule and its threshold are in `D-8`; a wrong width shows as the bus's own handling (Principle III) |
| A jolt crossing the band | T7-9 bounds the force step; blend weight per body |
| Stiff wheel spin for light wheels | semi-implicit spin step (R-5) |
| Articulated buses (joints plus slip angles) oscillate | V3/V4/V5 traces reviewed in phase 2; `JOINT_PASSES` unchanged |
| Cost of the new law | the 8 lateral passes are skipped above the band; measured in the phase 2 and phase 3 pull requests |

## Complexity Tracking

No constitution violations to justify.
