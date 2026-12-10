# Feature Specification: Sky light inside vehicles in Enhanced

**Feature Branch**: one per delivery phase (see `plan.md`)

**Created**: 2026-12-06

**Status**: Clarified (2026-12-06, maintainer answers to 3 questions)

**Input**: User description (maintainer, 2026-12-06): "Plan this change": replace the Enhanced
cab lighting rule with how much of the sky each point inside a vehicle sees through its glass,
worked out from the vehicle's own meshes, and then add large-scale sky occlusion to the scene.
It follows the maintainer's report that in Enhanced, under an overcast sky, "the shadows almost
disappear, leaving above all the inside of the vehicles very bright. In real life, on an overcast
day, it is common to have to switch the lights on to make up for the missing sunlight."

## Context

What Depot does today in the Enhanced graphics mode (code at `main` 45d44c2):

- **The cab rule.** A surface of the player's vehicle counts as "cab" when it lies inside the
  vehicle's `[boundingbox]` and is not within 0.35 m of the box's outer faces (facing out). On
  every vehicle, faces pointing up below the roof line minus 0.3 m count as cab too. A cab
  surface does not get the sky's directional light: it gets 60 % of an even grey light equal to
  1.15 times the average of the light outside (six directions, sky and ground, without the
  direct sun), and the screen-space ambient occlusion is cut to 35 % of its strength there.
- **Nothing of the vehicle blocks the sky.** Roof, side walls, seats and floor of a bus cast sun
  shadows, but the sky's light reaches every point as if nothing stood above it; the only
  darkening is the screen-space occlusion, whose reach is at most one metre.
- **Under an overcast sky** there is no direct sun, so the "average light outside" is most of the
  light there is. By the code's formulas the inside of the bus comes out at roughly half to two
  thirds of the light on the street outside; inside a real bus lit only through its windows the
  share is roughly 5 to 20 %. Switching the saloon lights on hardly changes the picture.
- **In sunshine** the inside already looks like an inside, because the street is several times
  brighter. The shaded parts of the inside are still brighter than they would be.
- **Side effects of the rule:** wheel arches, tyre tops and suspension parts that fall inside
  the box are lit like the cab (too bright); the rear section of an articulated bus is outside
  the box and does not get the rule at all, except for its up-facing faces; other vehicles'
  insides (AI buses seen through their windows) get the full sky.
- The rule is a geometry heuristic that changes how a model tuned for OMSI looks, which the
  maintainer has asked to avoid (decision of 2026-11-20).

This feature replaces the cab rule with the sky each point of a vehicle really sees through the
vehicle's own body and glass, the same for every model, plus the light that this daylight and
the sun patches throw back inside. It is a Depot feature of the Enhanced mode. It is not an
OMSI 2 behaviour and the specification makes no claim about OMSI 2 (constitution, principle II).
Vanilla+ and Vanilla are not changed.

## Clarifications

### Session 2026-12-06

- Q1: Does the scenery's soft shade (US3) stay in this specification? → A (maintainer): yes, it
  stays here (phase P4).
- Q2: May the vehicle sky visibility volume be cached on disk between sessions? → A (maintainer): yes,
  especially where it cuts the processing done while the game runs (FR-014, phase P3).
- Q3: How should the darkening treat buses with very large or tinted windows? → A (maintainer): it
  must follow the alpha channel of the bus's own window textures. Some buses have a windscreen
  lighter than the side windows, or dark tints that let much less light in. Each pane lets the sky
  through by its own alpha where the ray crosses it, not by a fixed band (FR-002, FR-015, SC-001,
  SC-010).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The inside of the player's bus is as dark as its windows make it (Priority: P1)

A player drives in Enhanced on an overcast day, in the cab or in the saloon view. The saloon is
clearly darker than the street seen through the windows: brightest next to the windows and under
roof glass, darker towards the middle, under the seats and below the window line. When the driver
switches the saloon lights on, the saloon gets visibly brighter. On a sunny day the sun patches
through the windows look as they do today, and the shaded parts of the saloon are somewhat darker
than today but not black, because the sunlit street, the sun patches and the walls throw light
back inside.

