# Feature Specification: Unsprung mass, tyre spring and suspension types in Project Depot Physics

**Feature Branch**: one per delivery phase (see `plan.md`, to be written by `/speckit-plan`)

**Created**: 2026-12-03

**Status**: Clarified (sessions 2026-12-03 and 2026-12-04)

**Input**: User description (maintainer, 2026-12-03): "Project Depot model: a new `D-*` rule with
unsprung mass and a tyre spring, so that the physical inertia gives the right body motion. Needs a
spec; it changes the dynamics of every Depot bus." Background: the maintainer found buses too
firm in Project Depot Physics, mostly in slow manoeuvres and braking, after recalculating their
`.bus` values with physical inertia. A side-by-side simulation (same files in both engines) showed
that the engine was not the cause: the physical `[momentofintertia]` is 2.4 to 4.4 times lower than
the values mods (and OMSI 2's own stock buses) use, which doubles the body's pitch and roll
frequency. The maintainer then asked which option is closest to real vehicles, per the literature,
and chose to keep the physical inertia, lower the calculator's air-spring target from 1.45 Hz to
1.15 Hz, and specify this model change.

## Context

Both engines share `C-3` (`docs/physics/common-model.md`): the body hangs straight on a spring and
damper under each wheel (`achse_feder`, `achse_daempfer`, `Axle_Springfactor`, capped at
`achse_maxforce`), and the spring's lower end is the ground itself. There is no wheel or axle of its
own mass, no tyre spring and no bump stop between the road and the body. The wheel's place is the
body's place; a bump on the road moves the spring's lower end at once.

A real bus is a two-stage system. The axles, wheels, tyres, brakes and part of the springs and
dampers (the **unsprung mass**, roughly 10 to 20 % of an empty city bus's weight) ride on the tyres,
which are springs of their own; the body (the **sprung mass**) rides on the suspension above them.
This gives the two families of motion every ride study of buses and lorries reports: the body's
bounce, pitch and roll at about 1 to 1.5 Hz on air suspension, and the axles' hop at about 8 to 15
Hz. Three consequences of the one-stage model follow, none of which a real bus shows:

1. **Road inputs reach the body unfiltered.** A step, a pothole or a joint in the road moves the
   spring's lower end by its full height in one substep; there is no axle that takes the hit first
   and no tyre that absorbs part of it.
2. **The tyre load is the strut force.** The load each tyre presses on the road, which sets its grip
   (`C-5`, and `D-8` once spec 007 lands), carries no axle inertia and no tyre compliance, so the
   load swings of a real axle over rough road are missing.
3. **The wheels cannot move against the body.** A wheel in the air hangs at the body's droop, and
   a wheel pressed into a kerb moves the body directly.

A previous Depot model had a wheel of its own mass between a tyre and the strut
(`OMSI_TYRE_SUSPENSION`, removed 2026-10-10, `docs/removed/PHYSICS_AB_SWITCHES_REMOVED.md`). It was
dropped because, with mods' OMSI-tuned values and a tyre envelope that smoothed the road, buses
"floated over the road like a boat". This feature is not a revert: it runs only under Project Depot
Physics, its parameters come from physical defaults and the maintainer's calculator, and its
success criteria include that a bus does not float (SC-005).

This feature adds, for **Project Depot Physics only** (spec 002, `D-*` rules), one unsprung body
per axle between the tyres and the strut: it has a mass, moves up and down and rolls about the
vehicle's long axis, stands on a tyre spring and damper at each side, and carries the strut's
spring and damper at its top. OMSI Classic keeps `C-3` unchanged.

Basis: the ride literature on heavy vehicles (Gillespie, *Fundamentals of Vehicle Dynamics*, SAE
1992; Cebon, *Handbook of Vehicle-Road Interaction*, Swets & Zeitlinger 1999); Siddiqui, *Dynamic
analysis of a modern urban bus for assessment of ride quality and dynamic wheel load*, MASc thesis,
Concordia University 2000 (air-suspended city bus, body bounce 1.0 to 1.5 Hz, axle hop 8 to 15 Hz);
Kong, Omar, Chua and Abdullah, *Ride quality assessment of bus suspension system through modal
frequency response approach*, Advances in Mechanical Engineering 2014 (11.3 m bus, measured tyre
stiffness). `/speckit-plan` research confirms the default values against these sources.

## Clarifications

### Session 2026-12-04 (suspension types and air-spring levelling)

Found after the calculator's air-spring target was lowered to 1.15 Hz: the maintainer's Mi5, whose
scripts drive `Axle_Springfactor` to a fixed value, stood low at the front and rear. With today's
spring, linear from zero, the static sag is tied to the frequency (`g / (2πf)²`: 11.8 cm at
1.45 Hz, 18.8 cm at 1.15 Hz), so neither the file nor the script can have a soft spring and a body
at its height. A real air spring holds the weight with its pressure, set by the levelling valve,
and its stiffness about that height is low.

- Q: Which engine and who controls the levelling? → A: Project Depot Physics only; levelling and
  kneeling stay controlled by the vehicle's scripts through `Axle_Springfactor`; the engine never
  levels or kneels on its own (FR-018, FR-021).
- Q: Must the engine tell suspension types apart? → A: yes: air springs, mixed (air spring with
  leaf or coil springs) and steel springs (semi-elliptic leaf springs, or leaf with coil springs)
  (FR-019, FR-022, FR-023).
- Q: How does the engine know each axle's type? → A: an optional per-axle entry in the `.bus`
  file; an axle without it keeps today's law (FR-018).
- Q: What height does an air-sprung body stand at with the spring at its nominal pressure? → A: the
  sag of OMSI's reference, 11.8 cm (that of a spring of 1.45 Hz), close to how mods look in OMSI 2
  (FR-020).
- Q: Can a vehicle set its own design travel? → A: yes: a new optional per-vehicle entry in the
  `.bus` file sets it for every air-sprung or mixed axle of the vehicle; without the entry the
  game uses the 11.8 cm reference (FR-024).
- Q: On a mixed axle, how is the stiffness split between the steel spring and the air spring? → A:
  `achse_feder` is the side's total stiffness about the design travel; the steel part is its share
  of the nominal load over the design travel, and the air part is the rest (FR-023).
- Q: Can a script read the vehicle's design travel? → A: yes, through a new read-only per-axle
  variable (FR-025).
- Q: Must the calculator ask for and write the design travel? → A: yes, as an optional field, empty
  by default (the game then uses 11.8 cm) (FR-017).

### Session 2026-12-03

- Q: Where does each axle's unsprung mass come from? → A: a default derived from what the file
  already says about the axle (whether it is steered or driven, single or twin tyres, its rated
  force); no new `.bus` key, as spec 007 decided for the tyres (FR-004).
- Q: Is `[momentofintertia]` the whole vehicle's or the sprung body's alone? → A: the whole
  vehicle's, as `[mass]` is: the axles' share is taken out of it to give the sprung body's inertia
  (FR-006).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A bump hits the axle first, then the body (Priority: P1)

The player drives a city bus at 30 km/h over a raised road joint or a speed table. Under Project
Depot Physics the front axle climbs and rebounds quickly (a short, stiff hop the player sees in the
wheels and feels as a jolt), then the body rises and settles more slowly and more gently than
today, where the whole step reaches the body at once. A bus with harder suspension or heavier axles
jolts more.

**Why this priority**: it is the core of the model: a second, fast mode of motion between the road
and the body, as every ride study of buses shows.

**Independent Test**: on a synthetic two-axle city bus (mass, axle loads and springs of a 12 m
air-suspended bus, calculator values), run it at 30 km/h over a 5 cm step up and, on another run,
a 5 cm step down; record the vertical motion of each axle and of the body, and the body's vertical
acceleration at the driver's seat.

**Acceptance Scenarios**:

1. **Given** the test bus at 30 km/h on a flat road, **When** the front axle crosses a 5 cm step,
   **Then** the axle's vertical motion shows an oscillation between 8 and 15 Hz that decays to a
   tenth within 0.5 s, and the body's motion shows its own slower oscillation.
2. **Given** the same step, **When** the run is repeated with the engine set to OMSI Classic,
   **Then** the result is identical, bit for bit, to today's.
3. **Given** the same step under Project Depot Physics, **When** the body's peak vertical
   acceleration at the driver's seat is compared with today's model on the same bus, **Then** it is
   lower.

---

### User Story 2 - The body moves as a real bus does, with physical values (Priority: P1)

A mod author recalculates a bus with the maintainer's calculator (physical inertia, air springs at
1.15 Hz). Standing, braking and in slow bends, the body pitches and rolls at the frequencies of a
real air-suspended bus, and the wheels stay planted on the road while the body moves above them.

**Why this priority**: it is the reason the maintainer asked for the feature: physical inputs must
give physical motion.

**Independent Test**: on the test bus, give the body a small pitch and roll kick at rest and brake
from 30 km/h to a stop at 2.5 m/s²; measure the body's pitch and roll frequencies and damping, and
compare them with the closed form of the two-stage system (sprung mass on the suspension in series
with the tyres).

**Acceptance Scenarios**:

1. **Given** the test bus at rest, **When** the body is kicked in pitch or roll, **Then** its
   frequency matches the two-stage closed form within 10 %, and stays within 1.0 to 1.5 Hz in
   bounce for calculator values.
2. **Given** the bus braking at 2.5 m/s² to a stop, **When** it stops, **Then** the body pitches
   back and settles, and every tyre stays on the road (no tyre load drops to zero).
3. **Given** a bus with OMSI-tuned values (high inertia, stiff or soft springs), **When** it runs
   under Project Depot Physics, **Then** it shows its own values' motion, with no correction for
   them (constitution, Principle III).

---

### User Story 3 - The wheels move against the body (Priority: P2)

A wheel driven onto a kerb is pushed up into the wheel arch while the body rises less; a wheel over
a pothole drops away from the body; in a hard bend the axle stays level with the road while the body
leans over it. The scripts see each axle's real suspension travel, so a model's wheel animation
follows what the physics does.

**Why this priority**: it is what the player sees of the axles; the motion is already in User
Story 1, this story makes it visible and readable.

**Independent Test**: drive one front wheel of the test bus onto a 15 cm kerb at walking pace;
record the axle's roll, the body's roll and the travel each side reports to the scripts. Then stand
the bus on a level road and lean the body by a side load; record the axle's roll.

**Acceptance Scenarios**:

1. **Given** one front wheel climbing a 15 cm kerb, **When** it is on the kerb, **Then** the axle
   rolls with the kerb and the body rolls by less than the axle does.
2. **Given** a body leaning in a steady bend on a level road, **When** the bus keeps its speed and
   steering, **Then** the axle rolls by less than a tenth of the body's roll.
3. **Given** any of these cases, **When** the scripts read the suspension travel of an axle side,
   **Then** it is the distance between the body and that side of the axle, with today's sign and
   units.

---

### User Story 4 - An air-suspended bus stands at its height with soft springs (Priority: P1)

A mod author sets a city bus's axles as air-sprung and recalculates its springs at 1.15 Hz. Empty
and with the script's nominal pressure, the bus stands at its design travel, not sunk. Passengers
board and the body sinks softly; a script that levels raises the pressure and the body comes back
up; a script that kneels lowers it at the doors. A bus on leaf springs sinks with its load as a
real one does, and its springs feel stiff over small bumps and give over larger ones.

**Why this priority**: without it, the softer springs that physical values call for leave every
air-suspended bus standing low, the problem the maintainer found on his Mi5.

**Independent Test**: on the test bus with both axles set as air-sprung, stand it empty with
`Axle_Springfactor` at 1, then add 3 t of payload with the factor kept at 1, then raise the factor
until the height returns, then set it to 0.55; record each axle's travel. Repeat with the axles set
as leaf springs, and with no type entry.

**Acceptance Scenarios**:

1. **Given** air-sprung axles, no design travel entry and a factor of 1, **When** the bus stands
   empty, **Then** every
   strut's travel is 11.8 cm, whatever the spring rate.
2. **Given** the same bus, **When** 3 t of payload board with the factor kept at 1, **Then** the
   body sinks by the extra load over the spring rate, and the engine does not bring it back up.
3. **Given** the factor set to 0.55 by the script, **When** the bus kneels, **Then** each side drops
   by 0.45 of its nominal load over its spring rate; back at 1, it returns to 11.8 cm.
4. **Given** leaf-sprung axles, **When** small and large road inputs are compared, **Then** below
   the leaves' breakaway force the strut does not move, and above it a load-unload loop appears.
5. **Given** axles without a type entry, **When** any of the above runs, **Then** the strut follows
   today's law.

---

### Edge Cases

- A wheel in the air: its side of the axle hangs on the strut and the axle's own weight, the tyre
  passes no force, and the axle comes back to the road without a bounce larger than the drop.
- A strut at full travel: the strut reaches `achse_maxforce` as today; the axle does not pass
  through the body (a stop of its own takes the rest).
- A vehicle at rest: the body and the axles stand still on their tyres; on axles without a type
  entry and on steel springs the rest pose (body height and pitch) is the one today's `D-1` gives,
  so such a bus does not sink or rise when the feature lands; air-sprung and mixed axles stand at
  the design travel (FR-020, FR-024).
- An articulated bus: every section's axles get their own unsprung bodies; a single-axle rear
  section still stands on its joint and its axle.
- `Axle_Springfactor` set by a script: on an air spring it is the pressure over its nominal value;
  on a steel spring, or an axle without a type entry, it scales the spring as today; on a mixed
  axle it acts on the air part only.
- An air-sprung side in the air: it pushes nothing, as today; its nominal load is kept.
- A design travel entry that is not a number, is negative, or reaches the axle's stop against the
  body (0.24 m): the vehicle uses the 11.8 cm reference and the file is reported (Principle IV).
- A design travel entry on a vehicle with no air-sprung or mixed axle: it changes nothing.
- A mixed side whose steel part's rate would exceed `achse_feder`: the steel rate is limited to
  `achse_feder` (the air part's rate is then zero) and the file is reported (Principle IV).
- A type entry with an unknown value, or a mixed axle's steel share outside 0 to 1: the axle keeps
  today's law, or the share is clamped, and the file is reported (Principle IV).
- A very light or very heavy axle in a file, or an axle whose computed unsprung mass is out of the
  plausible range: the value is used as is or clamped to the plausible range and reported, never a
  crash (Principle IV).
- A high frame rate, a low frame rate, a pause and a frame-time spike: the stiff tyre stage stays
  stable at every frame rate the game allows.
- A wall or a kerb face struck by a tyre: the tyre-on-ground rules of `C-3` (climb, walls) act on
  the axle, not the body.
- Loading and unloading passengers: the people's mass is sprung mass (`D-2`); the axles' does not
  change.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Under Project Depot Physics, every axle of every rigid body MUST be an unsprung body
  of its own between the road and the vehicle body: it moves up and down and rolls about the
  vehicle's long axis, and it follows the body in every other direction.
- **FR-002**: Each side of each axle MUST stand on a tyre spring and damper against the ground under
  it. The tyre passes no pull: a tyre off the ground passes nothing.
- **FR-003**: The strut of `C-3` (`achse_feder`, `achse_daempfer`, `Axle_Springfactor`,
  `achse_maxforce`) MUST act between the body and its side of the axle, instead of between the
  body and the ground. Its spring rate, damping and force limit keep their meaning and values.
- **FR-004**: Each axle's unsprung mass MUST be a default derived from what the file already says
  about the axle: whether it is steered (the front axle of the leading section, or an axle of spec
  004) or driven (`achse_antrieb`), whether it has twin tyres (as spec 007 recognises them from
  `achse_maxwidth` and `achse_minwidth`), and its rated force (`achse_maxforce`). No new `.bus` key
  is added.
- **FR-005**: The vehicle's sprung mass MUST be `[mass]` less the sum of the axles' unsprung masses,
  so the vehicle's total mass stays `[mass]` and the weight on the road is unchanged.
- **FR-006**: `[momentofintertia]` MUST be read as the whole vehicle's inertia about its centre of
  gravity, as `[mass]` is the whole vehicle's mass: the sprung body's pitch and roll inertia is the
  file's less each axle's own inertia and its share about the centre (the parallel-axis term at its
  place), and the sprung body's centre of gravity is moved accordingly. The yaw inertia stays the
  file's, because the axles turn with the body. A file whose inertia is smaller than the
  axles' share keeps a floor and is reported, never a crash (Principle IV).
- **FR-007**: The tyre's vertical stiffness and damping MUST default to published values for bus
  tyres, scaled by the number of tyres on that side (single or twin, recognised as spec 007 does
  from `achse_maxwidth` and `achse_minwidth`). No new `.bus` key is added for them.
- **FR-008**: At rest on a level road, for axles without a type entry and for steel springs, the
  body's height and pitch MUST be those of today's `D-1` (air-sprung axles stand at the height of
  FR-020):
  the file's tyre radius is taken as the loaded radius at rest, so the tyre's static deflection does
  not lower the body.
- **FR-009**: The load each tyre passes to the tyre force rules (`C-4`, `C-5`, `C-7`, `D-3`, and
  `D-8` once spec 007 lands) MUST be the tyre spring's force, capped as today by `achse_maxforce`.
- **FR-010**: The suspension travel handed to the scripts (`Axle_Suspension`) MUST be the strut's
  travel between the body and that side of the axle, with today's sign and units.
- **FR-011**: The drawn wheels MUST follow their axle's motion (its height and roll), so the player
  sees the axle move against the body.
- **FR-012**: The tyre-on-ground rules of `C-3` (the envelope over the ground, the climb of a step,
  the walls) MUST act on the axle; the body feels them only through the strut.
- **FR-013**: The model MUST stay stable (no growing oscillation, no tunnelling through the ground)
  at every frame rate the game allows, through pauses and frame-time spikes, for every mass, spring
  and tyre value in the plausible range.
- **FR-014**: OMSI Classic MUST be unchanged: its physics traces stay identical, bit for bit.
- **FR-015**: The AI on its route MUST keep its own rules (`DA-*`); a loose AI vehicle run by the
  Depot engine as a rigid body MUST use the same model as the player's.
- **FR-016**: The rule MUST be documented as a new `D-*` entry in `docs/physics/depot-model.md`,
  with its inputs, outputs, basis and status, and `C-3` MUST note that Project Depot Physics
  replaces its lower end.
- **FR-017**: The maintainer's physics calculator MUST show, for each axle, the unsprung mass the
  game uses, and its estimates of body and axle frequencies MUST use the two-stage model. It MUST
  write each axle's suspension type entry (and the steel share of a mixed axle) from the type it
  already asks for. It MUST offer an optional design travel field, empty by default: when filled it
  writes the entry of FR-024 and uses that travel for the mixed axles' split (FR-023); when empty it
  writes no entry and computes with the 11.8 cm reference.
- **FR-018**: Each axle's suspension type MUST come from an optional per-axle entry in the `.bus`
  file: air, mixed (with the share of the static load its steel spring carries), leaf, coil, or leaf
  with coil. An axle without the entry MUST keep today's strut law (linear from zero, no friction).
  The entry MUST be written so that OMSI 2 reads the rest of the file as before, and Classic MUST
  ignore it. (Superseded 2026-12-09 by spec 010 FR-007 and FR-018: the entry becomes required under
  Project Depot Physics, and an axle without it runs as `air` and is reported.)
- **FR-019**: An air-sprung side MUST push with a preloaded law: the script's factor times the
  side's nominal load, plus the spring rate (`achse_feder`) times the travel past the design travel.
  The nominal load is the side's static load with the vehicle empty and at rest (`D-1`), worked out
  once when the vehicle appears. The damper and the force limit (`achse_maxforce`) stay as today.
- **FR-020**: The reference design travel of an air-sprung side MUST be 11.8 cm, so that with the
  factor at 1 an empty air-sprung bus stands as one with a 1.45 Hz spring stood under the old law,
  whatever its spring rate. It applies when the vehicle has no design travel entry (FR-024).
- **FR-021**: The engine MUST NOT level or kneel on its own. Height, levelling and kneeling stay with
  the vehicle's scripts through `Axle_Springfactor`; on an air-sprung side the factor stands for
  the spring's pressure over its nominal value (1 = nominal).
- **FR-022**: A leaf spring (alone or with a coil) MUST keep today's law, linear from zero, and add
  the dry friction between its leaves: the strut does not move until the force change passes a
  breakaway force, and loading and unloading follow a hysteresis loop. The friction force MUST
  default to a share of the side's static load taken from published measurements of leaf springs.
  A coil spring has no friction.
- **FR-023**: A mixed side MUST add a steel spring, linear from zero and carrying the entry's share
  of the nominal load, to an air spring that carries the rest under the law of FR-019; the script's
  factor acts on the air part only. Without a share in the entry, the steel spring MUST carry half. The
  side's spring rate (`achse_feder`) MUST be its total stiffness about the design travel: the steel
  part's rate is its share of the nominal load over the design travel, and the air part's rate is
  `achse_feder` minus that.
- **FR-024**: A vehicle's design travel MUST come from a new optional per-vehicle entry in the
  `.bus` file, which applies to every air-sprung or mixed axle in that file (each section of an
  articulated bus has its own file). Without the entry, the game MUST use the reference of FR-020. Steel-sprung axles
  and axles without a type entry MUST ignore it. The entry MUST be written so that OMSI 2 reads the
  rest of the file as before, and Classic MUST ignore it.
- **FR-025**: The game MUST hand each axle's design travel to the vehicle's scripts through a new
  read-only per-axle variable, with the sign and units of `Axle_Suspension`, so that a side standing
  at its design travel reads the same value in both. On a steel-sprung axle or an axle without a
  type entry it MUST read 0. Its exact name is settled in `/speckit-plan`; writes from a script MUST
  be ignored.

### Key Entities

- **Unsprung axle**: one per `[newachse]` of a rigid body under Project Depot Physics. Mass, height
  and roll against the body, their rates; the two tyres' sides and their contact with the ground.
- **Tyre spring**: per axle side. Vertical stiffness and damping from the tyre count of that side;
  its force is the tyre's load.
- **Strut**: today's `C-3` spring and damper, now between the body and the axle side.
- **Sprung body**: today's rigid body, with `[mass]` less the axles' masses and the inertia of FR-006.
- **Design travel**: per vehicle, from the optional `.bus` entry of FR-024 or the 11.8 cm reference;
  shared by every air-sprung or mixed axle of the vehicle.
- **Suspension type**: per axle, from the optional `.bus` entry: none (today's law), air, mixed (with
  its steel share), leaf, coil, leaf with coil. An air or mixed side keeps its nominal load and design
  travel; a leaf side keeps its friction state (stuck or sliding).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Under OMSI Classic every physics trace of the test suite is identical, bit for bit,
  to its state before the feature.
- **SC-002**: On the test bus with calculator values, the axles' hop frequency lies between 8 and
  15 Hz and the body's bounce between 1.0 and 1.5 Hz; the body's pitch and roll frequencies match
  the two-stage closed form within 10 %.
- **SC-003**: Over a 5 cm step at 30 km/h the axle's hop decays to a tenth within 0.5 s, and the
  body swings at the two-stage closed form's frequencies (SC-002). (Changed 2026-12-04 by the
  maintainer: the damper works between axle and body, as in a real bus, so a sharp step is felt
  harder than under today's damper, which damped the body against the world; the peak is no longer
  compared with today's.)
- **SC-004**: At rest on a level road, every bus of the test set whose axles have no type entry
  stands within 5 mm and 0.05° of today's rest pose under Project Depot Physics.
- **SC-005**: On a flat road at a constant 50 km/h, and after any of the scenarios above, the body's
  and the axles' vertical motion falls below 1 mm within 3 s: no bus floats or rocks on its own.
- **SC-006**: In a braking stop at 2.5 m/s² and in a steady bend at 0.3 g, no tyre's load drops to
  zero on the test bus, and the stop and the bend end at the same place as today within 2 %.
- **SC-007**: A 15 cm kerb is still climbed at walking pace as today, and a 15 cm kerb face hit
  head-on is still a wall.
- **SC-008**: Run for 10 minutes at every frame rate from 20 to 300 frames a second, with pauses and
  frame spikes of 0.5 s, no test vehicle shows an oscillation that grows or a wheel below the road.
- **SC-009**: The physics' share of a frame grows by no more than 10 % on the reference articulated
  bus (constitution, Principle VII), measured before and after.
- **SC-010**: In the game, the maintainer drives one recalculated bus (Mi5 UA E5 or MAN A23) over a
  speed table, a kerb and a braking stop, and judges that the body no longer feels too firm and that
  the wheels move as a real bus's do.
- **SC-011**: With air-sprung axles and a factor of 1, an empty test bus stands with every strut at
  11.8 cm ± 5 mm, for spring rates from 0.9 to 1.8 Hz.
- **SC-012**: With the factor at 0.55, each air-sprung side drops by 0.45 of its nominal load over
  its spring rate, within 5 %; back at 1 it returns to 11.8 cm ± 5 mm, and with no change of the
  factor the engine never moves the height back after a load change.
- **SC-013**: On leaf springs, a road input whose force change stays under the breakaway force moves
  the strut by less than 1 mm, and a larger one shows a load-unload loop whose width matches the
  friction default within 10 %.
- **SC-014**: A bus whose axles carry no type entry runs, under Project Depot Physics, exactly as it
  would with the unsprung model alone (the type entries change nothing when absent).
- **SC-015**: With a design travel entry of 8 cm and of 15 cm, an empty test bus with air-sprung
  axles and a factor of 1 stands with every strut at that travel ± 5 mm; without the entry it
  stands at 11.8 cm ± 5 mm.

## Assumptions

- **Scope**: Project Depot Physics only, for every rigid body it runs (the player's vehicle and its
  sections, loose AI vehicles). OMSI Classic, the AI on its route and trains are out of scope.
- **Axle type**: every axle is a solid (beam) axle that moves up and down and rolls. Independent
  front suspension, which some low-floor buses have, is modelled as a beam axle; a per-axle choice
  is a later feature if mod authors ask for it. The axle does not pitch, steer or move along the
  vehicle against the body.
- **Defaults (settled in research R-5, R-6)**: a single bus tyre's vertical stiffness of about
  1.7 MN/m (2.3 MN/m for a twin pair) and a small damping (Magweba 2019; Cebon 1999; Kong et al.
  2014 measured 1.6 MN/m per wheel position on an 11.3 m bus); unsprung masses of about 0.8 t for a steered axle, 1.5 t for a
  free twin-tyre axle and 1.8 t for a driven axle, as the maintainer's calculator already estimates.
- **Rest pose**: the file's tyre radius stays the radius the wheel stands on at rest; the tyre's
  static deflection is part of that radius. Axles without a type entry and steel-sprung axles stand
  as they do today (FR-008); air-sprung and mixed axles stand at the design travel of FR-020.
- **Bump stops**: none are added beyond what the strut's force limit already does today, except a
  hard limit that keeps the axle from passing through the body.
- **Body frequencies**: putting the tyres in series with the suspension lowers the body's bounce,
  pitch and roll frequencies by a few percent only (the tyre is 5 to 10 times stiffer than an air
  spring). The main gains are the axle's own motion, the filtering of road inputs and the tyre load
  swings. The firmness the maintainer reported is addressed mostly by the calculator's spring target
  (1.15 Hz, changed 2026-12-03); this feature makes the rest of the motion physical.
- **Spec 007 (Dugoff tyres)**: independent of this feature. Whichever lands first, the tyre force
  rules take the tyre spring's force as the load once both are in (FR-009).
- **Defaults for the types, to confirm in `/speckit-plan` research**: the leaves' friction as a share
  of the static load (Fancher, Ervin, MacAdam and Winkler, *Measurement and representation of the
  mechanical properties of truck leaf springs*, SAE 800905, 1980; Cebon 1999); the steel share of a
  mixed axle, half by default.
- **Design travel**: 11.8 cm is OMSI's reference look, not a measurement of any bus, and is only the
  default; a vehicle sets its own through FR-024. The entry's value is a length in metres, like the
  file's other axle lengths; its exact keyword is settled in `/speckit-plan`. A per-axle design
  travel is a later feature if mod authors ask for it.
- **Lesson from the removed model**: the earlier wheel-mass model floated because of a smoothing
  tyre envelope combined with OMSI-tuned values. This feature keeps today's envelope, adds no
  smoothing of its own, and is judged by SC-005.
- **Out of scope**: a tyre's lateral and longitudinal compliance (spec 007 has the relaxation
  length), axle steer from suspension motion (roll steer), anti-dive and anti-squat geometry,
  the progressive (non-linear) stiffness of an air spring with its travel, levelling or kneeling done
  by the engine (scripts keep them), a seat or cabin suspension, and `.bus` keys beyond the type
  entry of FR-018 and the design travel entry of FR-024.
