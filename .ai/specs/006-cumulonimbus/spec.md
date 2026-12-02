# Feature Specification: Cumulonimbus storm clouds in Enhanced

**Feature Branch**: one per delivery phase (see `plan.md`)

**Created**: 2026-12-02

**Status**: Clarified (`/speckit-clarify` session 2026-12-02, 5 questions)

**Input**: User description (maintainer, 2026-12-01): "Plan the implementation of cumulonimbus
clouds, dark storm clouds", with a photograph of a towering storm cloud over flat land: a tall,
dark grey column with a flat, darker base, bright sunlit edges and gaps, and lower dark heaps
around it.

## Context

What Depot does today (code at `main`, 2026-12-02):

- **The Enhanced clouds are one layer of fair-weather heaps.** `sky_light.wgsl` ray-marches a
  1400 m deep shell from the weather's cloud base (spec 005). The heaps narrow upwards and stop at
  the top of the layer. Nothing grows to the 8-12 km of a storm cloud, and there is no anvil.
- **A cloud is never dark from below for the right reason.** The light inside a heap is the sun
  through the cloud towards the sun plus an ambient term taken from the whole sky's irradiance
  (`sky_top`, `ground`). The ambient part does not know how much cloud lies above the point, so
  the base of a deep cloud stays as bright as the base of a thin one.
- **The weather has no storm cloud.** The cloud types are `No clouds`, `Cumulus 1..3` and
  `Overcast 1` (`CUSTOM_CLOUDS`); a METAR's `CB` or `TCU` suffix on a cloud group is ignored and
  `TS` (thunderstorm) is stripped and read only as rain. The physical weather model already has a
  shower term ("a big cumulus on a sultry day") but no cloud that shows it.
- **The light under the clouds comes from the sky model, not from the clouds drawn.** The sky's
  irradiance (spherical harmonics) is worked out on the CPU from the atmosphere and the overcast
  value; a single storm cloud overhead would darken the direct sun through the shade map (spec 005)
  but not the sky light.

This feature adds the **cumulonimbus**: a few towering storm cells, from the weather's cloud base
up to near the tropopause, with a dark base, sunlit towers and an anvil spreading downwind at the
top, drawn in the Enhanced sky, casting their shade on the scenery and darkening the light under
them. It is a Depot feature of the Enhanced mode; it makes no claim about OMSI 2 (constitution,
principle II).

## Clarifications

### Session 2026-12-02

- Q: Do lightning and thunder belong in this spec or a later one? → A (maintainer): in this spec,
  both the flashes and the thunder (US5, FR-013..FR-016, SC-007, SC-008).
- Q: What do Vanilla+ and Vanilla (DX9) show for the new cloud type? → A (maintainer): the
  `Overcast 1` sky (closed grey, no sun), with the lightning's flash on the scene and the thunder as
  in Enhanced; no storm cloud is drawn there (FR-011).
- Q: Does the storm's rain fall over the whole map or only under a cell? → A (maintainer): only
  under a cell: rain on the windscreen, the falling drops and the rain's sound where a cell's rain
  shaft is, a dry street a few kilometres away (US6, FR-017..FR-019, SC-009).
- Q: How do the wet road and the puddles follow a rain that falls only under a cell? → A
  (maintainer): the one wetness value of today, fed by the rain at the player's position: the
  roads round the player get wet while it rains there and dry afterwards; no wetness map per place
  (FR-020).
- Q: How much frame time may the storm cost with cells in view? → A (maintainer): at most 5 % more
  than `Cumulus 3`, and a setting that turns the storm off even when a METAR reports one (FR-021,
  SC-005). Refined in planning (maintainer, 2026-12-02): the setting turns off the parts that cost
  the most; the planning estimate puts all of the cost in the drawn cells, so it turns those off and
  keeps the local rain, the flashes on the scene and the thunder.


## User Scenarios & Testing *(mandatory)*

### User Story 1 - A storm cloud on the horizon (Priority: P1)

A player drives on a summer afternoon with the `Cumulonimbus` cloud type in Enhanced. Some tens of
kilometres away a storm cloud rises far above the fair-weather heaps: a tall column of billows,
bright where the sun strikes its towers, grey to dark blue-grey on its shaded side, and almost
black along its flat base. At its top an anvil spreads out, drawn out downwind. Below the base a
grey curtain of rain reaches the ground. As the clouds drift with the wind, the cell moves slowly
across the sky.

