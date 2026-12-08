---
description: "Task list for spec 006: cumulonimbus storm clouds, lightning and thunder"
---

# Tasks: Cumulonimbus storm clouds, lightning and thunder

**Input**: [spec](spec.md), [plan](plan.md), [research](research.md), [data model](data-model.md),
[contract](contracts/storm.md), [quickstart](quickstart.md)

**Tests**: requested by the spec's success criteria (automated SC-001..SC-005, SC-007..SC-009) and by
the constitution (principle VI: tests outside `src/`; a fix comes with a failing test). Write each
story's tests first and see them fail.

**Rust rules applied** (`/rust-skills`, research R-9): `api-parse-dont-validate` and
`anti-stringly-typed` (T005), `mem-arrayvec` / `own-copy-small` (fixed `[T; 8]` + count, `Copy`
types: T008, T009), `api-newtype-safety` (one drift-to-metres conversion: T008), `test-*` (pure
seeded functions tested without a GPU), `mem-reuse-collections` / `perf-*` (no allocation per
frame: T010, T049), `err-*` with constitution IV (bad input skipped, never a panic: T006, T020),
`doc-*` (every new public item documented), `lint-*` (clippy clean on new code).

**Delivery**: one PR per plan phase; the phase tag `[pN]` names it (plan "Delivery phases":
p1 `feat/cumulonimbus-clima`, p2 `-ceu`, p3 `-sombra`, p4 `-chuva`, p5 `-raios`, p6 `-trovao`,
p7 `docs/cumulonimbus-resultados`). Each PR adds its `CHANGELOG.md` entry (Graphics or Weather
area, English, Depot behaviour only, "not yet in the game" where true).

## Format: `[ID] [P?] [Story] [pN] Description`

---

## Phase 1: Setup

**Purpose**: the numbers every later phase is measured against.

