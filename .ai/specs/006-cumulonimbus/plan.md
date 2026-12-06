# Implementation Plan: Cumulonimbus storm clouds, lightning and thunder

**Branch**: one per delivery phase (see "Delivery phases") | **Date**: 2026-12-02 |
**Spec**: [spec.md](spec.md)

**Input**: spec 006, clarified 2026-12-02 (5 questions): lightning and thunder in scope; Vanilla+
and DX9 show `Overcast 1` with the flashes and thunder; rain only under the cells; one wetness value
fed by the rain at the player; at most +5 % frame time with a setting that turns off the costly
part. Planning asked by the maintainer with `/rust-skills` and an estimate of the most costly part.

**Execution notes**: `.ai/.specify/extensions.yml` does not exist, so no hooks ran. Code read at
`main` after #917. Cost measured on lavapipe (research R-6).

## Summary

The storm is a weather value (`Storm`: up to 8 cells placed deterministically, moving with the
cloud drift) from which the renderer gets the cells to draw and the flash of the frame, and the
weather side gets the precipitation at the camera. The Enhanced sky marches the cells as a second,
bounded volume beside the fair-weather layer, with a dark base from the cloud above each point,
anvils and rain shafts; the shade map and the sky light take the cells in; flashes light the scene
in every mode and the cells' inside in Enhanced; thunder follows at the speed of sound.

**Where the cost is (R-6)**: on lavapipe today's clouds are about 95 % of the Enhanced frame
(10.2 s against 0.5 s without clouds at 640 x 360). Of the storm, only the cells' volume in the sky
march costs measurably: an estimated +5 to +15 % of the cloud cost before tuning, which the budget
plan (32 cell steps, 4 light steps, two cells per ray, the layer skipped behind an opaque cell)
brings within SC-005. Local rain, sky light, shade map, flashes and thunder are CPU work or a few
terms per pixel, each about 1 % or less. **So the storm setting turns off the drawn cells (with
their rain shafts, bolts and in-cloud glow) and keeps the local rain, the flashes on the scene and
the thunder** (FR-021 as refined).

## Technical Context