**Why this priority**: the picture is the feature; it is what the maintainer's photograph shows.

**Independent Test**: render the sky with one cell 25 km away at 16:00 with the sun to the side:
the cell's top stands above 20 degrees of elevation from 25 km (SC-001); its base is darker than any part
of a `Cumulus 3` heap under the same sun; its sunlit side is brighter than its shaded side.

**Acceptance Scenarios**:

1. **Given** the `Cumulonimbus` type and the sun 40 degrees up, **When** the camera looks at a cell
   25 km away with the sun behind the camera, **Then** the towers are bright, the base is dark grey
   and the anvil is visible above.
2. **Given** the same cell with the sun behind it, **When** the camera looks towards it, **Then**
   the cell is a dark mass with a bright silver edge where the sun is close behind its rim.
3. **Given** wind from the west, **When** time passes, **Then** the cell and its anvil move east
   with the other clouds, and the anvil leans downwind.

---

### User Story 2 - Under the storm (Priority: P1)

A cell drifts over the player's route. The street darkens well beyond a fair-weather cloud's
shade: the sun goes out, and the light from the sky drops too, because a large part of the sky
overhead is the storm cloud's dark base. Looking up, the camera sees a low, dark, uneven ceiling.
When the cell moves on, the sun comes back.

**Why this priority**: a storm cloud that leaves the street lit like a cloudy day does not read
as a storm.

**Independent Test**: on a flat field under a cell, the ground's brightness (exposure fixed) is at
most a fifth of the same field in the sun, and below the shade of a `Cumulus 3` heap.

**Acceptance Scenarios**:

1. **Given** the camera under a cell's base, **When** the picture is drawn, **Then** there are no
   sun shadows and the sky light on the scene is darker than under an `Overcast 1` sky.
2. **Given** the camera 10 km from the cell in the sun, **When** the picture is drawn, **Then**
   the ground around the camera is lit as under a clear sky (the storm darkens only where it is).

---

### User Story 3 - The storm comes from the weather (Priority: P2)

The player gets storm clouds without editing files: by choosing `Cumulonimbus` in the launcher,
the Esc menu or the Alt bar's custom weather form, from a METAR that reports `CB`, `TCU` or a
thunderstorm (`TS`), or from the physical weather model on a hot, humid afternoon.

**Independent Test**: parsing a METAR `SBSP 011800Z 18010KT 9999 SCT030CB 30/22 Q1010` gives the
storm cloud type with its base at about 900 m; the three settings places list the same new type.

**Acceptance Scenarios**:

1. **Given** a METAR with `FEW030CB`, `SCT030CB`, `BKN030CB` or `TSRA`, **When** the weather is
   read, **Then** the cloud type is `Cumulonimbus` and the number of cells grows with the cover.
2. **Given** the physical weather model's shower term above its threshold, **When** the sky is
   drawn, **Then** cells form among the heaps, and dissolve again in the evening.

---

### User Story 4 - The storm in the shade map and at low sun (Priority: P3)

At low sun a cell's shadow falls tens of kilometres away from it; its anvil shades a wide band in
front of it. The cell keeps casting its shade on the scenery as spec 005's clouds do, including
on the moonlight at night.

### User Story 5 - Lightning and thunder (Priority: P2)

While a cell is active, lightning flashes inside it now and then: the cloud lights up from within
for a fraction of a second, sometimes a bolt reaches the ground below it, and the scene around the
camera brightens with the flash, more the nearer the cell. A few seconds later the thunder rolls
in, later and softer the farther the flash was (about 3 seconds per kilometre), a sharp crack when
it was close and a long low rumble when it was far.

**Why this priority**: it makes the storm read as a storm, but the cloud itself comes first.

**Independent Test**: with one cell 3 km away, a flash brightens the cell in the sky and the
ground around the camera in the same frame, and its thunder starts 8 to 10 seconds later; with
the cell 15 km away the thunder starts after about 45 seconds and is quieter and lower.

**Acceptance Scenarios**:

1. **Given** an active cell in view, **When** a flash happens, **Then** the cloud is lit from
   inside for 0.1 to 0.5 s, with one to three flickers.
2. **Given** a cell overhead, **When** a bolt strikes nearby, **Then** the whole scene flashes,
   shadows of the flash are not required, and the thunder follows within a second as a crack.
3. **Given** the camera inside the bus, **When** thunder plays, **Then** it is heard muffled as
   the other outside sounds are.

