# Implementation Plan: Sky light inside vehicles in Enhanced

**Branch**: one per delivery phase (below) | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `.ai/specs/009-vehicle-sky-visibility/spec.md`

## Summary

Enhanced lights the inside of the player's vehicle with a fixed cab rule (an even grey light at
1.15 × the outside average, ambient occlusion cut to 35 %) and lets the sky reach every other point
of every vehicle unblocked. Under an overcast sky this leaves the inside nearly as bright as the
street.

The plan bakes, once per vehicle type, a sky visibility volume from the vehicle's own blocking
meshes (the sun shadow casters, glass by its transmission). It also bakes a small enclosure model
of the light the inside throws back. Enhanced's ambient term then reads the volume instead of the
cab rule, and the rule is removed. All vehicles follow it (US2). Large-scale screen-space occlusion
for the scenery (US3) comes last. Vanilla+ and Vanilla are untouched.

## Technical Context

**Language/Version**: Rust (workspace edition, stable toolchain), WGSL shaders

**Primary Dependencies**: `wgpu` (renderer), `glam`, `rayon` (worker pool), `omsi-geometry::TriTree`

**Storage**: disk cache of baked volumes in the user's Depot folder (FR-014, research R-9)

**Testing**: `cargo test` (CPU bake tests in `omsi-render/tests/`), lavapipe GPU render tests as in
specs 005/006, golden tests for Vanilla+/Vanilla, in-game quickstart with the maintainer

**Target Platform**: Windows (DX12/Vulkan), Linux, macOS (Metal); Enhanced only where storage
buffers work (`ArrayPath::Storage`)

**Project Type**: desktop game (Rust workspace)

**Performance Goals**: SC-005 (player vehicle ready ≤ +0.5 s, no stall for AI types), SC-006
(≤ 2 % frame rate in the reference scene), US3 measured on its own

**Constraints**: sampled textures at the limit (18): no new texture (research R-8); one storage
binding more in group 0

**Scale/Scope**: about 40 vehicle types per map, 21 000 cells per type

## Constitution Check

| Principle | Check |
| --- | --- |
| I Own path | Depot feature; no upstream concern. Pass. |
| II Fidelity only with validation | The spec claims no OMSI 2 behaviour; public text describes what Depot does. Pass. |
| III No compensation for content | Removes a geometry heuristic; the volume comes only from what the model declares (blocking set = shadow casters). A model whose glass is not see-through stays dark inside. Pass. |
| IV No crash | Bake failure is logged, the vehicle is drawn without a record (FR-009). Bake input is untrusted: degenerate triangles and NaNs are skipped. Pass. |
| V Domain packages | New subdomain `omsi-render/src/lighting/vehicle_sky/` with `domain/`, `interface/`, `implementation/`; `omsi-app` reaches it only through `interface/input.rs`. Pass. |
| VI Tests outside `src/` | CPU and GPU tests in `omsi-render/tests/`; each phase's fix-type changes carry a failing-first test. Pass. |
| VII Performance | New feature: loading and frame costs measured before and after on the same scene (SC-005, SC-006); US3 has its own measurement and justification. Pass with measurement. |
| VIII Provenance | No game files in the repo; test meshes are synthetic (a box bus with windows). Pass. |
| IX Small changes | One PR per phase, `feat/` branches, CHANGELOG line per phase that the player notices. Pass. |
| X Lean code | Cab rule code deleted in P1, not kept behind a flag. Pass. |

Re-check after design: unchanged.

## Project Structure

### Documentation (this feature)

```text
.ai/specs/009-vehicle-sky-visibility/
├── spec.md
├── plan.md              # this file
├── research.md          # R-1..R-12
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── gpu-vehicle-sky.md     # storage buffer layout and shader lookup
│   └── bake-input.md          # what omsi-app hands to the bake
├── checklists/requirements.md
│   (clarified 2026-12-06: US3 stays, disk cache, per-pane alpha)
└── tasks.md
```

### Source Code (repository root)

