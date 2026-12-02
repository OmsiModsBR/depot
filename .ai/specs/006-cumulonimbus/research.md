# Research: Cumulonimbus storm clouds, lightning and thunder

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

Code read at `main` after #917 (2026-12-02).

## R-1 Cells as a second, bounded volume

- **Decision**: draw the cells as an analytic volume beside the fair-weather layer: each cell has a
  bounding cylinder (base to top, radius = max(base radius, anvil radius)); a ray marches a cell
  only across its overlap with that cylinder.
- **Rationale**: the layer is a 1400 m shell marched in 56 steps (`sky_light.wgsl`
  `CLOUD_STEPS`); raised to 12 km its steps grow past 200 m (banding in the heaps) and it marches
  empty sky almost everywhere. Bounded cells cost only where they are.
- **Alternatives**: raise the layer's top (rejected above); a separate low-resolution volume
  texture per cell (a texture binding the Enhanced path has no slot for, `ENHANCED_SAMPLED_TEXTURES`;
  and regenerated when a cell grows).

## R-2 The dark base

- **Decision**: in the cell march, scale the ambient term by `exp(-k * od_up)`, `od_up` the optical
  depth from the point to the cell's top, from an analytic chord through the cell profile (no
  texture fetch).
- **Rationale**: today's ambient (`sky_top`, `ground` in `cloud_layer`) ignores the cloud above;
  under 8 km of cloud almost no sky light gets through, which is what makes a storm base dark.
- **Alternatives**: more multiple-scattering octaves (still too bright, costlier).

## R-3 Sizes and life

- **Decision**: base radius 3-6 km, top 8-12 km (11 km default), anvil radius 1.5-3 x the base
  radius leaning downwind; life 30-60 min (strength ramps 0 -> 1 -> 0); FEW 1, SCT 2-3, BKN/OVC
  4-6 cells in a 120 km square.
- **Rationale**: typical single-cell and multicell thunderstorm sizes (textbook meteorology); the
  placement count keeps 1-3 cells in a 60 km view.

## R-4 Sky light under the storm

- **Decision**: the CPU scales the sky's SH irradiance and the probe's strength by the share of the
  upper hemisphere the cells' bases cover from the camera (solid angle of each base disc).
- **Rationale**: the SH comes from `sky/atmosphere.rs` on the CPU and never sees the drawn clouds.

## R-5 Placement

