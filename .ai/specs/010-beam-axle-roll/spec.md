# Feature Specification: Beam axle roll in Project Depot Physics

**Feature Branch**: one per delivery phase (see `plan.md`, to be written by `/speckit-plan`)

**Created**: 2026-12-09

**Status**: Implemented (phases 1 to 5, 2026-12-12); SC-003 open, SC-009 waits for the in-game checks

**Input**: User description (maintainer, 2026-12-09): "Review the suspension of Project Depot
Physics: buses on leaf springs, set up with the physics calculator, sway sideways far too hard and
the damper's rebound is too fast. To get closer to real vehicles I had to set `achse_feder` close to
the `[momentofintertia]` values, which left the body far too low. Does the spring calculation
account for the dampers?" After the investigation below the maintainer chose to specify a beam axle
model for Project Depot Physics, covering air, mixed and steel springs.

## Context

Under Project Depot Physics (spec 002, `D-*` rules) each side of each axle is an unsprung mass on a
tyre spring, with the strut between it and the body (`D-10`, spec 008). The strut's spring, damper
and force limit are those of `C-3`: they act at half of `achse_maxwidth` from the vehicle's centre,
and the tyres' side forces act on the body at the ground. The maintainer's calculator now gives
physical values for `[momentofintertia]`, 3 to 5 times lower than the values mods tuned for OMSI 2.

A simulation of a synthetic 12 m two-axle bus at 36 km/h, with calculator values (leaf springs
1.8 Hz, a third of critical damping; air springs 1.15 Hz; mixed 1.6 Hz) and a physical roll inertia,
found:

1. **Roll is fast on steel springs.** After a bend at 2.8 m/s², with the steering let go, a leaf
   bus rolls back across in about 0.25 s (near 2 Hz) and snaps upright; with OMSI-tuned inertia it
   swings back at about 0.8 Hz, twice, as a real bus does. Softer springs slow the roll but, on a
   steel spring that is linear from zero, sink the body: at 1.2 Hz the body sits 17 cm down.
2. **Roll is large on air springs.** The same bend rolls an air bus 11.3° per g of lateral
   acceleration, and on the way back it swings 35 % past upright and back again. Mixed springs give
   5.9°/g and swing about 38 % past.
3. **Why.** A real bus's beam axle carries its springs inboard of its tyres (leaf springs about 1 to
   1.2 m apart, air bellows closer to the wheels), passes the tyres' side forces to the body at the
   axle's roll centre (around the spring seats, 0.6 to 0.9 m up) rather than at the ground, usually
   has an anti-roll bar, and its dampers are stronger in rebound than in bump. Project Depot Physics
   has none of these: springs at half `achse_maxwidth` (about 1.2 m out), roll centre on the ground,
   no anti-roll bar, the damper the same both ways and unable to pull the body down.
   A temporary engine change moving only the springs inboard (0.55 m) rolled the leaf bus 12°/g;
   moving the springs inboard and the roll centre up to about 0.7 m gave 3.9°/g with no change of
   ride height. Each of the gaps has to be closed together with the others.