**Why this priority**: It is the defect the maintainer reported, and the vehicle the player sits
in fills most of the picture.

**Independent Test**: Same bus, place and time (12:00), once with an overcast sky and once with a
clear sky. Compare the brightness of a mid-grey seat inside with a comparable surface outside, and
the saloon with lights off and on.

**Acceptance Scenarios**:

1. **Given** an overcast sky at noon and the saloon lights off, **When** the player looks from the
   driver's seat into the saloon, **Then** the seats and the floor away from the windows show at
   most a quarter of the brightness of a comparable surface on the street.
2. **Given** the same scene, **When** the saloon lights are switched on, **Then** the saloon gets
   visibly brighter.
3. **Given** a clear sky with the sun shining through the side windows, **When** the player looks
   at a sun patch on a seat, **Then** the patch has the same brightness as before this feature.
4. **Given** the same clear sky, **When** the player looks at a seat in the shade inside the bus,
   **Then** it is darker than before this feature, and the parts near the windows stay brighter
   than the middle of the saloon.
5. **Given** any weather, **When** the player looks at the outside of the player's bus (paint,
   windows, roof), **Then** it looks as it does today, except in the hollows the body itself
   covers (wheel arches, under the bumpers), which get darker.
6. **Given** an articulated bus, **When** the player looks along the saloon, **Then** every
   section follows the same rule, and the bellows do not let the whole sky into the joint.

---

### User Story 2 - Every vehicle's inside follows the same rule (Priority: P2)

A player waits at a stop on an overcast day. The AI buses and cars driving past show a dark inside
through their windows, with passengers and seats lit by the light that comes through the glass,
as the player's own bus does.

**Why this priority**: After US1 the player's bus would be the only vehicle with a correct inside;
other buses would look lit from within by comparison.

**Independent Test**: Stand outside next to a parked AI bus of the same type as the player's,
overcast, noon: the inside seen through its windows matches the player's bus seen from outside.

**Acceptance Scenarios**:

1. **Given** an AI bus of the same type as the player's, **When** both are seen from outside in
   the same light, **Then** their insides look the same.
2. **Given** a vehicle type whose sky visibility volume is still being prepared, **When** it appears, **Then**
   it is drawn as it is today until the sky visibility volume is ready, without a stall or a visible jump
   brighter than today.

---

### User Story 3 - The scenery keeps its soft daylight shade under an overcast sky (Priority: P3)

Under an overcast sky, the ground under a bus shelter, under a tree's crown, in a narrow
passage or right along a wall is darker than the open street, as on a real overcast day.

**Why this priority**: It completes the "shadows disappear" half of the report, but it touches the
whole scene and is a larger change than the vehicles.

**Independent Test**: A bus shelter on an overcast day: the pavement under its roof is clearly
darker than the open pavement next to it.

**Acceptance Scenarios**:

1. **Given** an overcast sky, **When** the player looks at a bus shelter, **Then** the ground and
   the bench under its roof are darker than the open pavement, with a soft edge.
2. **Given** a clear sky, **When** the same shelter is in the sun, **Then** its sun shadow looks as
   it does today, and its shaded part is a little darker than today.

---

### Edge Cases

- A vehicle model with no glass meshes, or glass the model does not mark as see-through: its inside
  sees no sky and is lit only by its lamps and by what comes in through openings. That is what the
  model declares (principle III).
- An open door or window (animated mesh): the sky visibility volume is made for the vehicle at rest, doors
  closed; an open door does not let more sky in.
- A convertible, an open-top bus or a vehicle with a large opening: the opening lets the sky in.
- A vehicle bigger than the sky visibility volume's limit (a long train): it gets the sky visibility volume at a
  coarser grid, never none.
- A point of a vehicle part that moves outside the vehicle's resting shape (a mirror arm, a
  pantograph): it gets the sky visibility volume's border value, which is open sky.
- Passengers and the driver inside a vehicle are lit by that vehicle's sky visibility volume; a person
  walking from the bus onto the pavement passes smoothly from one to the other.
