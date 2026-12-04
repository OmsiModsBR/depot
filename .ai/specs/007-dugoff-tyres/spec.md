# Feature Specification: Dugoff tyre model in Project Depot Physics

**Feature Branch**: one per delivery phase (see `plan.md`, to be written by `/speckit-plan`)

**Created**: 2026-12-02

**Status**: Implemented on the integration branch `feat/dugoff-tyres` (phases 1 to 4, 2026-12-04); tried in the game by the maintainer (quickstart Q1 to Q5, frame rate against `main`). It merges into `main` together with spec 008.

**Input**: User description (maintainer, 2026-12-02): "Implement the Dugoff tyre model in the Depot
physics." Background from the maintainer's in-game test: a highway coach driven with Project Depot
Physics could not be brought to the near-rollover of a real coach in a double lane change with its
stability control switched off (a public manufacturer test video); and several bus mods implement
ABS in their scripts, which today changes nothing in a curve.

## Context

Today both engines share `C-7` (`docs/physics/common-model.md`): while the tyres **hold**, the body
turns at exactly `ω_z = v · κ`, its velocity follows the wheels and the tyres take whatever keeps
them rolling where they point; they **let go** all together when the bend asks more than the road
gives (Project Depot Physics adds the axle-by-axle check of `D-3`), when a wheel slips, when a wheel
is in the air or when the body is knocked sideways; then every tyre slides with at most `μ · N`.
Along the tyre, a rolling wheel passes the drive and the brake and a slipping one passes `μ · N`
(`C-4`, `C-5`).

Three consequences follow, none of which a real bus shows:

1. **No progressive oversteer or understeer.** While holding, the yaw rate is imposed, so the rear
   of the bus cannot swing out little by little in a quick swerve; it either follows the steering
   exactly or the whole bus slides.
2. **A locked wheel keeps all its side grip.** A slipping wheel passes `μ · N` along the road and, at
   the same time, can still take `μ · N` across it. Locking the wheels in a bend therefore does not
   cost the bus its steering, and an ABS written in a vehicle's scripts (which compares wheel speed
   with road speed and releases the brake) makes no difference to the path.
3. **One wheel in the air makes every tyre slide.** A bus lifting an inner wheel in a hard bend
   loses its whole holding state at once instead of losing only that tyre's force.

This feature replaces, for **Project Depot Physics only** (spec 002, `D-*` rules), the hold/let-go
rule above a low speed by a per-tyre force model: the force each tyre passes on, along and across
the road, follows from its slip (the longitudinal slip of its wheel and its slip angle), its load and
the road's grip, by the model of Dugoff, Fancher and Segel (1970), with combined slip and a
first-order lag over the tyre's relaxation length. OMSI Classic keeps `C-4`, `C-5` and `C-7`
unchanged.

Basis: the comparison of tyre models (brush/Fiala, Dugoff, TMeasy, Magic Formula) and the published
data behind the defaults are summarised in Assumptions; the validation targets come from NHTSA's
track tests of motorcoaches with and without electronic stability control (DOT HS 811 633, 2013).

## Clarifications

### Session 2026-12-02

- Q: In ordinary bends, should the bus gain realistic understeer or keep today's turning radius? →
  A: realistic understeer: in ordinary bends the tyres' slip angles open the radius as on a real bus;
  today's radius is kept only at walking pace and standing (FR-017, SC-004).
- Q: Do per-axle tyre parameters in the `.bus` file belong in this feature? → A: no: every tyre
  uses defaults derived from its load (FR-010); an optional per-axle key is a later feature, if mod
  authors ask for it.
- Q: With Project Depot Physics on, does a loose AI vehicle (a rigid body after a crash) use the new
  tyre model? → A: yes: every rigid body run by the Depot engine, player or loose AI, uses the same
  tyre model; AI on its route keeps its own rules (FR-018).
- Q: At what speed does the tyre model take over from today's rule? → A: a blend: today's rule
  alone below 1 m/s, the tyre model alone above 3 m/s, both mixed in between by speed (FR-008).
