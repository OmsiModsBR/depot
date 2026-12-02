# Implementation Plan: Cumulonimbus storm clouds in Enhanced

**Branch**: one per delivery phase (see "Delivery phases") | **Date**: 2026-12-02 |
**Spec**: [spec.md](spec.md)

**Input**: spec 006 (clarified 2026-12-02: lightning and thunder in scope; Vanilla+ and DX9 show
`Overcast 1` with the flashes and thunder; rain only under the cells; one wetness value fed by the
rain at the player; at most 5 % frame time and a setting to turn the storm off). Code read at
`main` (after #917).

## Summary

A storm cell is too tall and too few to come out of the fair-weather layer: the layer is a 1400 m
shell marched in 56 steps, and a cell is 8-12 km tall and stands alone. The plan adds the cells as
**a second, analytic volume** next to the layer, bounded by simple shapes so that the march only
runs where a ray meets a cell:

1. **Weather → storm** (CPU, `omsi-app` weather + `omsi-content` METAR + launcher-core): the new
   `Cumulonimbus` type, the METAR `CB`/`TCU`/`TS` forms, and the weather model's shower term give
   a `Storm` (cell count, base, tropopause). Cells are placed deterministically from the weather
   and the date over a 120 km square round the map, drift with the existing cloud drift, and grow
   and decay over about an hour (FR-001..003, 007, 012).
2. **Renderer input** (`omsi-render` `Lighting::storm`, `Enhanced` uniform): up to 8 cells as
   `vec4` (x, y, base radius, top) + `vec4` (anvil radius, anvil lean x/y, strength), only those
   whose bounds come within 60 km of the camera.
3. **Sky march** (`sky_light.wgsl`): per ray, intersect each cell's bounding cylinder (base to top,
   radius = max(base radius, anvil radius)); march the nearest hits in up to 48 steps across the
   overlap, before or after the layer's march by distance. Density = a cell profile (radius
   narrowing with height up to 0.7 of the top, then the anvil: a flat disc growing to the anvil
   radius, offset downwind) times the existing shape and detail noise for billows. Light: the same
   sun march (six steps, but growing to some 6 km) and multiple-scattering octaves; the ambient
   term is scaled by `exp(-k * od_up)`, the optical depth to the cell's top estimated analytically
   from the profile, which gives the dark base (FR-004..006, R-2).
4. **Rain shaft**: below the base, inside 0.6 of the base radius, a thin grey medium to the ground
   (extinction about 1/2000 m), leaning with the wind, marched in the same loop (FR-008).
5. **Shade map**: `fs_cloud_shade` adds the cells' optical depth along the light ray (analytic
   chord through the profile, no texture fetch per step), so cells and anvils shade the scenery
   and the moonlight with spec 005's map (FR-009).
6. **Sky light under the storm**: on the CPU, the share of the upper hemisphere a cell's base
   covers from the camera (solid angle of its base disc at its height, softened at the rim) scales
   the sky's SH irradiance and the reflection probe's strength towards an overcast-dark level
   (FR-010, R-4). The exposure keeps spec 005's rule (a quarter of the loss made up).
7. **Local rain** (`omsi-app` weather): under the storm, the precipitation at the camera is the
   weather's strength times a radial profile of the nearest cell's rain shaft (full in the core,
   smoothstep to zero over the outer quarter). That value replaces the map-wide strength for the
   falling rain or snow, the glass drops and the rain sound, and soaks or dries today's single
   wetness value at today's rates (FR-017..FR-020).
8. **Lightning and thunder**: a CPU scheduler per active cell (Poisson, a few flashes a minute when
   mature, seeded like the placement) emits flashes: kind, point, strength, 0.1-0.5 s envelope with
   1-3 flickers. The renderer gets the current flash as a light: in Enhanced it lights the cell's
   volume from inside (an extra in-scatter term at the flash point) and the bolt is drawn as a
   branched emissive line from base to ground; in every mode the scene gets a short directional
   burst from the flash, added after the exposure is metered so that it does not adapt to it.
   Thunder is queued at distance / 343 m/s on the sound system as a 3-D outside sound (muffled in
   the cab like the others), quieter and low-passed with distance, crack below 1 km, rumble beyond
   (FR-013..FR-016).
9. **Classic modes**: the new type shows the `Overcast 1` sky in Vanilla+ and DX9, with the
   lightning's burst on the scene and the thunder (FR-011).
10. **Storm setting**: one boolean in the graphics settings (launcher, Esc menu), on by default;
    off, the weather side turns `Cumulonimbus` into `Overcast 1` before anything else sees it, so
    no other code needs to know (FR-021).

## Technical Context