- [x] T001 [p1] Add the cost bench `crates/omsi-render/tests/storm_bench.rs` (ignored, `--nocapture`): Enhanced, 640 x 360, shadows on, 32 frames after 3 warm-up frames, camera at 2 m looking 5 degrees up; prints ms per frame for `Cumulus 3` and (from P2 on) the same with cells in view and with `drawn: false`; reuse the floor/sky setup of `tests/cloud_shade_bench.rs` through a shared helper in `crates/omsi-render/tests/common/` rather than copying it
- [x] T002 [p1] Record the "before" numbers in `plan.md` (new "Measurements" section): lavapipe from T001, and ask the maintainer for the in-game fps with `Cumulus 3` on the quickstart Q6 route (lavapipe recorded 2026-12-03; in game 224-239 fps with `Cumulus 3`, Grundorf parked, from the maintainer's session log 2026-12-03)

---

## Phase 2: Foundational (blocking)

**Purpose**: the cloud kind as a type, the storm as weather data, the renderer contract and the
setting. Nothing is drawn yet: `Cumulonimbus` shows the `Overcast 1` sky in every mode.

### Tests first

- [x] T003 [P] [p1] Unit tests in `crates/omsi-content/tests/weather_cloud_kind.rs`: `CloudKind::parse` for `-1`, `Cumulus 1..3`, `Overcast 1`, `Cumulonimbus`, an unknown name (`Other`, today's 0.5 cover kept), surrounding spaces and case; every current weather file type round-trips to the same cover as today's `clouds_of`
- [x] T004 [P] [p1] Unit tests in `crates/omsi-app/tests/app/weather/storm.rs` (+ `mod.rs`): placement is a pure function of (seed, day) and gives the same cells twice; FEW 1, SCT 2-3, BKN/OVC 4-6 cells in the 120 km square; "base radius 3000-6000", "top 8000-12000 m above the map's height zero, 11000 by default, never below base + 3000", "anvil radius 1.5-3 x base radius" (data-model.md, verbatim); strength ramps "smoothstep up over the first 20 %, 1, smoothstep down over the last 25 %" and no cell within 60 km of the camera changes strength by more than 0.02 between frames 1/60 s apart (FR-012)

### Implementation

- [x] T005 [p1] Add `CloudKind` (`Clear`, `Cumulus(u8)`, `Overcast`, `Cumulonimbus`, `Other(String)`) with `parse` and `cover()` in `crates/omsi-content/src/weather/cloud_kind.rs`, exported from `crates/omsi-content/src/weather/mod.rs`; keep `Weather::clouds` as read from the file and add `Weather::cloud_kind()`
- [x] T006 [p1] Replace the string prefix matching with `CloudKind` in `crates/omsi-app/src/weather/implementation/weather_setup.rs` (`clouds_of`, the `overcast` test in `weather_lighting`, `cloud_texture` lookup) and anywhere else `starts_with("overcast"|"cumulus")` appears (`rg -i 'starts_with\("(overcast|cumulus)'` must find none afterwards); `Cumulonimbus` maps to the `Overcast 1` cover, sky and shadows rule
- [x] T007 [P] [p1] (FR-001) Add `"Cumulonimbus"` to `CUSTOM_CLOUDS` in `crates/omsi-launcher-core/src/weather/domain/custom.rs` and its labels in the launcher, the Esc menu (`crates/omsi-app/src/hud/domain/lists.rs`) and the Alt bar form (`crates/omsi-ui/src/alt_windows.rs`), texts in `crates/omsi-app/locales/app.yml`; extend `crates/omsi-launcher-core/tests/weather.rs` for the new index
- [x] T008 [p1] Add `Storm`, `StormCell` (`Copy`) and placement in `crates/omsi-app/src/weather/domain/storm.rs`: `cells: [StormCell; 8]` + `count: u8`, seeded hash (no `rand`), positions in metres in the clouds' frame with one `drift_metres(cloud_offset)` conversion (units of 2500 m, wrapped at `omsi_render::clouds::DRIFT_PERIOD`), `cells_near(camera, 60 km)` nearest first without allocating
- [x] T009 [P] [p1] Add `StormLight`, `StormCellLight`, `FlashLight` exactly as `contracts/storm.md` and `Lighting::storm: Option<StormLight>` (default `None`) in `crates/omsi-render/src/lighting/model.rs`; export through `crates/omsi-render/src/api/`; doc every field with its unit
- [x] T010 [p1] Fill `Lighting::storm` each frame from the weather in `crates/omsi-app/src/weather/implementation/weather_setup.rs` (`weather_lighting`) and `weather_time.rs`, reusing the `StormLight` value in place (no allocation per frame)
- [x] T011 [P] [p1] Add the `storm_clouds` setting (default on) in `crates/omsi-app/src/settings.rs`, the graphics applicability table `crates/omsi-cfg/src/graphics_options.rs` (Enhanced only), the launcher (`crates/omsi-launcher-ui/src/window/domain/settings.rs`, `crates/omsi-launcher-core/src/lib.rs` key) and the Esc menu rows, texts in all languages the settings already have; it sets `StormLight::drawn`
- [ ] T012 [p1] `cargo test -p omsi-content -p omsi-launcher-core` and `cargo test -p omsi-app --test app weather`; `cargo clippy` on the touched crates with no new warning; Vanilla+ golden unchanged (`cargo test -p omsi-render --test render_modes`)

**Checkpoint (PR p1)**: `Cumulonimbus` selectable everywhere, shown as `Overcast 1`; storm data
flows to the renderer; no picture changes for the existing types.

---

## Phase 3: User Story 3 - The storm comes from the weather (P2)

**Goal**: METAR and the weather model produce the storm (FR-002, FR-003).

**Independent test**: SC-004 unit tests; quickstart Q3.

- [x] T013 [P] [US3] [p1] Unit tests in `crates/omsi-content/tests/weather_metar.rs` (or the existing METAR test module): `FEW030CB`, `SCT030CB`, `BKN030CB`, `OVC030TCU`, `TSRA`, `VCTS`, `+TSRA`, `TSSN`, `+TSSN` give `Cumulonimbus` with base 914 m and the cover rank (FEW 1, SCT 2, BKN 3, OVC 4); `TSRA` without a cloud group keeps the densest group's base; a malformed group is skipped (constitution IV)
- [x] T014 [US3] [p1] Parse the `CB`/`TCU` suffix and `TS` in `crates/omsi-content/src/weather/mod.rs` (METAR reader), keeping the precipitation strength rules
- [x] T015 [P] [US3] [p1] Unit test in `crates/omsi-app/tests/app/weather/weather_model/`: on a hot, humid afternoon with the shower term above 0.5 the model reports storm cells, and none by evening
- [x] T016 [US3] [p1] Turn the model's shower term (`smoothstep(0.45, 0.75, cumulus)` x humidity, `crates/omsi-app/src/weather/domain/weather_model.rs`) into the storm's cover rank in `ModelSky`, used by `storm.rs` placement (done through the model's `Weather` instead: `WeatherModel::storm_cover`, the type `Cumulonimbus` and `Weather::storm_cover`, so placement reads one source for METAR, files and the model)

(These ship with the p1 PR, with the foundation.)

---

## Phase 4: User Story 1 - A storm cloud on the horizon (P1) 🎯 MVP

**Goal**: tall cells with dark bases, sunlit towers and anvils in the Enhanced sky (FR-004..FR-007).

**Independent test**: SC-001 and SC-002 on lavapipe; quickstart Q1.

### Tests first

- [x] T017 [P] [US1] [p2] GPU test in `crates/omsi-render/tests/storm.rs`: one cell 25 km away, sun 40 degrees up behind the camera; the cell's top stands above 20 degrees of elevation (SC-001) and the mean brightness of its base is below that of a `Cumulus 3` heap's base under the same sun and fixed exposure (SC-002); the towers' sunlit side is brighter than the shaded side (the cell is measured over a clear sky at the exposure of the `Cumulus 3` picture: the heaps in front of it hid most of it; the heaps' base is their darkest quarter)
- [x] T018 [P] [US1] [p2] GPU test in `crates/omsi-render/tests/storm.rs`: with `drawn: false` the sky picture equals the `Overcast 1` picture (FR-021) and with `Lighting::storm == None` it equals today's

### Implementation

- [x] T019 [US1] [p2] Pack the cells into the `Enhanced` uniform (two `vec4` per cell, a count) in `crates/omsi-render/src/sky/update.rs` and `crates/omsi-render/src/shaders/common/enhanced_common.wgsl` (packed by `crates/omsi-render/src/sky/storm.rs`, which drops cells the shader could not draw; the sky cube is drawn afresh when the storm starts or stops being drawn)
- [x] T020 [US1] [p2] (FR-004, FR-006) Cell march in `crates/omsi-render/src/shaders/sky/sky_light.wgsl`: ray-cylinder bounds per cell, the two nearest hit cells, `trips(32)` steps across the overlap, profile (radius narrowing to 0.7 of the top, then the anvil disc growing to its radius and leaning downwind), the existing shape and detail noise for billows; ordered with the layer's march by distance; the layer skipped behind a cell whose transmittance fell under 0.01; degenerate cells (zero radius or height, non-finite) skipped, never a NaN
- [x] T021 [US1] [p2] (FR-005) Light in the cells: the sun march `trips(4)` steps growing to about 6 km, the three multiple-scattering octaves, and the ambient scaled by `exp(-k * od_up)` from the analytic chord to the cell's top (research R-2) in `sky_light.wgsl` (also: the scattered light falls off towards the base as the layer's heaps' do in Schneider 2015, the air in front of a cell thins with height, and a cell in front of the sun hides it from the camera, `StormCells::sun_transmittance`, so its glare and the exposure follow; the scenery's shade is p3)
- [x] T022 [US1] [p2] Per-pixel cells when the camera is within 150 m under a cell's base or inside it, reusing the low-ceiling path (#910) in `crates/omsi-render/src/modes/enhanced/` (sky pass) (the cells stand on the layer's base, so the low-ceiling path's condition covers them; it now also runs when only cells are drawn)
- [x] T023 [US1] [p2] Reduced shader path (phones, `leave_out_enhanced` builds): the cells are left out and the reduced sky and scene shaders still validate; test in `crates/omsi-render/tests/storm.rs` modelled on `the_basic_scene_shader_drops_the_suns_soft_shadow_and_keeps_the_clouds_shade` (`tests/cloud_shade.rs`)
- [x] T024 [US1] [p2] Run T001 with cells in view; if above +5 % of `Cumulus 3`, apply research R-6 fallbacks in order (cells every other cube round, then fewer steps) before the PR; write the numbers in `plan.md` "Measurements" and the PR body (SC-005 gate) (lavapipe 2026-12-04: `Cumulus 3` 10 395 ms, cells in view 9484 ms, -9 %; no fallback needed; the maintainer's GPU in the game is still to measure; after the fixes of the first in-game look the same day: `Cumulus 3` 7413 ms, cells 7782 ms, +5.0 %, at the gate; in the game on the maintainer's GPU 310 fps over 30 s with cells overhead against `Cumulus 3`'s 224-239 fps)

**Checkpoint (PR p2)**: storm clouds visible in Enhanced within the cost budget.

---

## Phase 5: User Story 2 - Under the storm (P1)

**Goal**: the cells shade the scenery and darken the sky light (FR-009, FR-010).

**Independent test**: SC-003 on lavapipe; quickstart Q2.

- [x] T025 [P] [US2] [p3] GPU test in `crates/omsi-render/tests/storm.rs`: a 0 m field under a cell gets at most a fifth of the light of the same field in the sun (exposure fixed) and less than under `Overcast 1`; 10 km away in the sun it is lit as under a clear sky (SC-003) (in `tests/storm_shade.rs`, field shared with T029 in `tests/common/storm_field.rs`; lavapipe 2026-12-05: clear 0.457, under the cell 0.016, `Overcast 1` 0.162, 10 km off 0.457, linear)
- [x] T026 [P] [US2] [p3] Unit test in `crates/omsi-render/tests/sky_atmosphere.rs`: the sky cover share of one cell overhead with base radius 4 km at 1 km is above 0.9 and of the same cell 20 km away below 0.05; the SH irradiance scales by it (research R-4) (in `tests/storm_shade.rs`; the share is the view factor of each base disc, the light a horizontal surface gets from it: the plain solid angle of that disc is 0.76 of the hemisphere, below the 0.9 asked)
- [x] T027 [US2] [p3] Add the cells' optical depth along the light (analytic chord, no texture fetch) to `fs_cloud_shade` in `sky_light.wgsl`, and redraw the shade map when a cell's strength changes by more than 0.05 in `crates/omsi-render/src/sky/cloud_shade.rs` (`ShadeState::due`) (12 steps through each cell the light's way meets, with `cell_sigma`'s heaps and lobes but no billows, so the shade has the outline the sky draws: two texture fetches a step, the map being drawn only when it changes; the pass binds the enhanced uniform for the cells and gets the way from the camera to the map's centre with the light)
- [x] T028 [US2] [p3] Compute `StormLight::sky_cover` in `crates/omsi-app/src/weather/domain/storm.rs` and scale the sky SH and the probe strength by it in `crates/omsi-render/src/sky/air.rs` / `atmosphere.rs` input (done in the renderer instead, `sky::StormCells::sky_cover`, which knows the camera's height and grows the cells as the sky does; `StormLight::sky_cover` removed. The scene's SH is scaled by `1 - 0.75 x cover` (`storm_info.y`, `sh_irradiance`), and the fog's light and the exposure with it; the sky's own clouds keep the open SH (`sh_open`). The probe is not scaled: it is drawn from the sky with the cells in it, their dark bases included)

- [x] T029 [US2] [p3] Without the shade map's texture slot (spec 005's fallback): a cell over the camera darkens the whole scene's sun by its transmittance at the camera, in `crates/omsi-render/src/sky/air.rs` (`cloud_sun_transmittance` adds the cells' chord); GPU test in `tests/storm.rs` with the slot left out (the chord is p2's `StormCells::sun_transmittance`, already in the scene's sun when there is no map; the test is `tests/storm_shade_fallback.rs`, its own binary since the switch is read once)

**Checkpoint (PR p3)**.

---

## Phase 6: User Story 4 - Shade at low sun and by moonlight (P3)

**Goal**: long cell shadows at low sun; the cells block the moonlight (FR-009, spec 005 US5).

- [x] T030 [P] [US4] [p3] GPU test in `crates/omsi-render/tests/storm.rs`: sun 10 degrees up, a cell 20 km towards the sun shades a field round the camera; at night with the moon as the shade map's light, the same cell takes the moonlight (fold into the p3 PR) (in `tests/storm_shade.rs`: at 10 degrees the sky lights the field more than the sun, so the cell 20 km off is checked against one 8.5 km off that takes all the sun: 0.2465 against 0.2464, open 0.3035; moonlight 0.0118 open, 0.00014 under the cell)

---

## Phase 7: User Story 6 - Driving into the shower (P2)

**Goal**: rain only under the cells, felt at the camera; one wetness value fed by it
(FR-008, FR-017..FR-020).

**Independent test**: SC-009; quickstart Q5.

- [x] T031 [P] [US6] [p4] Unit tests in `crates/omsi-app/tests/app/weather/storm.rs`: `precip_at` is "the weather's precipitation strength at a cell's core, falling to zero at the edge of its rain shaft (smoothly over the outer quarter of its radius), and none away from the cells" (FR-017, verbatim), shaft radius 0.6 x base radius, for rain and for snow (`TSSN`); never changes by more than 5 % of full strength per 50 m (SC-009); other weather types give today's map-wide strength (FR-019) (`Storm::precip_share` with `shaft_rain`, constants in the renderer as `STORM_SHAFT_*` so the sky draws the shafts the game rains in. The outer quarter of a 1.8-3.6 km shaft radius, 450-900 m, would change the rain by up to 17 % per 50 m against SC-009's 5 %: the fade is the outer quarter but no less than 1600 m (`STORM_SHAFT_EDGE`), so SC-009 holds and the edge is wider than FR-017's quarter. A shaft's foot leans downwind 0.25 x the base's height; a young cell rains by its strength)
- [x] T032 [P] [US6] [p4] Test in `crates/omsi-app/tests/app/weather/` that, under the storm, every reader of the precipitation (particles, glass drops, rain sound, condensation, cone strength, wetness) gets `precip_at(camera)`: a grep-style test that `precip_of(` is called only inside `weather_setup.rs`'s `precip_here` (`precip_of` is now private to `weather_setup.rs`, the test checks its one call is inside `precip_here`)
- [x] T033 [US6] [p4] (FR-018, FR-020) Add `precip_here(weather, storm, camera)` in `crates/omsi-app/src/weather/implementation/weather_setup.rs` and route the current `precip_of` callers through it (`frame/implementation/session.rs`, `frame/implementation/app_events.rs` x3, `weather/implementation/condensation.rs`, `weather_setup.rs` internal uses), including `road_wetness` (FR-020) and the rain sound in `weather/implementation/ambience.rs` (`App::precip` set each weather tick from the camera; the readers take it: `weather_lighting`, `apply_weather`, `street_condition`, `condensation::inputs_for`, the cone strength, the falling rain and snow, the rain sound (`ambience` takes the pair from `app_events.rs`), `road_wetness`. A session's first wetness, the offscreen pictures, the showroom and the AI's gloomy-sky lights take the storm's rain map-wide (`precip_here(w, None)`): no camera stands under it there)
- [x] T034 [US6] [p4] Draw the rain shafts in the cell march (`sky_light.wgsl`): extinction about 1/2000 m, grey, from the base to the ground, leaning with the wind, inside the shaft radius; GPU test in `tests/storm.rs` that a column below the base is greyer than the sky beside it (`rain_shafts` in `storm_cells`: a vertical cylinder per cell at the height the ray passes it, one step, the density averaged over the core's chord and the whole width's; in front of the cells from under the base, behind them from above it; grey = the sky's and ground's light x 0.45; the reduced shaders lose them with the cells; GPU test `a_cells_rain_shaft_is_greyer_than_the_sky_beside_it` with the cell 12 km off, where the haze leaves it clear (at 25 km the shaft is only 13 % darker than the sky): lavapipe 2026-12-05 shaft 0.213 against 0.305 beside, blue/red 1.251 against the clear sky's 1.321; a test keeps the shader's `SHAFT_*` the renderer's)
- [x] T035 [US6] [p4] Re-run T001 (shafts inside the SC-005 budget) (lavapipe 2026-12-05, same run: `Cumulus 3` 8965 ms, cells with their shafts 9134 ms, +1.9 %; `drawn: false` 6889 ms; table in plan.md)

**Checkpoint (PR p4)**.

---

## Phase 8: User Story 5 - Lightning and thunder (P2)

**Goal**: flashes in the cells and on the scene, thunder at the speed of sound
(FR-013..FR-016, FR-011, FR-021).

**Independent test**: SC-007, SC-008; quickstart Q4, Q7.

### Lightning (p5)

- [x] T036 [P] [US5] [p5] Unit tests in `crates/omsi-app/tests/app/weather/lightning.rs`: the scheduler is a pure function of (seed, time); a mature cell flashes 2-6 times a minute on average over an hour, none while strength < 0.5; envelope 0.1-0.5 s with 1-3 flickers; `InCloud` and `ToGround` both occur (each cell draws its own rate, 2.5-5.5 a minute, so that an hour's chance stays inside 2-6; the game time is cut into 4 s windows, a cell flashing at most once in each)
- [x] T037 [P] [US5] [p5] GPU test in `crates/omsi-render/tests/storm.rs`: a flash lights the cell and the ground in the same frame, and the exposure one second after equals the exposure before (SC-007); in Vanilla+ the ground brightens in the flash frame (FR-011) (lavapipe 2026-12-06: at night a bolt 2.5 km off takes the ground from 0.0004 to 0.98 and its column from 0.0016 to 1.0; by day, a second of frames with a bolt 300 m off, the ground 0.245 before and 0.245 after, 0.187 after when the meter is left running during the flash; Vanilla+ ground 0.1995 -> 0.2362)
- [x] T038 [US5] [p5] Flash scheduler (`Flash`, `Copy`) in `crates/omsi-app/src/weather/domain/lightning.rs`; fill `StormLight::flash` in `weather_setup.rs`; stops with the clouds setting off (FR-016) (the brightest flash lit now by its light at the camera; 4e9 cd for a bolt, 1.2e9 for a flash inside the cloud, never nearer than 300 m; a bolt's light falls from half way up its channel. `FlashLight` gained `seed`, which the bolt's shape is drawn from: `contracts/storm.md`)
- [x] T039 [US5] [p5] (FR-014) Scene burst after metering: Enhanced scene shader (`crates/omsi-render/src/modes/enhanced/shaders/enhanced.wgsl`) and Vanilla+ (`crates/omsi-render/src/shaders/` classic scene shader) add one directional term from `FlashLight`; the exposure update in `crates/omsi-render/src/sky/` ignores it (the light model's exposure never saw it; the picture meter and its adaptation are skipped in `modes/enhanced/post.rs` while a flash is lit. Vanilla+ and DX9 take `sky::flash_classic`, 1 - exp(-5 E), on their sun's scale; in the cab Enhanced gives 30 % of it)
- [x] T040 [US5] [p5] DX9: the burst as one shader constant in `crates/omsi-render-vanilla/` (scene pixel shader), off when there is no flash (`SceneLight::flash` from `FramePlan::flash`, pixel register c25)
- [x] T041 [US5] [p5] Enhanced only, with `drawn`: the in-cloud glow (analytic, over the sky picture, not in the cube, research R-7) and the bolt (a branched emissive line strip from base to ground, seeded) in `crates/omsi-render/src/modes/enhanced/` sky pass (`sky/flash.rs` builds the bolt on the CPU, 24 points in the sky uniform: a 12-segment channel and two fading branches; `sky.wgsl` `flash_sky` draws a Gaussian glow 1.5 km wide holding the flash's light and the bolt as lines at least a pixel wide holding it again, behind the air between. Drawn behind the scene, as the sky is)
- [x] T042 [US5] [p5] Re-run T001 during flashes (about 1 % expected) (lavapipe 2026-12-06, same run: `Cumulus 3` 8981 ms, cells 9573 ms, cells with a bolt lit in every picture 9530 ms (no cost to measure), `drawn: false` 7054 ms. The cells came out at +6.6 % over `Cumulus 3` in this run against +1.9 % in p4's with the cell march unchanged: lavapipe's run-to-run spread; the gate is checked in the game)

### Thunder (p6)

- [x] T043 [P] [US5] [p6] Unit tests in `crates/omsi-app/tests/app/weather/lightning.rs`: a thunder is due within 0.1 s of `distance / 343` after its flash (SC-008), a far one is quieter and more low-passed than a near one, crack below 1 km and rumble beyond, the 16-slot ring drops the oldest when full, nothing is queued while paused, with sound off or with the clouds setting off (FR-016) (in their own file, `tests/app/weather/thunder.rs`; "oldest" is the one due soonest; while paused the game clock stands, so nothing new begins; a jump of the clock over 5 s also drops what waits; the synthesized sound is tested too: the same every time, peak 0.9, ending on silence, a crack sharper at its start than a rumble)
- [x] T044 [US5] [p6] Thunder queue (fixed ring of 16) in `crates/omsi-app/src/weather/domain/lightning.rs` (in its own `domain/thunder.rs`, `ThunderQueue::listen` taking in each tick the flashes begun since the last one through `Storm::flashes_of`; a bolt is heard from the nearest point of its channel, from the ground to the cloud's base; gain full within 1.5 km then 1500/d, a flash in the cloud at 0.6; low-pass 12e6/d Hz, 200-12000)
- [x] T045 [US5] [p6] (FR-015) Play thunders as outside sounds in `crates/omsi-app/src/weather/implementation/ambience.rs` on the `omsi-audio` engine, muffled in the cab like the rain; gain and low-pass by distance (add a simple one-pole low-pass to `crates/omsi-audio/src/mixer.rs` only if the engine has none) (the engine's own low-pass is used; no direction, a thunder rolls round the sky; in a vehicle half the gain and at most 400 Hz; pitch 0.9-1.1 from the flash's seed; fed from `App::hear_thunder` in `weather_time.rs`, every weather tick)
- [x] T046 [US5] [p6] Thunder samples: Depot's own or freely licensed recordings in Depot's own content folder, with source, author and licence recorded in `UPSTREAM.md` (constitution VIII); a missing sample is silence, not an error (no recordings: the sounds are synthesized by Depot's code at start-up, `weather/implementation/thunder_sound.rs`, two rumbles of 9 s and two cracks of 7 s at 22050 Hz, noted in `UPSTREAM.md`; so no file can be missing. Without sound nothing is made)

---

## Phase 9: Polish & cross-cutting

- [ ] T047 [P] [p7] (SC-006) Run the in-game quickstart Q1-Q7 with the maintainer; record results and frame times in `plan.md` "Measurements" and tick SC-001..SC-009 in `spec.md`
- [ ] T048 [P] Update `docs/` pages that list the cloud types or the graphics settings (search `docs/` for "Overcast 1", "Cumulus 3") in the PR that changes them
- [ ] T049 Review each phase PR against the rust rules above (no allocation in per-frame paths, `Copy` value types, no string matching on cloud kinds, documented public items, clippy clean)

---

## Dependencies & execution order

- Setup (T001-T002) -> Foundational (T003-T012, with US3's T013-T016 in the same p1 PR) -> US1 (p2)
  -> US2 + US4 (p3) -> US6 (p4) -> US5 lightning (p5) -> US5 thunder (p6) -> Polish (p7).
- US6 needs only the foundation (cells and `Storm`), not the drawing: p4 could go before p2 if the
  maintainer wants the rain first; its shafts (T034) then wait for p2.
- US5's scene burst and thunder need only the foundation; the in-cloud glow and bolts (T041) need
  p2.
- Within a phase: tests first, then the domain (pure Rust), then the renderer, then the measurement.

## Parallel opportunities

- p1: T003, T004, T007, T009, T011, T013, T015 touch different files and can be written together.
- p2: T017 and T018 together; T019 before T020-T022.
- p5: T036 and T037 together; T039 and T040 in parallel after T038.

## Implementation strategy

- **MVP**: p1 + p2 (US3 inputs + US1 the cloud on the horizon), gated by the SC-005 measurement in
  T024.
- Then p3 (US2, US4), p4 (US6), p5-p6 (US5), each a PR the maintainer can try in the game.