- Q: Does exposing the yaw rate and the tyres' slip to scripts (so mods can build an ESP) belong in
  this feature? → A: no: this feature changes only the tyres; script variables for an ESP are a
  separate spec (Assumptions, Out of scope).

### Session 2026-12-03 (after `/speckit-analyze`)

- Q: With the same stiffness per unit of load on every tyre, the Dugoff force is proportional to the
  load and the bus steers exactly neutral; where does the understeer of Q1 come from? → A: from
  two physical sources, with no new `.bus` key: the cornering stiffness grows less than the load
  (fitted to the measured large tyre), and twin tyres, recognised from the width of the axle's
  contact band (`achse_maxwidth` − `achse_minwidth`), share the side's load between two tyres; plus
  the compliance of the steering, which lowers the stiffness of every axle turned by the steering
  wheel (FR-010, research R-4).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A quick swerve at the limit: the bus runs wide, leans and lifts a wheel (Priority: P1)

The player drives a two-axle coach in Project Depot Physics at about 60 km/h and makes a quick
double lane change with a steering wheel. The yaw follows the steering with the lag of the tyres'
slip angles; past the grip the front tyres reach their limit first and the bus runs wide of the
steering (it turns less than the steering asks), the body leans hard, and with a high centre of
gravity (a high-floor coach) an inner wheel lifts before any tyre slides on a dry road. A gentle bend
at the same speed still follows the steering as it does today.

Decided on 2026-12-03 after the phase 2 runs: with the steering alone (`κ = 0`) the rear of the
coach does not swing out, at any grip or centre of gravity tried (a rear-engined high-floor coach
with its centre of gravity 1.64 to 2.05 m high and a quarter to a third of its weight on the front
axle): the front tyres saturate first. The rear swings out when its tyres also spend grip along the
road (braking, a retarder on the driven axle, drive on a wet road), which phase 3 adds (`κ`) and
User Story 2 checks.

**Why this priority**: it is the behaviour the maintainer could not reproduce, and the core of the
model: the side force of each tyre follows its slip angle instead of an imposed yaw rate.