- **Decision**: a jittered grid over a 120 km square, seeded by the weather's identity and the
  day; cells move with the existing cloud drift (`Lighting::cloud_offset`, wrapped at
  `clouds::DRIFT_PERIOD`, #917); a cell appears or leaves only by its strength ramp.
- **Rationale**: FR-012 (deterministic, nothing pops).

## R-6 Where the cost is (FR-021, SC-005)

Measured on lavapipe (software Vulkan), 640 x 360, Enhanced with shadows, 32 frames each, the
sky cube redrawn amortised as in the game (`SKY_CUBE_SIZE` 1024, 8 rounds every 4 frames):

| Picture | ms per frame |
| --- | --- |
| no clouds | 496-507 |
| `Cumulus 3` | 10 187-10 199 |

On the software rasteriser the cloud march is about 95 % of the Enhanced frame. On a real GPU it
is much smaller (the maintainer's spec 005 measure: about 242 fps with `Cumulus 3`), but the
march is still the part that scales. The estimate for each part of the storm, relative to the
cost of today's clouds:

| Part | Where it runs | Estimate | Why |
| --- | --- | --- | --- |
| Cells in the sky march (P2) | GPU, sky cube (amortised) and the per-pixel path near a low base | **largest: +5 to +15 % of the cloud cost** | the cube pixels whose ray meets a cell (10-20 % of the sky with cells in view) march up to 32 more steps, each with 4 light steps and the analytic `od_up`; the 56-step layer march is skipped behind an opaque cell |
| Rain shafts (P4) | GPU, same loop as the cells | small: +1 to +2 % | a few low-density steps below the base, inside the cell's bounds |
| Cells in the shade map (P3) | GPU, 1024² map, redrawn on change | negligible per frame | an analytic chord per texel, and the map is redrawn about once per km of drift |
| Sky light under the storm (P3) | CPU, once a frame | negligible | a solid angle per cell, at most 8 cells |
| Local rain (P4) | CPU, once a frame | negligible | distance to at most 8 cells, a profile, one value replacing the map-wide strength |
| Flash on the scene (P5) | GPU, scene shader | about 1 % while it flashes, 0 otherwise | one more directional light term per lit pixel, for 0.1-0.5 s |
| In-cloud flash and bolts (P5) | GPU, sky pass | under 1 % while it flashes | an analytic glow over the sky picture (not in the cube: the cube's amortised redraw takes 32 frames, longer than a flash) and a few dozen line segments |
| Thunder (P6) | audio thread | negligible | one voice per thunder |

- **Decision**: the cells' volume (and with it the rain shafts, the bolts and the in-cloud glow,
  which only make sense with a drawn cell) is the only part the storm setting turns off (FR-021).
  The local rain, the flashes on the scene and the thunder stay: they cost nearly nothing.
- **Budget plan for SC-005 (+5 %)**: 32 cell steps (not 48), 4 light steps (not 6), at most the two
  nearest cells per ray, the layer's march skipped where a cell in front is opaque; measured before
  and after P2 on lavapipe and on the maintainer's GPU. If P2 passes +5 %, halve the cube rounds'
  cell work (march cells every other round) before anything else.

## R-7 Lightning in an amortised sky

- **Decision**: the flash is not drawn into the sky cube; it is an additive term in the sky pass and
  a light in the scene, both for the current frame only, added after the exposure is metered.
- **Rationale**: the cube is redrawn over 32 frames (`SKY_CUBE_ROUNDS` x `SKY_CUBE_EVERY`), half a
  second; a flash is 0.1-0.5 s. Metering a flash would dim the picture for seconds after it.

## R-8 Thunder

- **Decision**: a CPU queue of thunders due at `t_flash + distance / 343`; each starts a voice on
  the existing `omsi-audio` engine as an outside sound (muffled in the cab like `Ambience`'s rain),
  volume falling with distance, a low-pass growing with distance; a crack sample below 1 km, a
  rumble beyond. Samples are Depot's own or freely licensed, provenance recorded.
- **Alternatives**: one sample pitch-shifted by distance (sounds artificial).

## R-9 Rust design (rust-skills)

- **Parse, don't validate** (`api-parse-dont-validate`, `anti-stringly-typed`): the cloud kind is
  a string compared by prefix in several places today (`clouds_of`, `weather_lighting`'s
  `overcast`, the METAR mapping). P1 introduces a `CloudKind` enum parsed once from the weather
  file and the METAR (`#[non_exhaustive]` not needed: an internal type), with `Cumulonimbus`.
- **Fixed capacity without heap** (`mem-arrayvec`, `own-copy-small`): at most 8 cells; `Storm`
  holds `[StormCell; 8]` and a count (no new dependency), `StormCell` and `Flash` are `Copy`.
- **Newtypes where units mix** (`api-newtype-safety`, `type-*`): the drift is in units of 2500 m
  while the cells live in metres; positions in the storm are plain metres in the clouds' frame
  (documented), and the conversion is one function, not repeated arithmetic.
- **Deterministic randomness** (`test-*`): the placement and the flash scheduler take an explicit
  seed and time, pure functions, so unit tests check them without a GPU.
- **No allocation per frame** (`mem-reuse-collections`, `perf-*`): the thunder queue is a small
  fixed ring; the renderer's storm uniform is written in place.
- **Errors** (`err-*`): a malformed METAR group is skipped as today, never a panic (constitution IV).