**Language/Version**: Rust (workspace toolchain), WGSL.
**Primary Dependencies**: wgpu; no new crate.
**Testing**: unit tests for METAR, custom weather and placement; GPU tests on lavapipe in
`crates/omsi-render/tests/` (sky picture, shade map, cost), as for spec 005.
**Target Platform**: Windows and Linux desktop; the reduced shader path (phones) keeps no cells.
**Performance Goals**: SC-005, frame time with cells within 5 % of `Cumulus 3`. The cells go into
the sky cube, which is redrawn amortised, so most of the cost is per cube redraw, not per frame.
**Constraints**: no new texture binding (the cells are a uniform); WGSL loop bounds through
`trips()` (DX12 unroll, #324).

## Research

- **R-1 Why not raise the layer's top**: a 12 km shell marched in 56 steps gives 200-plus m steps
  through fair-weather heaps (visible banding) and marches empty sky almost everywhere. Bounded
  cells cost only where they are. Real-time references use the same split: a cloud layer plus
  hand-placed or weather-placed towering cells (Hillaire, "Physically Based Sky, Atmosphere and
  Cloud Rendering in Frostbite", 2016; Schneider, "Nubis" talks, SIGGRAPH 2015/2017/2022, which
  describe cumulonimbus as a separate, taller cloud type with an anvil).
- **R-2 Dark base**: the base of a deep cloud is dark because almost no light from above gets
  through 8 km of cloud; multiple-scattering octaves alone keep it too bright. An ambient term
  scaled by the optical depth above (an analytic chord through the profile) gives it at no fetch
  cost. Target: a base radiance under a fifth of a fair-weather base under the same sky.
- **R-3 Sizes**: base radius 3-6 km, top 8-12 km (tropopause by latitude and season: 11 km
  default), anvil radius 1.5-3 times the base radius, leaning with the upper wind. A real
  thunderstorm cell lives for 30-60 minutes; the strength ramp covers that.
- **R-4 Sky light**: the SH irradiance is CPU-side (`sky/atmosphere.rs`) and blind to the clouds
  drawn; a solid-angle estimate from the cell list is cheap and keeps the CPU/GPU split. A cell
  covering half the sky above the camera halves the sky light and greys what is left.
- **R-5 Placement**: a jittered grid seeded by the weather's name, date and map; the count by cover
  (FEW 1, SCT 2-3, BKN 4-6 within the 120 km square). No cell is placed or removed within 60 km
  of the camera at once: a cell grows from strength 0 instead (FR-012).

## Constitution Check

- II (OMSI fidelity): OMSI 2 has no storm cloud; nothing here claims OMSI behaviour.
- V (domains): the storm is a weather domain value (`omsi-app` weather), passed to the renderer as
  data (`Lighting::storm`); the shaders stay in `modes/enhanced` and the shared sky module.
- VI (tests outside `src/`): all new tests in `tests/` folders.
- VII (performance): a new feature that widens scope; before/after frame times on lavapipe and
  on the maintainer's GPU go in this plan (SC-005).
- VIII (provenance): thunder recordings are Depot's own or freely licensed, source and licence
  recorded in `UPSTREAM.md`-style notes.
- IX (small changes): one PR per phase below.
- X (lean code): one new setting only (FR-021), applied at the weather's entry; the classic modes
  and the setting both reuse the `Overcast 1` path.

## Delivery phases (one PR each, in order)

| Phase | Branch | Content | Check |
| --- | --- | --- | --- |
| P1 | `feat/cumulonimbus-clima` | `Cumulonimbus` type (launcher, Esc menu, Alt form), METAR CB/TCU/TS, weather model showers, `Storm` placement, `Lighting::storm`, storm setting (FR-021); classic modes as `Overcast 1` | unit tests (SC-004), placement determinism |
| P2 | `feat/cumulonimbus-ceu` | cells in the sky march: profile, anvil, billows, dark base | GPU tests SC-001, SC-002; cost test (SC-005) |
| P3 | `feat/cumulonimbus-sombra` | cells in the shade map; sky light under the storm | GPU test SC-003 |
| P4 | `feat/cumulonimbus-chuva` | rain shafts drawn; precipitation at the camera from the cells; wetness fed by it | GPU test (grey column below the base); unit test SC-009 |
| P5 | `feat/cumulonimbus-raios` | flash scheduler, in-cloud light and bolts (Enhanced), scene burst (all modes), exposure not adapting | GPU test SC-007; scheduler unit tests |
| P6 | `feat/cumulonimbus-trovao` | thunder: delay, distance attenuation and low-pass, cab muffling, licensed sounds with provenance | unit test SC-008 |
| P7 | `docs/cumulonimbus-resultados` | in-game check with the maintainer, frame times, ticks | SC-005, SC-006 |

## Risks

- **Local rain vs. the rest of the weather code**: today's precipitation is one value read in many
  places (particles, glass, sound, wetness, lighting's rain cover). P4 routes them all through one
  "precipitation here" value; a missed reader would rain on a dry street.
- **The flash and the exposure**: the burst must be added after metering, or the picture dims for
  seconds after each flash.

- **The cube's resolution** may show a near cell's towers soft; a cell within a few km is drawn
  per pixel, as the low ceiling is (#910).
- **Cost at the horizon**: rays near the horizon cross several bounding cylinders; capped at the
  two nearest cells per ray.
- **Look**: an analytic profile can look like a cylinder; the shape and detail noise must break
  its outline. The maintainer's reference photographs are the judge (SC-006).

## Complexity Tracking

None beyond the second volume, justified in R-1.