**Independent Test**: on a synthetic two-axle coach (mass, centre-of-gravity height and springs of
a typical 13 m highway coach), run a scripted double lane change at 60 km/h whose steering amplitude asks, by the steering
geometry alone, for 0.8 g (`v² · κ`, beyond the road's grip), reached in 0.5 s; measure the yaw
rate against `v · κ`. Run the same manoeuvre at an amplitude that asks for 0.1 g.

**Acceptance Scenarios**:

1. **Given** the test coach at 60 km/h on a dry road, **When** the steering swings to one side and
   back within 2 s with a large amplitude, **Then** the yaw lags the steering and its peak per unit
   of steering on the return stays under 90 % of the gentle run's (the bus runs wide).
2. **Given** the same coach, **When** the swerve asks for only 0.1 g, **Then** the path
   stays within the limits of a steady bend (no tyre reaches its peak force).
3. **Given** a steady bend under 0.3 g, **When** the bus keeps its steering and speed, **Then** its
   turning radius opens with speed by the understeer the tyres' slip angles give (larger than
   today's), with no oscillation of the yaw rate.

---

### User Story 2 - Locked wheels lose the steering, and a script ABS gives it back (Priority: P1)

The player brakes hard in a bend at 50 km/h. On a bus whose scripts have no ABS, the front wheels
lock and the bus goes on almost straight, sliding wide of the bend. On a bus whose scripts implement
ABS, the brake releases each time a wheel slows too far below the road speed, the wheels keep
turning, and the bus keeps following the bend while it slows down.

**Why this priority**: several bus mods implement ABS in their scripts; this feature is what makes
it matter, and combined slip is the reason the Dugoff model was chosen.

**Independent Test**: on the test coach in a steady bend at 50 km/h, apply full brake pressure to
every wheel with no ABS logic, then with a test ABS that releases a wheel's brake when its speed
falls more than 20 % below the road speed; compare the curvature of the path during the stop.

**Acceptance Scenarios**:

1. **Given** a steady bend at 50 km/h, **When** all wheels lock, **Then** the path's curvature drops
   below 30 % of the commanded curvature within 0.5 s.
2. **Given** the same bend, **When** the brakes are modulated by the test ABS, **Then** the path
   keeps at least 70 % of the commanded curvature until the bus stops or leaves the bend.
3. **Given** a straight road, **When** the bus brakes fully with and without ABS, **Then** both stop,
   and the stopping distance differs by no more than the difference between peak and sliding grip
   allows.

---

### User Story 3 - A lifted wheel loses only its own grip (Priority: P2)

In a hard bend a tall coach lifts an inner wheel. Only that tyre stops passing force; the other
tyres go on gripping by their own slip and load, so the bus keeps its path while it leans, and it
either settles back on its wheels or goes on rolling over, depending on how hard the bend is.

**Why this priority**: it removes the jump from "holding" to "everything slides" that the per-tyre
model makes unnecessary, and it is what makes a near-rollover possible.

**Independent Test**: on the test coach, a ramp steer at increasing speed: record the speed at which
the first wheel leaves the ground and whether the other tyres keep their forces in that step.

**Acceptance Scenarios**:

1. **Given** a ramp steer (the front wheels turn in 2 s to 13.5°, then hold, with the
   throttle off from a constant entry speed; road-wheel values, since the test coach has no steering
   ratio), **When** an inner wheel lifts, **Then** in that step the forces of the other tyres
   change only by their change of load and slip, not by a switch of state.
2. **Given** the test coach with its stability as configured, **When** the ramp steer is repeated at
   rising entry speeds in steps of 2 km/h, **Then** the first wheel lift happens between 50 and
   70 km/h (NHTSA measured 56 to 63 km/h for three motorcoaches without stability control).

---

### User Story 4 - The bus stands and creeps as today (Priority: P2)

At walking pace and at a standstill the bus behaves as it does today: it parks on a slope without
creeping, stands at a stop without rocking, and turns at full lock at 5 km/h on the same circle.

**Why this priority**: slip angles are undefined at zero speed; a model that ignored this would make
parked buses tremble and creep.

**Independent Test**: the existing standing, parking and full-lock scenarios of the physics traces.

**Acceptance Scenarios**:

1. **Given** a bus parked on an 8 % slope with the parking brake, **When** 60 s pass, **Then** it
   moves less than 1 cm.
2. **Given** full lock at 5 km/h, **When** the bus completes a circle, **Then** the radius is within
   2 % of today's.

---

### Edge Cases

- A wheel with zero load (in the air): passes no force, and its spin follows only drive, brake and
  its inertia.
- A section behind a joint: its tyres use the same model; the joint carries what the section's
  tyres do not.
- Steerable axles (`D-5` to `D-7`): a tyre that does not point at the centre of the turn has a slip
  angle, so its scrub follows from the model; `D-7`'s separate scrub rule is no longer needed above
  the handover band.
- Surfaces of low grip (ice, snow, wet): the peak and sliding forces follow the surface table of
  `C-5` per wheel, so a bus on ice understeers or spins at much lower speeds (tested on the ice
  value of the table).
- Driving backwards: slip angles and slips keep their meaning with the speed's sign (tested at
  15 km/h in reverse).
- Very large or very small steps of time (a frame drop): the force lag stays stable at any step the
  physics already accepts.
- The speed crossing the handover band while turning: the force passes from the low-speed rule to
  the tyre model without a jump the player feels.
- AI vehicles on their route: unaffected (they follow `DA-*` and the Classic AI rules). A loose AI
  vehicle run as a rigid body by the Depot engine uses the tyre model (FR-018).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Only Project Depot Physics uses the tyre model; under OMSI Classic every force and
  every physics trace MUST stay identical to today's.