---

### User Story 6 - Driving into the shower (Priority: P2)

The player drives towards a cell's rain shaft under a dry sky. The first drops hit the windscreen
at its edge, the rain grows to a downpour under the cell's core and eases off again on the other
side; behind the cell the street is dry. The rain's sound, the drops on the glass and the falling
rain follow where the player is, not the weather as a whole.

**Why this priority**: a storm whose rain falls on the whole map at once does not read as a
passing shower; it needs the cells first.

**Independent Test**: with one cell whose rain shaft is 4 km across, the rain at a point is at its
strongest at the shaft's centre, zero beyond its edge, and changes smoothly across the edge.

**Acceptance Scenarios**:

1. **Given** the player 5 km from the only cell, **When** the weather is `Cumulonimbus`, **Then**
   no rain falls on the player and the windscreen stays dry.
2. **Given** the player under a cell's core, **When** the picture is drawn, **Then** the rain is
   at the weather's full strength.
3. **Given** a cell drifting over a standing bus, **When** time passes, **Then** the rain comes,
   peaks and stops at the bus as the shaft passes, the road round it gets wet, and it dries again
   at today's rate afterwards.

---

### Edge Cases

- The camera inside a cell (a tall building, the free camera at 2 km): the picture is dark grey
  fog, as the camera inside the cumulus layer is today; nothing breaks.
- A very low base (METAR `BKN005CB`, about 150 m): the cell stands from there, with no floor
  (spec 005, Q2).
- The sun below the horizon: the cell is lit by the sky's afterglow and the moon only; at night it
  is a darker shape against the stars.
- A device without the texture slot for the shade map: the storm still darkens the scene as a
  whole when a cell is over the camera (spec 005 fallback).
- Clouds off in the settings: no cells, no lightning and no thunder.
- Storm setting off with a METAR reporting `CB` or `TS`: Enhanced shows the `Overcast 1` sky; the
  rain still falls only under the (undrawn) cells, and the flashes and thunder go on (FR-021).
- A flash at night: much brighter relative to the scene than by day; the exposure must not jump
  after it (the flash is too short to adapt to).
- A weather file with rain and the `Cumulonimbus` type: the rain falls under the cells only; its
  strength is the peak under a core.
- Snow from a cell (a cold-season storm, METAR `TSSN`): falls under the cell as the rain does.
- Sound off or the game paused: no thunder; a thunder due while paused is dropped, not queued.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The weather MUST offer a `Cumulonimbus` cloud type in every place that offers cloud
  types (launcher, Esc menu, Alt bar form), and read it from a weather file's `[clouds]` type.
- **FR-002**: A METAR cloud group with a `CB` or `TCU` suffix, or a `TS` present weather group,
  MUST give the `Cumulonimbus` type, with the group's base and a number of cells that follows the
  group's cover (FEW, SCT, BKN/OVC).
- **FR-003**: The physical weather model MUST turn its shower term into storm cells, which form
  and dissolve with it.
