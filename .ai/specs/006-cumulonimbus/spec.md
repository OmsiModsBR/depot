# Feature Specification: Cumulonimbus storm clouds in Enhanced

**Feature Branch**: one per delivery phase (see `plan.md`)

**Created**: 2026-12-02

**Status**: Draft (open questions in "Clarifications")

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

Open (to be settled with `/speckit-clarify` or by the maintainer):

- Q1: Lightning and thunder: in this spec, or a later one? Proposed: later (this spec draws the
  cloud and its light; flashes, their light on the scene and thunder sound are a spec of their own).
- Q2: What do Vanilla+ and Vanilla (DX9) show for the new cloud type? Proposed: what they show for
  `Overcast 1` (closed grey sky, no sun), since they draw no volumetric clouds.
- Q3: Is the rain local to a cell (a dry street a few kilometres from a shower) or the weather's
  rain everywhere, as today? Proposed: as today (one rain for the whole map); the cells only draw
  rain shafts in the distance.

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
the cell's top stands above 30 degrees of elevation from 25 km; its base is darker than any part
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

### Edge Cases

- The camera inside a cell (a tall building, the free camera at 2 km): the picture is dark grey
  fog, as the camera inside the cumulus layer is today; nothing breaks.
- A very low base (METAR `BKN005CB`, about 150 m): the cell stands from there, with no floor
  (spec 005, Q2).
- The sun below the horizon: the cell is lit by the sky's afterglow and the moon only; at night it
  is a darker shape against the stars.
- A device without the texture slot for the shade map: the storm still darkens the scene as a
  whole when a cell is over the camera (spec 005 fallback).
- Clouds off in the settings: no cells.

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
  (8 to 12 km), wider at the base than in the middle, with an anvil at the top spread downwind.
- **FR-005**: The light inside a cell MUST darken with the cloud above the point: the base of a
  cell is darker than the base of a fair-weather heap under the same sky.
- **FR-006**: The fair-weather heaps of the layer MUST still be drawn around the cells.
- **FR-007**: The cells MUST drift with the wind as the other clouds do.
- **FR-008**: Below a cell's base Enhanced MUST draw a rain shaft: a grey curtain to the ground,
  leaning with the wind.
- **FR-009**: The cells MUST cast their shade on the scenery and on the moonlight through the
  shade map of spec 005.
- **FR-010**: Under a cell the sky light on the scene MUST drop with the share of the sky the cell
  covers, as seen from the camera.
- **FR-011**: Vanilla+ and Vanilla (DX9) MUST NOT change for the existing types; for the new type
  they show what Q2 settles.
- **FR-012**: Placement MUST be deterministic for a weather and a time (the same session shows the
  same storm), and no cell MUST appear or vanish at once when the camera moves.

### Key Entities

- **Storm cell**: a position (moving with the wind), a radius at the base, a top height, an anvil
  radius and a strength (0..1: growing, mature, dissolving).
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
- **SC-005**: The Enhanced frame time with cells in view stays within 10 % of the frame time with
  `Cumulus 3`, measured on lavapipe and on the maintainer's GPU (constitution, principle VII: a
  new feature, so the measurements before and after go in the plan).
- **SC-006**: The maintainer judges the look in the game against reference photographs.

## Assumptions

- Storm cells are drawn only in Enhanced; the other modes keep their cloud pictures (FR-011).
- The rain stays the weather's rain for the whole map (Q3); a local shower is a later feature.
- Lightning and thunder are not part of this spec (Q1).
- The sky cube's amortised redraw (spec 005) is fast enough for cells that move a few metres a
  second at tens of kilometres; a cell overhead is drawn per pixel as the low ceiling is (#910).