- **FR-002**: Above the handover band, the force each tyre passes on along and across the road MUST
  follow from its longitudinal slip, its slip angle, its load and the road's grip, by the Dugoff
  model with combined slip: one force budget per tyre shared between the two directions.
- **FR-003**: The tyre's peak force MUST equal the road's grip times its load, with the grip taken
  per wheel from the surface table of `C-5`, so that the limits the player knows from each surface
  are kept.
- **FR-004**: Beyond the peak, the force MUST fall towards a sliding force lower than the peak as
  the tyre's sliding speed grows, so that a tyre that lets go does not keep its peak grip.
- **FR-005**: Each tyre's slip angle MUST follow its kinematic value with a first-order lag over a
  relaxation length (the distance the tyre rolls), so that the force across builds up as the tyre
  rolls; above the handover band this replaces the lag of `D-3`.
- **FR-006**: While the tyre model is active, the body's yaw rate and sideways speed MUST come only
  from the forces (no imposed `v · κ`), so that the bus can turn more or less than the steering
  asks.
- **FR-007**: A wheel in the air MUST stop passing force without changing how the other tyres pass
  theirs.
- **FR-008**: Below 1 m/s the vehicle MUST keep today's behaviour (holding, standing tyres,
  parking); above 3 m/s only the tyre model acts; between 1 and 3 m/s the two MUST be blended by
  speed so that crossing the band causes no jolt (the handover band).
- **FR-009**: The wheel's spin MUST respond to drive, brake and the tyre's longitudinal force, so
  that a braked wheel can slow below the road speed and lock, and the scripts read that spin as
  today (`Wheel_RotationSpeed_*`).
- **FR-010**: The cornering stiffness and longitudinal stiffness of each tyre MUST come from its load
  by default factors, with no new `.bus` parameter needed; a bus without any new parameter MUST drive
  with the model. The cornering stiffness MUST grow less than the load, an axle side MUST count as
  twin tyres when its contact band is wider than a single tyre, and an axle turned by the steering
  wheel MUST have its cornering stiffness lowered by the steering's compliance.
- **FR-011**: Rolling resistance, drive and brake MUST keep their current sources (`C-4`); only how
  much of them the road takes changes.
- **FR-012**: The roll the bend causes MUST come from the tyre forces acting at the ground, replacing
  the imposed roll of the holding state.
- **FR-013**: For steerable axles, the tyre model MUST replace `D-7`'s scrub above the handover band;
  `D-5` and `D-6` (which way the axles point) stay.
- **FR-014**: The model's equations, defaults and sources MUST be documented as a new `D-*` rule in
  `docs/physics/depot-model.md`, with the rules it replaces (`D-3`, `D-7` above the handover band,
  the holding part of `C-7`) marked.
- **FR-015**: Unit tests MUST check the tyre force against the closed-form Dugoff values; physics
  traces of Project Depot Physics change with the `physics-delta` label and a stated predicted delta.
- **FR-016**: Invalid inputs (zero or negative load, non-finite speeds, a step of zero) MUST NOT
  produce non-finite forces or stop the game.
- **FR-017**: Above the handover band the turning radius in a steady bend MUST follow from the tyre
  forces, with the understeer they give; it MUST NOT be held to today's radius by any correction.
- **FR-018**: Every rigid body run by the Depot engine (the player's vehicle and a loose AI vehicle
  after a crash) MUST use the same tyre model, through one code path; AI vehicles on their route
  keep their own rules.

### Key Entities

- **Tyre state**: per wheel: load, longitudinal slip, slip angle, the lagged side force, whether the
  wheel touches the ground.
- **Tyre parameters**: per wheel: cornering stiffness, longitudinal stiffness, peak grip (from the
  surface), the sliding-speed fall-off, relaxation length; derived from the load and defaults.
- **Handover band**: 1 to 3 m/s, where today's low-speed rule hands over to the tyre model.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the double lane change of User Story 1, the run asking for 0.1 g keeps every tyre
  under its peak, and the run asking for 0.8 g peaks on the return at less than 90 % of the 0.1 g
  run's yaw per unit of steering (it runs wide; it does not swing out).