- **FR-004**: Enhanced MUST draw each cell as a volume from the weather's cloud base up to its top
  (8 to 12 km above the map's height zero, whatever the base), wider at the base than in the middle, with an anvil at the top spread downwind.
- **FR-005**: The light inside a cell MUST darken with the cloud above the point: the base of a
  cell is darker than the base of a fair-weather heap under the same sky.
- **FR-006**: The fair-weather heaps of the layer MUST still be drawn around the cells.
- **FR-007**: The cells MUST drift with the wind as the other clouds do.
- **FR-008**: Below a cell's base Enhanced MUST draw a rain shaft: a grey curtain to the ground,
  leaning with the wind, where FR-017 puts the rain.
- **FR-009**: The cells MUST cast their shade on the scenery and on the moonlight through the
  shade map of spec 005.
- **FR-010**: Under a cell the sky light on the scene MUST drop with the share of the sky the cell
  covers, as seen from the camera.
- **FR-011**: Vanilla+ and Vanilla (DX9) MUST NOT change for the existing types; for the new type
  they MUST show the `Overcast 1` sky (closed grey, no sun) and MUST flash the scene with the
  lightning (FR-014) and play the thunder (FR-015); they draw no cells, rain shafts or bolts.
- **FR-012**: Placement MUST be deterministic for a weather and a time (the same session shows the
  same storm), and no cell MUST appear or vanish at once when the camera moves.

- **FR-013**: An active cell MUST flash with lightning at random intervals (a few per minute for
  a mature cell, none while it grows or dissolves): in-cloud flashes that light the cell from
  inside, and cloud-to-ground bolts drawn as a bright branched channel from the base to the ground.
- **FR-014**: A flash MUST light the scene in the same frame, as a short burst of light from the
  cell's direction whose strength falls with distance; the exposure MUST NOT adapt to it.
- **FR-015**: Each flash MUST be followed by thunder after its distance divided by the speed of
  sound (343 m/s), quieter with distance and with less of the high frequencies far away; inside a
  vehicle it is muffled like the other outside sounds.
- **FR-016**: Flashes and thunder MUST follow the same deterministic placement as the cells
  (FR-012) and MUST stop with the clouds setting off; the thunder MUST follow the game's sound
  settings.

- **FR-017**: Under the `Cumulonimbus` type the precipitation at a point MUST come from the cells:
  the weather's precipitation strength at a cell's core, falling to zero at the edge of its rain
  shaft (smoothly over the outer quarter of its radius), and none away from the cells.
- **FR-018**: The precipitation the player experiences (the falling rain or snow, the drops on
  the glass, the rain's sound) MUST follow the precipitation at the camera's position, in every
  graphics mode.
- **FR-019**: The other weather types MUST keep today's map-wide precipitation.
- **FR-020**: The roads' wetness and the puddles MUST keep today's single value for the scene, soaked
  and dried by the precipitation at the camera's position (FR-018) at today's rates; there is no
  wetness that differs from place to place.
- **FR-021**: A setting (on by default) MUST turn the storm's drawn volumes off in Enhanced, in every
  place that offers the graphics settings, whether the storm was chosen or taken from a METAR or
  the weather model: off, Enhanced shows what Vanilla+ and DX9 show (FR-011), the `Overcast 1`
  sky with no cells, anvils, rain shafts, bolts or in-cloud light, while the rain under the cells
  (FR-017..FR-020), the flashes on the scene (FR-014) and the thunder (FR-015) stay, being nearly
  free (plan, research R-6).

### Key Entities

- **Storm cell**: a position (moving with the wind), a radius at the base, a top height, an anvil
  radius and a strength (0..1: growing, mature, dissolving).
- **Flash**: a cell, a time, a kind (in-cloud or to the ground), a point and a strength; its
  thunder is due at the time plus distance / 343 m/s.
- **Storm**: the weather's cells: how many, their base height (the weather's cloud height) and the
  tropopause height their anvils spread at.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A cell 25 km away rises above 20 degrees of elevation, its top at least 8 km high
  (GPU test on the sky).
- **SC-002**: The mean brightness of a cell's base is below that of a `Cumulus 3` heap's base under
  the same sun and exposure (GPU test).
- **SC-003**: A field under a cell gets at most a fifth of the light of the same field in the sun
  (exposure fixed), and less than under an `Overcast 1` sky (GPU test).
- **SC-004**: The METAR forms of FR-002 parse to the new type with the right base (unit tests).
- **SC-005**: The Enhanced frame time with cells in view stays within 5 % of the frame time with
  `Cumulus 3`, measured on lavapipe and on the maintainer's GPU (constitution, principle VII: a
  new feature, so the measurements before and after go in the plan); with the storm setting off
  it is the same as `Overcast 1`.
- **SC-006**: The maintainer judges the look in the game against reference photographs.
- **SC-007**: A flash lights the cell and the ground in the same frame, and the picture's
  exposure is the same a second after the flash as before it (GPU test).
- **SC-008**: Thunder starts within 0.1 s of distance / 343 m/s after its flash, and a far
  thunder is quieter than a near one (unit test of the scheduler).
- **SC-009**: The precipitation at a point is the full strength at a cell's core, zero beyond
  its rain shaft, and never changes by more than 5 % of full strength per 50 m across the edge
  (unit test).

## Assumptions

- Storm cells, rain shafts and bolts are drawn only in Enhanced; Vanilla+ and DX9 show the
  `Overcast 1` sky with the flashes on the scene and the thunder (FR-011).
- Thunder sounds are Depot's own or freely licensed recordings, with their source and licence
  recorded (constitution, principle VIII); no OMSI 2 sound file is required.
- The sky cube's amortised redraw (spec 005) is fast enough for cells that move a few metres a
  second at tens of kilometres; a cell overhead is drawn per pixel as the low ceiling is (#910).