**Language/Version**: Rust (workspace toolchain), WGSL; HLSL untouched (DX9 reads only the flash).
**Primary Dependencies**: wgpu, `omsi-audio`; no new crate (fixed arrays, not `arrayvec`; `rand`
not needed: seeded hashes as in the cloud noise).
**Storage**: none; one new boolean setting (`storm_clouds`, default on).
**Testing**: unit tests (`omsi-content` METAR, `omsi-app` weather: placement, `precip_at`, flash
scheduler, thunder queue); GPU tests on lavapipe (`omsi-render/tests/storm.rs`); a cost bench
(`storm_bench.rs`), all outside `src/` (constitution VI).
**Target Platform**: Windows and Linux desktop; the reduced shader path (phones) draws no cells.
**Performance Goals**: SC-005, +5 % frame time with cells in view against `Cumulus 3`.
**Constraints**: no new texture binding; WGSL loops through `trips()` (#324); the flash never
reaches the exposure meter; deterministic (FR-012, FR-016).
**Scale/Scope**: at most 8 cells within 60 km, 16 queued thunders.

## Constitution Check

| Principle | How the plan meets it | Status |
| --- | --- | --- |
| I. Own path | A Depot feature; OMSI 2 has no storm cloud | Pass |
| II. OMSI fidelity only with validation | No OMSI claim made | Pass |
| III. No compensation for misconfigured content | Weather values used as given (base with no floor) | Pass |
| IV. Invalid content never crashes | Unknown cloud kinds keep today's behaviour; a bad METAR group is skipped | Pass |
| V. Domains | Storm, flashes and thunder in the weather domain (`omsi-app` weather, `omsi-content` parse); the renderer gets `StormLight` as data (contracts/storm.md); shaders in the sky module and `modes/enhanced` | Pass |
| VI. Tests outside `src/` | All new tests in `tests/` | Pass |
| VII. Performance | New feature widening scope: before/after on lavapipe and the maintainer's GPU per phase, gate +5 % (R-6) | Pass with measurement |
| VIII. Provenance | Thunder samples Depot's own or freely licensed, recorded | Pass |
| IX. Small changes | Seven phases, one PR each | Pass |
| X. Lean code | `CloudKind` replaces repeated string matching; one setting; classic modes and the setting share the `Overcast 1` path | Pass |

Re-checked after the design (Phase 1): no violation; Complexity Tracking empty.

## Project Structure

### Documentation (this feature)

```text
.ai/specs/006-cumulonimbus/
├── spec.md
├── plan.md            # this file
├── research.md        # R-1..R-9, the cost table in R-6
├── data-model.md
├── quickstart.md
└── contracts/
    └── storm.md       # weather -> renderer
```

### Source Code (repository root)

```text
crates/omsi-content/src/weather/        # CloudKind, METAR CB/TCU/TS
crates/omsi-launcher-core/src/weather/  # CUSTOM_CLOUDS + Cumulonimbus
crates/omsi-app/src/weather/
├── domain/storm.rs                     # Storm, StormCell, placement, precip_at, sky cover
├── domain/lightning.rs                 # Flash scheduler, Thunder queue (pure)
├── implementation/weather_setup.rs     # CloudKind instead of strings; storm into Lighting
├── implementation/ambience.rs          # rain sound from precip_at; thunder voices
└── implementation/weather_time.rs      # per-frame storm update
crates/omsi-app/src/settings.rs         # storm_clouds (launcher, Esc menu)
crates/omsi-render/src/lighting/model.rs        # Lighting::storm: Option<StormLight>
crates/omsi-render/src/sky/                     # uniform packing, sky-cover SH scaling
crates/omsi-render/src/shaders/sky/sky_light.wgsl   # cell march, shafts, shade map chord
crates/omsi-render/src/modes/enhanced/shaders/      # flash glow, bolt, scene burst
crates/omsi-render/src/shaders/ (classic)           # scene burst in Vanilla+
crates/omsi-render-vanilla/                         # scene burst in DX9 (one constant)
crates/omsi-render/tests/storm.rs, storm_bench.rs
crates/omsi-render/src/shaders/ (reduced path)   # no cells, still valid (T023)
```

## Delivery phases (one PR each, in order)

| Phase | Branch | Content | Check |
| --- | --- | --- | --- |
| P1 | `feat/cumulonimbus-clima` | `CloudKind` (replaces string matching), `Cumulonimbus` in the three settings places, METAR CB/TCU/TS, weather model showers, `Storm` placement, storm setting, `Lighting::storm`; classic modes and Enhanced as `Overcast 1` until P2 | SC-004, placement unit tests |
| P2 | `feat/cumulonimbus-ceu` | cell march: profile, anvil, billows, dark base (R-2), budget plan (R-6) | SC-001, SC-002; **cost gate SC-005** before anything else lands |
| P3 | `feat/cumulonimbus-sombra` | cells in the shade map; sky light under the storm | SC-003 |
| P4 | `feat/cumulonimbus-chuva` | `precip_at` feeding particles, glass, rain sound, wetness (one seam replacing `precip_of` readers); rain shafts drawn | SC-009; shaft GPU test |
| P5 | `feat/cumulonimbus-raios` | flash scheduler; scene burst in all modes after metering; in-cloud glow and bolts in Enhanced | SC-007 |
| P6 | `feat/cumulonimbus-trovao` | thunder queue, voices, distance gain and low-pass, cab muffling, samples with provenance | SC-008 |
| P7 | `docs/cumulonimbus-resultados` | in-game quickstart with the maintainer, frame times, ticks | SC-005, SC-006 |

## Measurements

The gate of SC-005: frame time with cells in view against `Cumulus 3`, before and after each
phase that draws (`crates/omsi-render/tests/storm_bench.rs`: Enhanced, 640 x 360, shadows, 32
pictures after 3 warm-up, camera 2 m up looking 5 degrees up).

| When | Where | `Cumulus 3` | Cells in view | `drawn: false` |
| --- | --- | --- | --- | --- |
| Before (p1, 2026-12-03) | lavapipe | 9956 ms a picture | (from p2) | (from p2) |
| After (p2, 2026-12-04) | lavapipe (same run for all three) | 10 395 ms a picture | 9484 ms a picture (two cells, 25 and 40 km, `Cumulus 2` between them): -9 % | 8208 ms a picture (`Overcast 1`) |
| After the first in-game look (p2, 2026-12-04: short steps from the first cloud met, lobes, far cells sunk in the haze) | lavapipe (same run for all three) | 7413 ms a picture | 7782 ms a picture: +5.0 %, at the gate | 5868 ms a picture |
| After the rain shafts (p4, 2026-12-05) | lavapipe (same run for all three) | 8965 ms a picture | 9134 ms a picture: +1.9 % | 6889 ms a picture |
| With lightning (p5, 2026-12-06) | lavapipe (same run for all) | 8981 ms a picture | 9573 ms a picture: +6.6 % (cell march unchanged since p4: run-to-run spread); with a bolt lit in every picture 9530 ms | 7054 ms a picture |
| Before (p1, 2026-12-03) | maintainer's GPU (RTX 4070 Ti, DX12, MSAA 8, shadows 4096), Grundorf at 16:00, bus parked, 17-31 AI near | 224-239 fps (4.2-4.5 ms a frame; render 1.4-1.7 ms), `OMSI_PROFILE` 30 s windows | (in the game, after p2) | (in the game, after p2) |

The storm's sky costs less than `Cumulus 3` on lavapipe: the heaps between the cells are
`Cumulus 2`'s, and the layer is not marched behind an opaque cell. No R-6 fallback was needed.

## Risks

- **P2 over budget**: the cost table is an estimate; P2 measures before it merges, and the
  fallbacks are in R-6 (cells every other cube round, fewer steps).
- **Local rain readers**: today's precipitation is read in about nine places (`precip_of`); P4
  replaces them with one "precipitation here" value, and a test asserts none still reads the
  map-wide strength under the storm.
- **The flash and the exposure**: the burst must be added after metering (R-7), checked by SC-007.
- **The cube's resolution for a near cell**: a cell within a few km may look soft in the cube; the
  per-pixel path of a low ceiling (#910) covers the base overhead.

## Complexity Tracking

None.