```text
crates/omsi-render/src/lighting/vehicle_sky/
├── mod.rs                    # re-exports
├── domain/                   # SkyVolume, VolumeRecord, BounceModel, BlockingSet
├── interface/input.rs        # bake(), VehicleSkyStore (register type, set pose, record index)
├── interface/output.rs       # TriTree from omsi-geometry, worker pool
└── implementation/
    ├── bake.rs               # rays, glass transmission, inside-solid fill (R-4)
    ├── bounce.rs             # enclosure model (R-6)
    ├── joint.rs              # coupling face rule (R-5)
    └── gpu.rs                # packing and the storage buffer (R-8)
crates/omsi-render/src/modes/enhanced/shaders/enhanced.wgsl   # ambient term, cab rule removed
crates/omsi-render/src/shaders/scene/shader.wgsl              # binding + per-instance record index
crates/omsi-render/src/scene/model.rs                          # Instance::sky_record
crates/omsi-app/src/world/implementation/scene.rs              # upload_vehicle hands meshes to the bake
crates/omsi-app/src/gameplay/...                               # riders take their vehicle's record
crates/omsi-render/src/shaders/post/ (US3)                     # ssao.wgsl split (contact AO); Enhanced's sky_map_ao.wgsl, sky_grid.wgsl
crates/omsi-render/tests/vehicle_sky_*.rs                      # CPU + GPU tests
```

## Delivery phases (one PR each, in order)

| Phase | Branch | Content | Stories |
| --- | --- | --- | --- |
| P1 | `feat/enhanced-vehicle-sky` | Bake (R-1..R-6, glass and cut-out alpha read per hit point), storage buffer with per-entry record table, shader lookup, bounce term, cab rule removed, player's vehicle (all sections, driver and passengers) baked at load. Tests: CPU bake (closed box, box with glass, tinted side windows with a lighter windscreen, open roof, articulated joint), GPU overcast ratio (SC-001), sun patch unchanged (SC-003), Vanilla+ golden unchanged (SC-007). | US1 (MVP) |
| P2 | `feat/enhanced-vehicle-sky-all` | Every vehicle type baked on the worker pool, shared per type and texture set, riders take the record; no stall (SC-005), fps again (SC-006). | US2 |
| P3 | `feat/vehicle-sky-cache` | Disk cache of baked volumes for every type (FR-014): a type met before costs a file read, no bake while the game runs. | US1/US2 |
| P4 | `feat/enhanced-gtao` | Sky occlusion map from above and a sky grid worked out from it give Enhanced's large-scale sky shade, times the contact SSAO; Vanilla+ keeps SSAO (R-13). | US3 |
| P5 | `docs/vehicle-sky-results` | In-game quickstart results, SC ticks, CHANGELOG check. | all |

P1 is shippable alone. P4 depends only on P1's bent-normal lookup.

## Risks

- **Sunny saloon too dark** if the bounce term is low (R-6): the quickstart compares against a
  photograph; the inputs come from the model, so a fix is in the model's reflectance estimate, not
  a fudge factor.
- **Metering brightens the darker cab view** (+1.6 EV at gain 0.4): checked in the quickstart; any
  change goes to the metering's own settings, not to a cab rule.
- **Interior lamps in screen units** may look strong by day once the daylight inside drops; out of
  scope (assumption), reported if seen.
- **Bake time over 0.5 s** on slow CPUs for big models: the P3 cache covers every session after the first; a coarse first bake if the first still misses the gate.
- **CPU copies of glass textures** for the per-hit alpha: only the glass and inside slots' textures, at the mip matching the cell size, released after the bake.
- **Models whose glass is a solid opaque mesh** stay dark inside. That is the model's declaration
  (principle III); the release note says so.

## Complexity Tracking

No constitution violations to justify.

## In-game results (P5)

Checked by the maintainer in game on Windows (Enhanced) on 2026-12-09, against `main` with
phases P1 to P4 merged (#971). The items below passed; the maintainer reported no defect on them.

| Quickstart | Covers | Result |
|------------|--------|--------|
| Q1 | US1, SC-001, SC-009 | passed |
| Q2 | SC-002 | passed |
| Q3 | US1 sc. 3-4, SC-003, SC-004 | passed |
| Q4 | US1 sc. 5 | passed |
| Q6 | SC-005, SC-006 | passed (no figures recorded) |
| Q9 | SC-007 (Vanilla+, Vanilla unchanged) | passed |
| Q11 | FR-014 (disk cache) | passed |

Still to check in game: Q5 (articulated bus through the joint), Q7 (AI bus of the same type, US2),
Q8 (bus shelter, US3, SC-008; the sky-map flicker on Direct3D 12 was already checked fixed during
P4) and Q10 (tinted side windows, FR-015, SC-010). T023 stays open until they are done.