- A vehicle model that cannot be read or is broken: the sky visibility volume is not made, an error is
  logged, and the vehicle is drawn as it is today (principle IV).
- Night: with no sky light, the inside is lit by its lamps and the street lamps as today.
- The player's camera outside the bus: the bus's inside follows the same rule as from inside.
- The mirrors drawn with the plain shading: unchanged. Mirrors drawn by Enhanced (the
  `mirror_enhanced` option) use the same sky visibility volumes as the window's picture.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: In Enhanced, every point of a vehicle (body, inside, seats, floor, dashboard) MUST be
  lit by the sky and ground light it sees from where it stands, after the vehicle's own meshes have
  blocked it, instead of the cab rule.
- **FR-002**: What blocks the sky MUST be what blocks the sun: the meshes and material slots that
  cast a sun shadow block the sky; see-through glass lets the sky through as much as it lets the
  sun through.
- **FR-003**: The light inside MUST also hold the daylight the inside throws back: the sun patches
  coming through the glass and the sky light on the inside walls, reflected by the inside's own
  surfaces as their colour says.
- **FR-004**: The cab rule MUST be removed from Enhanced's lighting: the even grey cab light, the
  1.15 factor and the cut of the ambient occlusion to 35 % inside the vehicle. The weather rule
  that keeps rain and snow off the inside is not part of this feature and stays.
- **FR-005**: The sun light through the glass and the sun shadows MUST stay as they are today.
- **FR-006**: The interior lamps (`[interiorlight]`) MUST stay as they are today. Their light shows
  more because the daylight inside is lower.