Pitch is not part of this feature: the springs already stand at the axles, where a real bus has
them. The leaf friction that stiffened the pitch is corrected separately (pull request #988).

The calculator already writes `achse_daempfer` from a damping ratio (`c = 2·ζ·√(k·m)`), and the
engine applies it between axle and body: the dampers are accounted for. What is missing is how they
work in roll and in rebound.

Basis: Gillespie, *Fundamentals of Vehicle Dynamics*, SAE 1992 (roll centres of solid axles, roll
stiffness of springs and anti-roll bars, roll gradient); Dixon, *The Shock Absorber Handbook*,
Wiley 2007 (rebound to bump damping ratio); Cebon, *Handbook of Vehicle-Road Interaction*, 1999.
`/speckit-plan` research confirms the default values against these and bus data.

## Clarifications

### Session 2026-12-09

- Q: May the damper pull the body down in a fast extension? → A: only on axles with a rebound
  share (FR-006). Since every axle now has a type (FR-007), every axle has one, from its entry or
  its type's default.
- Q: On an axle with `achse_suspension` but none of the new entries, which values apply? → A: the
  defaults of its suspension type (FR-007).
- Q: What of an axle without `achse_suspension`? → A (maintainer, revised the same day):
  `achse_suspension` becomes required under Project Depot Physics, so there is no extra path for
  today's values; each type uses its defaults for the new entries it lacks (FR-007).
- Q: How does an axle without `achse_suspension` run under Project Depot Physics? → A: as `air`,
  reported once in the log (FR-018).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A leaf-sprung bus sways as a real one does (Priority: P1)

A mod author recalculates a leaf-sprung bus with the calculator and fills in its axles' spring
places and roll centres (or takes the calculator's defaults for leaf springs). In a bend and coming
out of it, the body leans a few degrees, swings back slowly, about once a second, and settles after
two swings; its ride height is the calculator's.

**Why this priority**: it is the maintainer's report: the swaying of steel-sprung buses.

**Independent Test**: on the synthetic two-axle bus with calculator leaf values and physical
inertia, drive a steady bend at 2.8 m/s², let the steering go, and record the roll angle and the
ride height.

**Acceptance Scenarios**:

1. **Given** the test bus with the new entries, **When** it holds the bend, **Then** its roll per g
   lies in the range research sets for city buses, and its ride height is within 5 mm of the same
   bus without the entries.
2. **Given** the same bus, **When** the steering is let go, **Then** the body swings back at a
   frequency in the range research sets for a bus's roll (expected about 0.5 to 1.2 Hz), with at
   least two visible swings and no snap.

---

### User Story 2 - An air-sprung bus does not lean like a boat (Priority: P1)

The same for an air-sprung or mixed bus: with its anti-roll bars and roll centres it leans a few
degrees in a bend, not eleven per g, and swings back without overshooting far past upright.

**Why this priority**: the gaps hit every suspension type; air buses are most of the maintainer's
fleet.

**Independent Test**: as User Story 1, with air (1.15 Hz) and mixed (1.6 Hz) calculator values.

**Acceptance Scenarios**:

1. **Given** the air test bus with the new entries, **When** it holds the bend, **Then** its roll
   per g lies in the research range, at the design travel of spec 008.
2. **Given** the same bus, **When** the steering is let go, **Then** it swings past upright by less
   than the research's bound and settles within 3 s.

---

### User Story 3 - The damper holds the rebound (Priority: P2)

Over a bump or after braking to a stop, the body comes back up more slowly than it went down, as a
real bus's does, because the dampers are stronger in rebound. A mod author sets how much of the
damping is rebound per axle.

**Why this priority**: the maintainer's second report ("the rebound is too fast"); smaller than the
roll gaps.

**Independent Test**: on the test bus, push the body down (a braking stop at 2.5 m/s², a 5 cm
step) with a symmetric damper and with a rebound share of 0.7, and compare the rise against the
fall.

**Acceptance Scenarios**:

1. **Given** a rebound share above one half, **When** the body rebounds, **Then** the strut's
   extension is slower than its compression, in the ratio the share sets, within 10 %.
2. **Given** no rebound entry, **When** the same runs are made, **Then** the type's default
   rebound share applies (FR-007).

---

### User Story 4 - The calculator writes the new values (Priority: P2)

The calculator offers, per axle, the spring place, the roll centre height, the anti-roll bar and the
rebound share, with defaults by suspension type, shows the body's roll frequency and roll per g,
and writes them to the `.bus` file with the other values.

**Why this priority**: mod authors set the values through the calculator; without it the entries
stay unused.

**Independent Test**: open a leaf, an air and a mixed bus in the calculator, check the shown roll
values against the engine's (User Stories 1 and 2) and save.

**Acceptance Scenarios**:

1. **Given** a bus opened in the calculator, **When** the new values are shown, **Then** the roll
   frequency and roll per g it shows agree with the engine's within 10 %.
2. **Given** a saved file, **When** it is opened in OMSI 2, **Then** OMSI 2 loads it and the bus
   drives as before (OMSI 2 ignores unknown entries, as spec 008 checked for its own).

---

### Edge Cases

- An axle with only some of the new entries: each entry acts on its own; the missing ones take
  the type's default (FR-007).
- An axle without `achse_suspension`: FR-018.
- A spring place wider than the tyres, or less than a few centimetres from the centre: kept within
  a range and reported once in the log, never a crash (constitution, Principle IV).
- A roll centre above the body's centre of gravity: kept below it and reported (a roll centre that
  high would lean the bus into the bend).
- A wheel that lifts in a hard bend: the beam axle pivots on the other tyre; the lift threshold
  follows the axle's geometry (tyre track, roll centre), not the spring place.
- An articulated bus: each section's axles use their own entries; the joint's roll links are
  unchanged.
- Kneeling and levelling (spec 008): the anti-roll bar and the spring place act about the height the
  script sets; the engine still never kneels or levels on its own.
- A trolleybus, a minibus, a coach: the same entries; the defaults by type apply.
- OMSI Classic and the AI on its route: unchanged.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Under Project Depot Physics each axle MUST roll as one beam about the vehicle's long
  axis, its two tyres at the tyre track, instead of two independent sides; its heave stays as in
  `D-10`.
- **FR-002**: An optional per-axle `.bus` entry MUST set the lateral distance between the axle's
  two springs (with their dampers). The strut's travel, force and damping act at that distance.
  Without the entry the type's default applies (FR-007).
- **FR-003**: An optional per-axle `.bus` entry MUST set the height of the axle's roll centre over
  the road, the point at which the tyres' side forces pass from the axle to the body. Without the
  entry the type's default applies (FR-007).
- **FR-004**: An optional per-axle `.bus` entry MUST set the roll stiffness of the axle's anti-roll
  bar, a moment per angle of roll between body and axle. Without the entry the type's default
  applies (FR-007).
- **FR-005**: An optional per-axle `.bus` entry MUST set the share of the damping that acts in
  rebound (extension); `achse_daempfer` stays the mean of bump and rebound, so the average damping
  the calculator sets is unchanged. Without the entry the type's default applies (FR-007).
- **FR-006**: The damper MUST be able to pull the body down in a fast extension on every axle with
  a rebound share, from its entry (FR-005) or its type's default (FR-007): the strut's spring part
  keeps today's limits, its damping part may take the strut's force below zero.
- **FR-007**: Under Project Depot Physics `achse_suspension` (spec 008) MUST be required on every
  axle: the law of `D-10` and the new entries' defaults come from the type alone, and the "no
  entry" law of spec 008 (the linear law kept for files without the type) is removed. For each new
  entry an axle lacks, its type's default MUST apply; an entry present on the axle always wins.
- **FR-008**: At rest on a level road the body's height, pitch and roll MUST be unchanged by the new
  entries (they act on motion, not on the static load share of `D-1`).
- **FR-009**: The tyre loads passed to the tyre rules (`C-4`, `C-5`, `C-7`, `D-3`, `D-8`) MUST come
  from the beam axle's balance at the tyre track, so the lateral load transfer and the wheel-lift
  threshold follow the axle's geometry.
- **FR-010**: The script variables of `D-10` (`Axle_Suspension` per side, `Axle_Springfactor`,
  `Axle_DesignTravel`) MUST keep their meaning: the per-side travel is the travel at that side's
  spring.
- **FR-011**: Every new entry MUST be read only under Project Depot Physics and be ignored by OMSI
  Classic; OMSI 2 MUST still load a file that has them (checked in the game, as spec 008's T005).
- **FR-012**: Out-of-range values MUST be kept within a stated range and reported once per vehicle
  in the log, never a crash.
- **FR-013**: The model MUST stay stable at every frame rate the game allows, through pauses and
  frame-time spikes.
- **FR-014**: OMSI Classic MUST be unchanged, bit for bit. Under Project Depot Physics every
  vehicle changes, since every axle has a type and its defaults.
- **FR-015**: The AI on its route keeps its own rules (`DA-*`); loose AI vehicles run by the rigid
  body follow the player's rules.
- **FR-016**: The calculator MUST offer the new values per axle with defaults by suspension type,
  show the roll frequency and roll per g, and read and write the entries.
- **FR-017**: `docs/physics/depot-model.md` MUST describe the rule (inputs, equations, defaults
  and their basis) as for `D-10`.

- **FR-018**: An axle without `achse_suspension` under Project Depot Physics MUST NOT crash the
  game (constitution, Principle IV): it runs as `air`, with the air type's defaults and the design
  travel of spec 008, and the game reports it once per vehicle in the log, naming the file and the
  axle.
- **FR-019**: The calculator MUST always write `achse_suspension` for every axle it saves.

### Key Entities

- **Beam axle**: an axle's unsprung mass, heave and roll; its tyre track, spring distance, roll
  centre height, anti-roll bar and rebound share.
- **Spring place**: the lateral distance between an axle's two springs and dampers.
- **Roll centre**: the height over the road at which side forces pass from the axle to the body.
- **Anti-roll bar**: a roll stiffness between body and axle.
- **Rebound share**: the share of the damping that acts in extension.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Under OMSI Classic every physics trace is identical, bit for bit, to its state before
  the feature. Under Project Depot Physics the traces move, and each moved trace is listed with
  its type and the reason.
- **SC-002**: The leaf, air and mixed test buses with default entries hold a 2.8 m/s² bend at a
  roll per g inside the research range for city buses.
- **SC-003**: Let go after that bend, each test bus swings back at a frequency inside the research
  range for a bus's roll, with at least two swings, overshooting upright by less than the
  research's bound.
- **SC-004**: The ride height and the rest pose of every test bus are unchanged by the entries,
  within 5 mm and 0.05°.
- **SC-005**: With a rebound share of 0.7, the body's rise after a 2.5 m/s² stop is slower than its
  fall in the ratio the share sets, within 10 %.
- **SC-006**: The lateral acceleration at which the inner wheel lifts matches the beam axle's
  closed form within 5 %.
- **SC-007**: The calculator's roll frequency and roll per g agree with the engine's within 10 %.
- **SC-008**: The physics' share of a frame grows by no more than 2 % on the reference articulated
  bus (constitution, Principle VII).
- **SC-009**: In the game, the maintainer drives one recalculated leaf bus and one air bus through
  bends and stops and judges that the body sways as a real bus does, at the calculator's ride
  height.

## Assumptions

- **Scope**: Project Depot Physics only, every rigid body it runs. OMSI Classic, the AI on its
  route and rail vehicles are out of scope.
- **Axle type**: every axle is a beam axle. Independent front suspension (roll centre near the
  ground, springs at the wheels) is what the defaults already give without entries; a per-axle
  choice is a later feature if mod authors ask for it.
- **Entries**: optional and per axle, read as lengths in metres, roll stiffness in kN·m per degree
  or per radian, and a share from 0 to 1; exact keywords and units are settled in `/speckit-plan`,
  as spec 008 settled its own.
- **Defaults by type (to confirm in research)**: leaf springs about 1.0 to 1.2 m apart, roll centre
  about 0.6 to 0.9 m up; air bellows closer to the tyres; anti-roll bar roll stiffness from bus
  data; rebound share about 0.65 to 0.75 (rebound 2 to 3 times bump, Dixon 2007).
- **Roll targets (to confirm in research)**: city bus roll per g and roll frequency from published
  bus tests; the 0.8 Hz of OMSI-tuned buses is a hint, not a target.
- **Pitch**: unchanged; the leaf friction is corrected separately (pull request #988).
- **Spec 008**: the unsprung masses, tyre springs, strut laws, design travel and script variables
  stay as they are, except that the type entry becomes required (FR-007; spec 008's FR-018, "an
  axle without it keeps today's law", is superseded); this feature changes how the two sides of
  an axle are tied together and where the forces reach the body.
- **Out of scope**: roll steer, anti-dive and anti-squat geometry, a progressive (non-linear)
  damper curve, the leaf spring's own lateral and torsional stiffness beyond the anti-roll bar, and
  levelling or kneeling by the engine.
