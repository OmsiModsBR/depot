# Implementation Plan: Beam axle roll in Project Depot Physics

**Branch**: one per delivery phase (see "Delivery phases") | **Date**: 2026-12-09 |
**Spec**: [spec.md](spec.md)

**Input**: the maintainer's report (2026-12-09) of fast, hard roll on leaf-sprung buses set up with
the physics calculator, the investigation in the spec's Context, and the session's clarifications:
the damper pulls with a rebound share, `achse_suspension` is required under Project Depot Physics
with defaults by type, and an axle without it runs as `air`.

**Execution notes**: `.ai/.specify/extensions.yml` does not exist, so no hooks ran. Code read at
`main` `925a233`. Rule id `D-11`.

## Summary

Each axle's two `D-10` sides are read as a beam's heave and roll ([research.md](research.md) R-3).
The strut of each side acts at the spring track, and its force goes back to the two sides by the
beam's lever; an anti-roll bar couples body and axle roll (R-6); the tyres' side forces reach the
body at the axle's roll centre, their moment moving load between the axle's tyres (R-4); the damper
splits into bump and rebound by a share and may pull (R-7). Four optional entries set these per
axle; each defaults by `achse_suspension`, which becomes required (R-8, R-9). OMSI Classic is
untouched.

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as pinned)
**Primary Dependencies**: `glam`; no new crate
**Storage**: four optional per-axle `.bus` entries; `achse_suspension` required under Depot
**Testing**: `cargo test --workspace`; new `crates/omsi-sim/tests/physics_beam_axle.rs`
(T10-1..T10-9 of [contracts/test-bus.md](contracts/test-bus.md)); `crates/omsi-vehicle/tests/`
entries test (T10-11); `physics_traces.rs` + `scripts/physics-trace-diff.sh` (T10-10)
**Target Platform**: Windows x64
**Project Type**: game (Cargo workspace): `omsi-vehicle` (file), `omsi-sim` domain `physics`
**Performance Goals**: physics share of a frame +2 % at most on V5 (SC-008)
**Constraints**: Classic traces bit-identical; no crash on invalid input; stable at 20–300 fps;
nothing from the reference executable in public text
**Scale/Scope**: up to 5 sections and ~10 axles per vehicle; player plus loose AI

## Constitution Check

| Principle | Check | Result |
| --- | --- | --- |
| I Own path | Depot-only rule, new Depot entries | Pass |
| II Fidelity with validation | no OMSI 2 claim; OMSI 2 load check of the entries in the game; `physics-delta`; Classic identical | Pass |
| III No compensation | defaults are physical estimates by type, not tuned to hide a model's values; a file's wrong values show as they are | Pass |
| IV No crash | missing type runs as `air` with a log line; every entry clamped and logged | Pass |
| V Domains as packages | file in `omsi-vehicle`; `BeamAxle` in `physics/domain`; `depot/beam_axle.rs`; dispatch in `engine.rs` | Pass |
| VI Tests outside `src/` | `tests/` of both crates | Pass |
| VII Performance | per-axle arithmetic per substep; before/after timing in each code PR | Pass with measurement |
| VIII Provenance | synthetic vehicles; sources by title | Pass |
| IX Small changes | five phases, one PR each | Pass |
| X Lean code | the "no type" linear path removed, not gated (R-8) | Pass |

Post-design re-check: unchanged, all pass.

## Project Structure

### Documentation (this feature)

```text
.ai/specs/010-beam-axle-roll/
├── spec.md
├── plan.md              # this file
├── research.md          # R-1..R-12
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── bus-entries.md   # achse_suspension (required), achse_spring_track, achse_roll_centre,
│   │                    # achse_antiroll, achse_rebound_share
│   ├── model-doc.md     # D-11 in docs/physics/depot-model.md
│   └── test-bus.md      # V1 variants and T10-1..T10-11
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/omsi-vehicle/src/vehicle.rs              # Axle.spring_track, roll_centre, antiroll, rebound_share
crates/omsi-vehicle/tests/                      # entries test (T10-11)
crates/omsi-sim/src/physics/
├── domain/
│   ├── params.rs                               # D-11 type defaults and ranges
│   ├── beam_axle.rs                            # NEW: BeamAxle
│   └── body.rs                                 # RigidBody.beams
├── implementation/
│   ├── engine.rs                               # Depot rule dispatch
│   ├── suspension.rs                           # wheel_contacts steps sides by axle pair
│   ├── tyre.rs                                 # side force reaches the body at the roll centre
│   └── depot/
│       ├── suspension.rs                       # fit_laws: None -> Air (logged), Linear only for coil
│       └── beam_axle.rs                        # NEW: spring track lever, bar, rebound split, jacking
crates/omsi-sim/tests/
├── physics_beam_axle.rs                        # NEW: T10-1..T10-9
├── physics_suspension_laws.rs                  # T8-11 rewritten: no-entry case now air
├── physics_traces.rs                           # Depot traces regenerated
└── support/vehicles.rs                         # V1 variants with physical inertia
docs/physics/depot-model.md                     # D-11; D-10 note
CHANGELOG.md                                    # Unreleased line per player-visible phase
```

**Structure Decision**: `D-11` sits beside `D-10` in `depot/`, reached only through `engine.rs`.
The side step of `D-10` keeps its implicit form; `beam_axle.rs` maps strut and bar forces between
spring track and sides before and after it.

## Delivery phases

| Phase | Branch | Content | Gate |
| --- | --- | --- | --- |
| 1 | `docs/beam-axle-model` | `D-11` planned in `depot-model.md` ([contracts/model-doc.md](contracts/model-doc.md)); spec 008 FR-018 superseded note; OMSI 2 load check of the entries | maintainer review; OMSI 2 check |
| 2 | `feat/beam-axle-entries` | parse the four entries (T10-11); no physics change | all traces identical |
| 3 | `feat/beam-axle-roll` | `BeamAxle`, spring track lever, bar, roll centre, rebound split and pull, entries only where given (no defaults yet); T10-1, T10-6, T10-7, T10-9 | `physics-delta` only for test buses with entries; timing |
| 4 | `feat/suspension-type-required` | type required (missing = air, logged), defaults by type, `Linear` only for coil; T10-2..T10-5, T10-8, T10-10; Depot traces regenerated | `physics-delta`; Classic identical; timing |
| 5 | `docs/beam-axle-results` | results, in-game checks (SC-009), statuses; calculator update (project file, outside the repo) | maintainer in game |

Phase 3 leaves every existing file unchanged (entries absent, no defaults yet), so its trace diff is
empty; phase 4 changes every Depot vehicle and carries the listed trace diff.

## Risks

| Risk | Mitigation |
| --- | --- |
| Defaults by type are estimates and every Depot bus changes at phase 4 | named constants; calculator shows them; maintainer's in-game check before phase 5 |
| Mods without `achse_suspension` change stance (air sag 0.118 m) | the maintainer's choice (FR-018); log line names the file; CHANGELOG says so |
| Damper pull makes the stiff tyre stage unstable | rebound damping inside the implicit step; T10-9 |
| Jacking moment lifts wheels earlier than Classic | that is the beam's physics; T10-7 closed form |
| Articulated joints with rolling sections | V3/V5 trace review in phase 4 |

## Complexity Tracking

No constitution violations to justify.