- **FR-007**: All sections of an articulated vehicle and every vehicle type in the scene (player,
  AI traffic, parked vehicles, other players' vehicles) MUST follow the same rule (US1 for the
  player's vehicle, US2 for the others).
- **FR-008**: The sky visibility volume MUST be made once per vehicle type and set of resolved
  glass and inside textures (a repaint that changes a window's texture gets its own), and shared by
  all instances with that type and textures. It MUST be made without stalling the game; the player's vehicle MUST have it before its
  first frame is shown.
- **FR-009**: A vehicle without a sky visibility volume (not ready, or not made because the model is
  broken) MUST be drawn as today's vehicles outside the player's box are drawn:
  full sky, no cab rule. A broken model MUST NOT crash the game.
- **FR-010**: Under an overcast sky at noon, a mid-grey surface inside a closed bus away from the
  windows MUST come out, with side windows that let 80 % through, at no more than a quarter of the brightness of a mid-grey horizontal surface
  outside (see SC-001).
- **FR-011**: In the scenery (US3), large-scale occlusion of the sky by nearby objects MUST darken
  the ground and walls under and next to them, out to several metres, in Enhanced.
- **FR-012**: Vanilla+ and Vanilla MUST look exactly as today.
- **FR-013**: The feature MUST NOT have a setting of its own; it is part of Enhanced.
- **FR-014**: The sky visibility volume of a vehicle type MUST be kept in a disk cache between sessions and
  reused when the vehicle's files have not changed, so that a vehicle type met before costs no
  processing while the game runs. A missing, stale or corrupt cache entry is rebuilt, never trusted.
- **FR-015**: How much sky a pane lets in MUST follow the pane's own texture alpha (and its
  material's alpha) at the point where the light crosses it: a lighter windscreen lets more in than
  darker side windows on the same bus, and a dark tint lets in little, whatever the texture's
  average is.
- **FR-016**: The moving parts of a vehicle (doors, windows: meshes its scripts move) MUST let the
  sky in as far as they stand open: the volume is made with every part shut, holds for up to four
  parts per section (those that let the most sky in) what the inside gains with each part out of
  the way, and each vehicle adds that gain by how far each of its parts stands open in the frame
  (Zane, 2026-12-06: "inclua as peças móveis no cálculo"). Parts are found from the model's
  animations, one part per set of variables moving the meshes (with their `[animparent]` chain);
  how far one stands open is how far its meshes have moved from their place at rest against
  their width. Opening only adds to the share of open sky; the sky's direction and the light
  thrown back stay those of the shut vehicle.

### Key Entities

- **Vehicle sky visibility volume**: for a vehicle type and its resolved textures, at points on a grid round its resting shape, how
  much of the sky and ground each point sees through the vehicle's body and glass, and the main
  direction it sees it from.
- **Inside light share**: for a vehicle type, how much of the sun and of the daylight that falls on
  the vehicle ends up inside it after one or more reflections off its inside surfaces, as a function
  of the sun's direction relative to the vehicle.
- **Blocking set**: the meshes and material slots of a vehicle that block light, with the
  see-through share of each glass slot. The same set the sun shadows use.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Overcast, noon, saloon lights off: a mid-grey seat in the middle of a closed city bus
  whose side windows let 80 % through shows between 5 % and 25 % of the brightness of a mid-grey
  horizontal surface on the street; with other glass the share scales with the panes'
  transmission (measured in a test scene and checked in the game). This is the baked share; the
  game shows the darkening by the body, seats and roof at a strength of 0.15 of its stops and
  what the glass takes off whole (between 54 % and 68 % with 80 % glass; Zane, 2026-12-07: a light
  glazing must let in more than a dark one by as much as its panes say, FR-015), after the first
  look in the game made the bus seem to stand under a closed roof by day (Zane, 2026-12-06; 0.15 from photographs of real buses, Zane, 2026-12-07;
  `OMSI_VEHICLE_SKY_STRENGTH` sets another strength, 1 the full share).
- **SC-002**: Overcast, noon: switching the saloon lights on raises the average brightness of the
  saloon by at least half a stop (in the game, a bus whose lamps are at their usual strength).
- **SC-003**: Clear sky: a sun patch on a seat keeps its brightness within ±3 % of today's; the
  outer paint of the bus in the open keeps its brightness within ±3 % of today's.
- **SC-004**: Clear sky: the shaded saloon is darker than today, and never darker than the same
  saloon under the overcast sky at the same time of day.
- **SC-005**: The player's vehicle is ready to drive no more than 0.5 s later than today; no frame
  takes longer than today while an AI vehicle type's sky visibility volume is made.
- **SC-006**: The frame rate in the maintainer's reference scene (Desafio, NEOMAN V3 cab, 12:00)
  drops by no more than 2 % with US1 and US2 (principle VII).
- **SC-007**: The pictures of Vanilla+ and Vanilla are bit-identical to today's in the golden tests.
- **SC-008**: Under an overcast sky, the pavement under a bus shelter roof is at least half a stop
  darker than the open pavement next to it (US3).
- **SC-009**: The maintainer, comparing the overcast saloon with a photograph of a real bus inside
  on an overcast day, judges it plausible.
- **SC-010**: In a test bus whose side windows let 20 % through and whose windscreen lets 90 %
  through, a seat behind a side window gets at most half the sky light of the same seat with 80 %
  side windows, and the driver's area behind the windscreen is brighter than the saloon.
- **SC-011**: In the test bus with a door as a moving part, a floor plate by the door is
  at least a fifth lighter with the door open than shut, and the plate at the far end gains less
  than half as much; with the door fully open the share by it is that of the bus with no door
  leaf at all, within 0.01.

## Assumptions

- The sky visibility volume is made from the vehicle at rest (doors closed, every animation's
  variable at 0). Open doors and windows add their share on top of it (FR-016).
- The exposure stays as it is today (the outdoor light sets it; the metering corrects 40 % of the
  difference). If the darker inside makes the metering brighten the cab view too much, that is
  tuned in this feature's in-game checks, not with a cab rule.
- The interior lamps keep their current units. Whether they should move to the scene's units (the
  lighting study of 2026-11-12, item P1.1) is a separate decision.
- The inside's reflectance comes from the inside's own textures, not from a fixed number. A slot
  whose texture cannot be read is left out of that average (and logged); no value is invented for
  it (principle III).
- The `[isshadow]` blob under a vehicle stays as it is (OMSI content).
- US3 (scenery) is delivered after US1 and US2 (phase P4).
- The tint's colour is taken as its brightness only (a green or bronze tint dims the light but does
  not colour it).