- **SC-002**: In User Story 2, locked wheels keep less than 30 % of the commanded curvature and the
  test ABS keeps at least 70 %.
- **SC-003**: In the ramp steer of User Story 3, the first wheel lift happens between 50 and 70 km/h
  entry speed on the test coach.
- **SC-004**: Full lock at 5 km/h and parking scenarios differ from today's by less than 2 % in radius
  and 1 cm in position. In steady bends above the handover band, the radius grows with lateral
  acceleration (understeer), monotonically, and matches the steady state of the same tyre model on
  a single-track (bicycle) model within 5 % (static axle loads, lateral load transfer shared
  between each axle's two tyres, solved numerically).
- **SC-005**: Every OMSI Classic physics trace stays bit-identical.
- **SC-006**: Frame time with the tyre model, against today's Project Depot Physics on the same
  machine and scenario, rises by no more than 2 % (measured before and after in each pull request
  that changes the physics step, Principle VII).
- **SC-007**: The maintainer drives a highway coach with a steering wheel in the game and confirms
  (a) the yaw lagging the steering and the bus running wide in a quick double lane change at 50 to
  60 km/h, and the rear swinging out when braking in it (phase 3), (b) locked wheels
  sliding wide in a braked bend, (c) a script ABS keeping the steering.

## Assumptions

- **Model choice**: Dugoff, Fancher and Segel (1970) over the brush/Fiala model: both need only
  cornering stiffness, grip and load, but Dugoff combines longitudinal and lateral slip in one
  formula, which the script ABS needs; the brush model would need its full combined-slip form or a
  separate friction ellipse. Dugoff approaches its peak force without reaching it, so its grip
  factor is scaled (about 8 % for typical bus values) to make the peak equal the surface grip
  (FR-003). TMeasy and the Magic Formula need per-tyre fitted data that no bus mod provides.
- **Defaults** (research R-4, after the 2026-12-03 clarification): cornering stiffness per tyre
  `(15.8 − 1.74·10⁻⁴ · F_z) · F_z` per radian (`F_z` in N, constant above 45.5 kN), fitted to the
  two published points below; twin tyres when the axle's contact band is wider than 0.40 m per side;
  steering compliance 0.8 on axles turned by the steering wheel; from published measurements of
  large tyres
  (Babulal, Stallmann and Els, University of Pretoria: 16.00R20 tyre, 4743 to 6101 N/degree at 23 to
  53 kN, sliding grip 0.72 against static 0.8, relaxation length 1.22 to 1.57 m); relaxation length
  1.2 m.
- **Validation targets**: NHTSA DOT HS 811 633 (2013): three motorcoaches without stability control
  lifted a wheel in a ramp steer at 35 to 39 mph (56 to 63 km/h); the manoeuvres are ramp steer and
  sine with dwell (0.3 to 0.6 Hz).
- **Inputs**: the speed limit of mouse steering (`mouse_steering`, inherited from OMSI) is not part
  of this feature; tests use direct steering input, and SC-007 uses a steering wheel.
- **Out of scope**: AI vehicles on their route (unchanged), rail vehicles, camber and self-aligning torque effects
  on the steering wheel's force feedback, tyre temperature and wear, per-axle tyre parameters in the
  `.bus` file (a later feature if mod authors need to tune them), new script variables for an ESP
  written in scripts (body yaw rate, per-tyre slip; a separate spec).
- **OMSI 2 fidelity**: this is a Depot override; no claim of OMSI 2 behaviour is made (Principle II).
  The rules it replaces stay in OMSI Classic.
- **Content**: buses whose `[schwerpunkt]` or springs are unrealistic will lean, slide or tip as
  their values imply; the game does not compensate (Principle III).

## Dependencies

- Spec 002 (physics modes): the Depot engine and the `physics-delta` label.
- Spec 004 (steerable axles): `D-5` to `D-7`, whose scrub rule this feature replaces at speed.
